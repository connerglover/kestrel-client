//! Solid, cutout and sorted translucent geometry. The host provides a matching single-sample color view
//! and submits the encoder before the next frame. No window or event loop.
use crate::material::{Coverage, Materials, Track};
use crate::shader::{Post, Prepared, World};
#[cfg(test)]
#[path = "gpu/daylight_tests.rs"]
mod daylight_tests;
use crate::{EDGE, Mesh, Region, Vertex, stream::Ready};
use std::sync::Arc;
use std::{collections::BTreeMap, mem::size_of_val};
use wgpu::{self as g, util::DeviceExt};

mod transaction;

pub(crate) fn pass_times(
    queries: Option<&g::QuerySet>,
    index: u32,
) -> Option<g::RenderPassTimestampWrites<'_>> {
    queries.map(|query_set| g::RenderPassTimestampWrites {
        query_set,
        beginning_of_pass_write_index: Some(index * 2),
        end_of_pass_write_index: Some(index * 2 + 1),
    })
}

const DEPTH: g::TextureFormat = g::TextureFormat::Depth32Float;
const LIMIT: usize = 16384;
const BYTES: u64 = 256 << 20;
// CPU-side copies retained for camera reordering and worst-case reorder traffic.
const BLEND_BYTES: usize = 16 << 20;

#[derive(Clone, Copy, Debug)]
pub struct Camera {
    pub eye: [f64; 3],
    /// Radians. Zero looks towards -Z, positive yaw turns right.
    pub yaw: f32,
    pub pitch: f32,
    pub fov_y: f32,
    pub near: f32,
    pub far: f32,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    Camera,
    Size,
    Mesh,
    Budget,
    Target,
}

#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
struct View {
    anchor: [i32; 4],
    // Rows of the camera-relative clip transform.
    rows: [[f32; 4]; 4],
}

// Match the three vec4s after the projection in solid.wgsl. The fog range
// is stored as a reciprocal. Zero disables the fragment work entirely.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
struct Environment {
    sun: [f32; 4],
    fog: [f32; 4],
    params: [f32; 4],
}

/// Linear sky radiance and daylight arriving at a fully exposed surface.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Daylight {
    pub strength: f32,
    pub color: [f32; 3],
}

#[derive(Clone, Copy)]
struct Lighting {
    environment: Environment,
    clear: g::Color,
}

impl Lighting {
    fn new(world: World, linear: bool) -> Self {
        let [x, y, z] = world.sun;
        let unit = (x * x + y * y + z * z).sqrt().recip();
        let (start, fog) = world.fog.map_or((0., [0.; 4]), |f| {
            let [r, g, b] = f.color;
            (f.start, [r, g, b, f.span.recip()])
        });
        let environment = Environment {
            sun: [x * unit, y * unit, z * unit, world.ambient],
            fog,
            params: [world.strength, start, 1., 0.],
        };
        let color = world.fog.map_or([0.018, 0.032, 0.057], |f| f.color);
        Self {
            environment,
            clear: Self::clear_color(color, linear),
        }
    }

    fn with_daylight(mut self, sky: Daylight, linear: bool) -> Self {
        self.environment.params[2] = sky.strength;
        let [r, g, b, span] = self.environment.fog;
        // Authored fog still defines the horizon. Keep its distant color
        // and the attachment clear identical in linear light.
        let color = if span > 0. {
            let [r, g, b] = [r, g, b].map(|c| c * sky.strength);
            self.environment.fog = [r, g, b, span];
            [r, g, b]
        } else {
            sky.color
        };
        self.clear = Self::clear_color(color, linear);
        self
    }

    fn clear_color(color: [f32; 3], linear: bool) -> g::Color {
        let [r, g, b] = color.map(|v| {
            let v = f64::from(v);
            if linear {
                v
            } else if v <= 0.0031308 {
                12.92 * v
            } else {
                1.055 * v.powf(1. / 2.4) - 0.055
            }
        });
        g::Color { r, g, b, a: 1. }
    }
}

#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
struct Frame {
    view: View,
    environment: Environment,
}

impl Camera {
    fn project(self, [width, height]: [u32; 2]) -> Result<View, Error> {
        if width == 0 || height == 0 {
            return Err(Error::Size);
        }
        let Self {
            eye,
            yaw,
            pitch,
            fov_y,
            near,
            far,
        } = self;
        let edge = EDGE as f64;
        if !eye
            .iter()
            .all(|x| (i32::MIN as f64 * edge..(i32::MAX as f64 + 1.) * edge).contains(x))
            || !yaw.is_finite()
            || !pitch.is_finite()
            || !(0.01..(std::f32::consts::PI - 0.01)).contains(&fov_y)
            || !(near >= 0.001 && far <= 1e6 && far >= near * 1.001)
        {
            return Err(Error::Camera);
        }
        let [i, j, k] = eye.map(|x| (x / edge).floor() as i32);
        let [a, b, c] = eye.map(|x| x.rem_euclid(edge) as f32);
        let (sy, cy) = yaw.sin_cos();
        let (sp, cp) = pitch.sin_cos();
        let fy = 1. / (fov_y * 0.5).tan();
        let fx = fy * height as f32 / width as f32;
        let row = |x: f32, y: f32, z: f32| [x, y, z, -a * x - b * y - c * z];
        let w = row(sy * cp, sp, -cy * cp);
        // Reversed floating-point depth keeps distant surfaces distinguishable.
        let mut z = w.map(|x| -x * near / (far - near));
        z[3] += near * far / (far - near);
        Ok(View {
            anchor: [i, j, k, 0],
            rows: [
                row(cy * fx, 0., sy * fx),
                row(-sy * sp * fy, cp * fy, cy * sp * fy),
                z,
                w,
            ],
        })
    }
    pub fn frustum(self, size: [u32; 2]) -> Result<Frustum, Error> {
        let view = self.project(size)?;
        let [x, y, _, w] = view.rows;
        let add = |a: [f32; 4], s: f32| std::array::from_fn(|i| w[i] + a[i] * s);
        let mut near = w;
        near[3] -= self.near;
        let mut far = w.map(|x| -x);
        far[3] += self.far;
        // Store magnitudes before w Â± x/y. A component may almost cancel
        // despite both original terms rounding at the much larger input scale.
        let bound = |a: [f32; 4]| std::array::from_fn(|i| w[i].abs() + a[i].abs());
        Ok(Frustum {
            view,
            eye_cell: self.eye.map(|n| n.floor() as i64),
            bounds: [bound(x), bound(y), bound([0.; 4])],
            planes: [add(x, 1.), add(x, -1.), add(y, 1.), add(y, -1.), near, far],
        })
    }
}

pub(crate) struct Visibility<F> {
    pub current: F,
    pub moving: bool,
    pub daylight: Option<Daylight>,
}

#[derive(Debug)]
pub struct Frustum {
    view: View,
    eye_cell: [i64; 3],
    planes: [[f32; 4]; 6],
    bounds: [[f32; 4]; 3],
}

impl Frustum {
    pub fn visible(&self, region: Region) -> bool {
        let delta: [f32; 3] = std::array::from_fn(|i| {
            (i64::from(region[i]) - i64::from(self.view.anchor[i])) as f32 * EDGE as f32
        });
        // Conservative positive-vertex AABB test against WebGPU clip planes.
        self.planes.iter().enumerate().all(|(index, p)| {
            let bound = self.bounds[index / 2];
            let mut d = p[3];
            // Include rounding in the plane coefficients, products and sum.
            // A fixed tolerance can reject visible geometry at large distances.
            let mut magnitude = d.abs().max(bound[3]);
            for i in 0..3 {
                let distance = p[i] * delta[i];
                let extent = p[i].max(0.) * EDGE as f32;
                d += distance + extent;
                magnitude += (delta[i].abs() + EDGE as f32) * bound[i];
            }
            d >= -(0.001 + 8.0 * f32::EPSILON * magnitude)
        })
    }
}

struct Batch {
    revision: u64,
    data: Option<g::Buffer>,
    indices: u32,
    split: u64,
    blended: Box<[Vertex]>,
    sorted_from: Option<[u8; 3]>,
}

// Along any ray from the camera each grid coordinate can only move away
// from its starting cell. The L1 distance strictly increases on every cell
// crossing. Apply this first to regions, then to unit faces within a region.
// Equal-distance cells cannot overlap along that ray. Large merged transparent
// rectangles would break the property, so those use unit instances instead.
fn order_faces(faces: &mut [Vertex], eye: [u8; 3]) -> bool {
    let distance = |v: &Vertex| {
        let p = v.position();
        std::cmp::Reverse(p[0].abs_diff(eye[0]) + p[1].abs_diff(eye[1]) + p[2].abs_diff(eye[2]))
    };
    if faces.is_sorted_by_key(distance) {
        return false;
    }
    faces.sort_unstable_by_key(distance);
    true
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Stats {
    pub post_passes: usize,
    pub post_bytes: u64,
    pub post_samples: u64,
    /// A plan was prepared for another viewport. Render directly until resized.
    pub post_bypassed: bool,
    pub draws: usize,
    pub culled: usize,
    pub triangles: usize,
    pub uniform_bytes: usize,
    pub resident_bytes: u64,
    /// Camera-dependent changes to resident face order, separate from new geometry.
    pub order_bytes: usize,
    pub blended_draws: usize,
}

#[derive(Clone)]
struct Tiles {
    group: g::BindGroup,
    blend_group: Option<g::BindGroup>,
    table: g::Buffer,
    slots: Box<[[u32; 4]; 256]>,
    tracks: Arc<[Track]>,
}

// Bindings are rebuilt on pack change or device loss only. The empty group
// contains a zero index table: untextured materials use their palette color.
fn bind_tiles(
    device: &g::Device,
    pipeline: &g::RenderPipeline,
    blend: Option<&Pipeline>,
    source: Option<(&g::Queue, &Materials)>,
) -> Tiles {
    let mut slots = Box::new([[0, 0, 0, 1u32]; 256]);
    let mut tracks = Arc::default();
    let mut desc = g::TextureDescriptor {
        label: Some("Region material array"),
        size: g::Extent3d {
            width: 1,
            height: 1,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: g::TextureDimension::D2,
        format: g::TextureFormat::Rgba8UnormSrgb,
        usage: g::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
    };
    let texture = if let Some((queue, materials)) = source {
        for (slot, &layer) in slots.iter_mut().zip(&materials.lookup) {
            *slot = [layer, layer, 0, 1];
        }
        tracks = Arc::clone(&materials.tracks);
        for track in tracks.iter() {
            slots[track.id] = track.sample(0);
        }
        desc.size.width = materials.side;
        desc.size.height = materials.side;
        desc.size.depth_or_array_layers =
            materials.layers.len() as u32 / (4 * materials.side * materials.side);
        device.create_texture_with_data(queue, &desc, Default::default(), &materials.layers)
    } else {
        device.create_texture(&desc)
    };
    // Match MaterialTable in solid.wgsl. Only the first 256 rows are
    // mirrored in Tiles::slots and updated by texture_tick.
    let mut table = Vec::with_capacity(512);
    table.extend_from_slice(slots.as_slice());
    if let Some((_, materials)) = source {
        table.extend_from_slice(materials.faces.as_slice());
    } else {
        table.extend((0..256).map(|id| [id, id, 0, 0]));
    }
    let index = device.create_buffer_init(&g::util::BufferInitDescriptor {
        label: Some("Region material indices"),
        contents: bytemuck::cast_slice(&table),
        usage: g::BufferUsages::UNIFORM | g::BufferUsages::COPY_DST,
    });
    let view = texture.create_view(&g::TextureViewDescriptor {
        dimension: Some(g::TextureViewDimension::D2Array),
        ..Default::default()
    });
    let group = |pipeline: &g::RenderPipeline| {
        device.create_bind_group(&g::BindGroupDescriptor {
            label: Some("Scene materials"),
            layout: &pipeline.get_bind_group_layout(1),
            entries: &[
                g::BindGroupEntry {
                    binding: 0,
                    resource: g::BindingResource::TextureView(&view),
                },
                g::BindGroupEntry {
                    binding: 1,
                    resource: index.as_entire_binding(),
                },
            ],
        })
    };
    Tiles {
        group: group(pipeline),
        blend_group: blend.map(|p| group(&p.pipeline)),
        table: index,
        slots,
        tracks,
    }
}

struct Pipeline {
    pipeline: g::RenderPipeline,
    bindings: g::BindGroup,
}

#[derive(PartialEq, Eq)]
enum Pass {
    Solid,
    Cutout,
    Blend,
    Falling,
    Actors,
}

/// Opaque moving block with its bottom center in 1/32-block world units.
/// Colors come from the host's trusted material resolver.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct FallingBlock {
    pub position: [i32; 3],
    pub color: [u8; 4],
}

/// Unidentified render instance in 1/32-block units. No entity identifiers
/// or private player fields cross into the renderer.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Actor {
    pub position: [i32; 3],
    /// Style 0 is the pilot, styles 1–3 are animals. Bit 7 lowers the pilot.
    pub style: u8,
    pub yaw: u8,
    pub head_yaw: u8,
    pub pitch: u8,
}

const _: () = assert!(size_of::<Actor>() == size_of::<FallingBlock>());
pub const MAX_MOVING: usize = 4096;

struct Moving {
    pipeline: Pipeline,
    tiles: Tiles,
    buffer: g::Buffer,
    count: u32,
}

// Encoded display RGB cannot be blended as linear light. For a plain
// Unorm target, composite into sRGB once and copy its encoded view out.
// The ordinary sRGB path and opaque-only renderers pay no extra pass.
struct DisplayCopy {
    blitter: g::util::TextureBlitter,
    targets: Option<([u32; 2], g::TextureView, g::TextureView)>,
}

impl DisplayCopy {
    fn views(&mut self, device: &g::Device, size: [u32; 2]) -> (&g::TextureView, &g::TextureView) {
        if self.targets.as_ref().is_none_or(|t| t.0 != size) {
            let texture = device.create_texture(&g::TextureDescriptor {
                label: Some("Scene linear-light blending"),
                size: g::Extent3d {
                    width: size[0],
                    height: size[1],
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: g::TextureDimension::D2,
                format: g::TextureFormat::Rgba8UnormSrgb,
                usage: g::TextureUsages::RENDER_ATTACHMENT | g::TextureUsages::TEXTURE_BINDING,
                view_formats: &[g::TextureFormat::Rgba8Unorm],
            });
            self.targets = Some((
                size,
                texture.create_view(&Default::default()),
                texture.create_view(&g::TextureViewDescriptor {
                    format: Some(g::TextureFormat::Rgba8Unorm),
                    ..Default::default()
                }),
            ));
        }
        let (_, render, encoded) = self.targets.as_ref().unwrap();
        (render, encoded)
    }
}

// World uniforms belong to the same transaction as optional post-process
// resources. Even a direct-to-display preset can have lighting and fog.
struct Shader {
    prepared: Prepared,
    lighting: Lighting,
    post: Option<Post>,
}

pub struct Renderer {
    shader: Option<Shader>,
    default_light: Lighting,
    display: Option<DisplayCopy>,
    empty_tiles: Tiles,
    tiles: Tiles,
    device: g::Device,
    format: g::TextureFormat,
    fragment: &'static str,
    solid: Pipeline,
    cutout: Option<Pipeline>,
    blend: Option<Pipeline>,
    moving: [Option<Moving>; 2],
    coverage: Coverage,
    sorted_regions: Vec<(std::cmp::Reverse<u64>, Region)>,
    masked: bool,
    view: g::Buffer,
    prev: Option<Frame>,
    depth: Option<([u32; 2], g::TextureView)>,
    batches: BTreeMap<Region, Batch>,
    bytes: u64,
    blend_bytes: usize,
}

impl Renderer {
    /// Activate between submissions. Never compile authored source on the device.
    pub fn set_shader(&mut self, prepared: Prepared) -> Result<(), String> {
        let post = Post::build(&self.device, self.format, self.display.is_some(), &prepared)?;
        if post.is_some()
            && let Some(copy) = &mut self.display
        {
            copy.targets = None;
        }
        let lighting = Lighting::new(
            prepared.world(),
            self.display.is_some() || self.format.is_srgb(),
        );
        self.shader = Some(Shader {
            prepared,
            lighting,
            post,
        });
        Ok(())
    }

    pub fn clear_shader(&mut self) {
        self.shader = None;
    }

    pub fn new(device: &g::Device, format: g::TextureFormat) -> Self {
        Self::pipeline(
            device,
            format,
            if format.is_srgb() { "fs" } else { "fs_display" },
        )
    }

    /// Inspect the same material path before scene lighting on an sRGB target.
    pub fn unlit_probe(device: &g::Device) -> Self {
        Self::pipeline(device, g::TextureFormat::Rgba8UnormSrgb, "fs_probe")
    }

    fn make_pipeline(
        device: &g::Device,
        format: g::TextureFormat,
        fragment: &str,
        view: &g::Buffer,
        pass: Pass,
    ) -> Pipeline {
        let masked = pass == Pass::Cutout;
        let blended = pass == Pass::Blend;
        let falling = pass == Pass::Falling;
        let actors = pass == Pass::Actors;
        let module = device.create_shader_module(g::include_wgsl!("solid.wgsl"));
        let block_attrs = g::vertex_attr_array![0=>Sint32x3,1=>Unorm8x4];
        let actor_attrs = g::vertex_attr_array![0=>Sint32x3,1=>Uint8x4];
        let moving_layout = [Some(g::VertexBufferLayout {
            array_stride: size_of::<FallingBlock>() as u64,
            step_mode: g::VertexStepMode::Instance,
            attributes: if actors { &actor_attrs } else { &block_attrs },
        })];
        let terrain_layout = [
            Some(g::VertexBufferLayout {
                array_stride: size_of::<Vertex>() as u64,
                step_mode: if blended {
                    g::VertexStepMode::Instance
                } else {
                    g::VertexStepMode::Vertex
                },
                attributes: &g::vertex_attr_array![0=>Uint8x4,1=>Unorm8x4],
            }),
            Some(g::VertexBufferLayout {
                // A constant origin for all instances in this region.
                array_stride: if blended { 0 } else { 12 },
                step_mode: g::VertexStepMode::Instance,
                attributes: &g::vertex_attr_array![2=>Sint32x3],
            }),
        ];
        let pipeline = device.create_render_pipeline(&g::RenderPipelineDescriptor {
            label: Some(if actors {
                "Living instances"
            } else if falling {
                "Moving blocks"
            } else if blended {
                "Blended region geometry"
            } else if masked {
                "Cutout region geometry"
            } else {
                "Opaque region geometry"
            }),
            layout: None,
            vertex: g::VertexState {
                module: &module,
                entry_point: Some(if actors {
                    "vs_actor"
                } else if falling {
                    "vs_falling"
                } else if blended {
                    "vs_blend"
                } else {
                    "vs"
                }),
                compilation_options: Default::default(),
                buffers: if falling || actors {
                    &moving_layout
                } else {
                    &terrain_layout
                },
            },
            fragment: Some(g::FragmentState {
                module: &module,
                entry_point: Some(fragment),
                compilation_options: g::PipelineCompilationOptions {
                    constants: &[
                        ("alpha_test", f64::from(masked)),
                        ("translucent", f64::from(blended)),
                    ],
                    ..Default::default()
                },
                targets: &[Some(g::ColorTargetState {
                    format,
                    blend: blended.then_some(g::BlendState::ALPHA_BLENDING),
                    write_mask: g::ColorWrites::ALL,
                })],
            }),
            depth_stencil: Some(g::DepthStencilState {
                format: DEPTH,
                depth_write_enabled: Some(!blended),
                depth_compare: Some(g::CompareFunction::Greater),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            primitive: g::PrimitiveState {
                cull_mode: Some(g::Face::Back),
                ..Default::default()
            },
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });
        let bindings = device.create_bind_group(&g::BindGroupDescriptor {
            label: None,
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[g::BindGroupEntry {
                binding: 0,
                resource: view.as_entire_binding(),
            }],
        });
        Pipeline { pipeline, bindings }
    }

    fn pipeline(device: &g::Device, format: g::TextureFormat, fragment: &'static str) -> Self {
        let view = device.create_buffer(&g::BufferDescriptor {
            label: Some("Scene camera and environment"),
            size: size_of::<Frame>() as u64,
            usage: g::BufferUsages::UNIFORM | g::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let solid = Self::make_pipeline(device, format, fragment, &view, Pass::Solid);
        let empty_tiles = bind_tiles(device, &solid.pipeline, None, None);
        Self {
            tiles: empty_tiles.clone(),
            shader: None,
            default_light: Lighting::new(World::default(), format.is_srgb()),
            display: None,
            empty_tiles,
            device: device.clone(),
            format,
            fragment,
            solid,
            cutout: None,
            blend: None,
            moving: [None, None],
            coverage: Coverage::default(),
            sorted_regions: Vec::new(),
            masked: false,
            view,
            prev: None,
            depth: None,
            batches: BTreeMap::new(),
            bytes: 0,
            blend_bytes: 0,
        }
    }

    pub(crate) fn upload_moving(
        &mut self,
        queue: &g::Queue,
        blocks: &[FallingBlock],
        actors: &[Actor],
    ) {
        for (slot, pass, instances) in [
            (0, Pass::Falling, bytemuck::cast_slice::<_, u8>(blocks)),
            (1, Pass::Actors, bytemuck::cast_slice::<_, u8>(actors)),
        ] {
            if instances.is_empty() {
                if let Some(moving) = &mut self.moving[slot] {
                    moving.count = 0;
                }
                continue;
            }
            let moving = self.moving[slot].get_or_insert_with(|| {
                let format = if self.display.is_some() {
                    g::TextureFormat::Rgba8UnormSrgb
                } else {
                    self.format
                };
                let pipeline =
                    Self::make_pipeline(&self.device, format, self.fragment, &self.view, pass);
                let tiles = bind_tiles(&self.device, &pipeline.pipeline, None, None);
                let buffer = self.device.create_buffer(&g::BufferDescriptor {
                    label: Some("Moving instances"),
                    size: (MAX_MOVING * size_of::<FallingBlock>()) as u64,
                    mapped_at_creation: false,
                    usage: g::BufferUsages::VERTEX | g::BufferUsages::COPY_DST,
                });
                Moving {
                    pipeline,
                    tiles,
                    buffer,
                    count: 0,
                }
            });
            queue.write_buffer(&moving.buffer, 0, instances);
            moving.count = (instances.len() / size_of::<FallingBlock>()) as u32;
        }
    }

    fn active(&self) -> &Pipeline {
        if self.masked {
            self.cutout.as_ref().unwrap()
        } else {
            &self.solid
        }
    }

    fn configure_target(&mut self, blend: bool) {
        let needs_copy = blend && !self.format.is_srgb();
        if needs_copy == self.display.is_some() {
            return;
        }
        let output = self.format;
        let previous = self.shader.take();
        if needs_copy {
            *self = Self::new(&self.device, g::TextureFormat::Rgba8UnormSrgb);
            self.format = output;
            self.display = Some(DisplayCopy {
                blitter: g::util::TextureBlitter::new(&self.device, output),
                targets: None,
            });
        } else {
            *self = Self::new(&self.device, output);
        }
        if let Some(shader) = previous {
            // Device, display format and dimensions are unchanged.
            self.set_shader(shader.prepared)
                .expect("previously accepted shader dimensions");
        }
    }

    /// Supply fresh meshes if the host changes coverage rules.
    pub fn set_materials(&mut self, queue: &g::Queue, materials: &Materials) {
        self.configure_target(materials.coverage.has_blend());
        let scene_format = if self.display.is_some() {
            g::TextureFormat::Rgba8UnormSrgb
        } else {
            self.format
        };
        if self.coverage != materials.coverage {
            self.clear();
        }
        self.coverage = materials.coverage;
        self.masked = self.coverage.has_cutout();
        if self.masked && self.cutout.is_none() {
            self.cutout = Some(Self::make_pipeline(
                &self.device,
                scene_format,
                self.fragment,
                &self.view,
                Pass::Cutout,
            ));
        }
        if self.coverage.has_blend() && self.blend.is_none() {
            self.blend = Some(Self::make_pipeline(
                &self.device,
                scene_format,
                self.fragment,
                &self.view,
                Pass::Blend,
            ));
        }
        self.tiles = bind_tiles(
            &self.device,
            &self.active().pipeline,
            self.blend.as_ref(),
            Some((queue, materials)),
        );
    }
    pub fn clear_materials(&mut self) {
        self.configure_target(false);
        if self.coverage != Coverage::default() {
            self.clear();
        }
        self.coverage = Coverage::default();
        self.masked = false;
        self.tiles = self.empty_tiles.clone();
    }

    /// Set elapsed logical ticks since resource activation. Update just one
    /// contiguous span in the frame table. Meshes and texture data stay resident.
    pub fn texture_tick(&mut self, queue: &g::Queue, tick: u64) -> usize {
        let mut first = 256;
        let mut end = 0;
        for track in self.tiles.tracks.iter() {
            let sample = track.sample(tick);
            if self.tiles.slots[track.id] != sample {
                self.tiles.slots[track.id] = sample;
                first = first.min(track.id);
                end = end.max(track.id + 1);
            }
        }
        if end == 0 {
            return 0;
        }
        let bytes = bytemuck::cast_slice(&self.tiles.slots[first..end]);
        queue.write_buffer(&self.tiles.table, (first * 16) as u64, bytes);
        bytes.len()
    }

    /// Consume the stream's latest results in order. A stale revision is a no-op.
    /// One GPU allocation per region, containing the origin, vertices and indices.
    pub fn upload(&mut self, ready: &Ready) -> Result<u64, Error> {
        let Ready {
            region,
            revision,
            mesh,
        } = ready;
        let old = self.batches.get(region);
        if old.is_some_and(|b| b.revision >= *revision) {
            return Ok(0);
        }
        if old.is_none() && self.batches.len() >= LIMIT {
            return Err(Error::Budget);
        }
        let vertices = &mesh.vertices;
        let indices = &mesh.indices;
        if mesh.blended.len() > crate::mesh::MAX_FACES
            || vertices.len() > (crate::mesh::MAX_FACES - mesh.blended.len()) * 4
            || indices.len() > crate::mesh::MAX_FACES * 6
            || !indices.len().is_multiple_of(3)
            || indices.is_empty() != vertices.is_empty()
            || (vertices.len() > Mesh::PAGE_VERTICES
                && (!vertices.len().is_multiple_of(4) || indices.len() != vertices.len() / 4 * 6))
            || indices
                .chunks(Mesh::PAGE_INDICES)
                .enumerate()
                .any(|(page, local)| {
                    let offset = page * Mesh::PAGE_VERTICES;
                    local.iter().any(|&i| offset + i as usize >= vertices.len())
                })
            || vertices.iter().any(|v| {
                self.coverage.blended(v.material)
                    || v.position().iter().any(|&x| usize::from(x) > EDGE)
                    || v.normal().iter().map(|n| n.unsigned_abs()).sum::<u8>() != 1
            })
            || mesh.blended.iter().any(|v| {
                !self.coverage.blended(v.material)
                    || v.position().iter().any(|&x| usize::from(x) >= EDGE)
                    || v.normal().iter().map(|n| n.unsigned_abs()).sum::<u8>() != 1
            })
        {
            return Err(Error::Mesh);
        }
        let split = 12 + size_of_val(vertices.as_slice()) as u64;
        let len = mesh.upload_bytes();
        let total = self.bytes - old.and_then(|b| b.data.as_ref()).map_or(0, g::Buffer::size) + len;
        let blend_bytes = self.blend_bytes - old.map_or(0, |b| size_of_val(b.blended.as_ref()))
            + size_of_val(mesh.blended.as_slice());
        if total > BYTES || blend_bytes > BLEND_BYTES || len > self.device.limits().max_buffer_size
        {
            return Err(Error::Budget);
        }
        let data = if len == 0 {
            None
        } else {
            let buf = self.device.create_buffer(&g::BufferDescriptor {
                label: Some("Resident surface"),
                size: len,
                usage: g::BufferUsages::VERTEX | g::BufferUsages::INDEX | g::BufferUsages::COPY_DST,
                mapped_at_creation: true,
            });
            {
                let mut bytes = buf
                    .slice(..)
                    .get_mapped_range_mut()
                    .expect("new mapped region");
                bytes
                    .slice(..12)
                    .copy_from_slice(bytemuck::bytes_of(region));
                if !vertices.is_empty() {
                    bytes
                        .slice(12..split as usize)
                        .copy_from_slice(bytemuck::cast_slice(vertices));
                    bytes
                        .slice(split as usize..split as usize + size_of_val(indices.as_slice()))
                        .copy_from_slice(bytemuck::cast_slice(indices));
                }
                if !mesh.blended.is_empty() {
                    let offset = len as usize - size_of_val(mesh.blended.as_slice());
                    bytes
                        .slice(offset..len as usize)
                        .copy_from_slice(bytemuck::cast_slice(&mesh.blended));
                }
            }
            buf.unmap();
            Some(buf)
        };
        self.batches.insert(
            *region,
            Batch {
                revision: *revision,
                data,
                indices: indices.len() as u32,
                split,
                blended: mesh.blended.as_slice().into(),
                sorted_from: None,
            },
        );
        self.bytes = total;
        self.blend_bytes = blend_bytes;
        Ok(len)
    }

    /// Call only after Stream::unload accepts the invalidation.
    pub fn remove(&mut self, region: Region) {
        if let Some(batch) = self.batches.remove(&region) {
            self.blend_bytes -= size_of_val(batch.blended.as_ref());
            if let Some(buf) = batch.data {
                self.bytes -= buf.size();
            }
        }
    }
    pub fn clear(&mut self) {
        for moving in self.moving.iter_mut().flatten() {
            moving.count = 0;
        }
        self.batches.clear();
        self.bytes = 0;
        self.blend_bytes = 0;
    }

    pub fn render(
        &mut self,
        queue: &g::Queue,
        encoder: &mut g::CommandEncoder,
        target: &g::TextureView,
        size: [u32; 2],
        camera: Camera,
    ) -> Result<Stats, Error> {
        let frustum = self.validate(target, size, camera)?;
        Ok(self.encode(
            queue,
            encoder,
            target,
            frustum,
            None,
            Visibility {
                current: |_| true,
                moving: true,
                daylight: None,
            },
        ))
    }

    /// Explicit diagnostics. Supply a fresh or resolved timestamp set on this
    /// device. Slots 0/1 bracket geometry, then two slots per enabled effect.
    /// Resolve only 2 * (1 + stats.post_passes) after a successful encode.
    pub fn render_timed(
        &mut self,
        queue: &g::Queue,
        encoder: &mut g::CommandEncoder,
        target: &g::TextureView,
        size: [u32; 2],
        camera: Camera,
        queries: &g::QuerySet,
    ) -> Result<Stats, Error> {
        let frustum = self.validate(target, size, camera)?;
        let effects = self
            .shader
            .as_ref()
            .filter(|s| s.prepared.size() == size)
            .map_or(0, |s| s.prepared.passes());
        if !self
            .device
            .features()
            .contains(g::Features::TIMESTAMP_QUERY)
            || !matches!(queries.ty(), g::QueryType::Timestamp)
            || queries.count() < 2 * (1 + effects as u32)
        {
            return Err(Error::Target);
        }
        Ok(self.encode(
            queue,
            encoder,
            target,
            frustum,
            Some(queries),
            Visibility {
                current: |_| true,
                moving: true,
                daylight: None,
            },
        ))
    }

    pub(crate) fn validate(
        &self,
        target: &g::TextureView,
        size: [u32; 2],
        camera: Camera,
    ) -> Result<Frustum, Error> {
        let texture = target.texture();
        if texture.format() != self.format
            || [texture.width(), texture.height()] != size
            || texture.sample_count() != 1
            || texture.mip_level_count() != 1
            || texture.size().depth_or_array_layers != 1
            || texture.dimension() != g::TextureDimension::D2
            || !texture
                .usage()
                .contains(g::TextureUsages::RENDER_ATTACHMENT)
        {
            return Err(Error::Target);
        }
        let frustum = camera.frustum(size)?;
        let [width, height] = size;
        if width.max(height) > self.device.limits().max_texture_dimension_2d
            || u64::from(width) * u64::from(height) > 32 * 1024 * 1024
        {
            return Err(Error::Size);
        }
        Ok(frustum)
    }

    pub(crate) fn encode(
        &mut self,
        queue: &g::Queue,
        encoder: &mut g::CommandEncoder,
        target: &g::TextureView,
        frustum: Frustum,
        queries: Option<&g::QuerySet>,
        visibility: Visibility<impl Fn(Region) -> bool>,
    ) -> Stats {
        let size = [target.texture().width(), target.texture().height()];
        let view = frustum.view;
        let [width, height] = size;
        if self.depth.as_ref().is_none_or(|d| d.0 != size) {
            let depth = self.device.create_texture(&g::TextureDescriptor {
                label: Some("Scene depth"),
                size: g::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: g::TextureDimension::D2,
                format: DEPTH,
                usage: g::TextureUsages::RENDER_ATTACHMENT,
                view_formats: &[],
            });
            self.depth = Some((size, depth.create_view(&Default::default())));
        }
        let mut stats = Stats {
            resident_bytes: self.bytes,
            ..Default::default()
        };
        let shader = self.shader.as_ref().filter(|s| s.prepared.size() == size);
        stats.post_bypassed = self.shader.is_some() && shader.is_none();
        let light = shader.map_or(&self.default_light, |s| &s.lighting);
        let light = visibility.daylight.map_or(*light, |sky| {
            light.with_daylight(sky, self.display.is_some() || self.format.is_srgb())
        });
        let frame = Frame {
            view,
            environment: light.environment,
        };
        if self.prev != Some(frame) {
            // Keep the original camera-only transfer on moving frames. A
            // stationary author preview normally changes just the final 48 B.
            let (offset, bytes) = match &self.prev {
                Some(prev) if prev.environment == frame.environment => {
                    (0, bytemuck::bytes_of(&view))
                }
                Some(prev) if prev.view == view => (
                    std::mem::offset_of!(Frame, environment) as u64,
                    bytemuck::bytes_of(&frame.environment),
                ),
                _ => (0, bytemuck::bytes_of(&frame)),
            };
            queue.write_buffer(&self.view, offset, bytes);
            self.prev = Some(frame);
            stats.uniform_bytes = bytes.len();
        }
        let post = shader.and_then(|s| s.post.as_ref());
        let buffer = self
            .display
            .as_mut()
            .filter(|_| post.is_none())
            .map(|copy| copy.views(&self.device, size));
        let attachment = if let Some(post) = post {
            &post.scene
        } else {
            buffer.map_or(target, |v| v.0)
        };
        let mut pass = encoder.begin_render_pass(&g::RenderPassDescriptor {
            label: Some("Solid, cutout and translucent regions"),
            color_attachments: &[Some(g::RenderPassColorAttachment {
                view: attachment,
                resolve_target: None,
                depth_slice: None,
                ops: g::Operations {
                    load: g::LoadOp::Clear(light.clear),
                    store: g::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: Some(g::RenderPassDepthStencilAttachment {
                view: &self.depth.as_ref().unwrap().1,
                depth_ops: Some(g::Operations {
                    load: g::LoadOp::Clear(0.),
                    store: g::StoreOp::Discard,
                }),
                stencil_ops: None,
            }),
            timestamp_writes: pass_times(queries, 0),
            occlusion_query_set: None,
            multiview_mask: None,
        });
        let active = if self.masked {
            self.cutout.as_ref().unwrap()
        } else {
            &self.solid
        };
        pass.set_pipeline(&active.pipeline);
        pass.set_bind_group(0, &active.bindings, &[]);
        pass.set_bind_group(1, &self.tiles.group, &[]);
        self.sorted_regions.clear();
        for (&region, batch) in &mut self.batches {
            let Some(data) = &batch.data else { continue };
            if !frustum.visible(region) || !(visibility.current)(region) {
                stats.culled += 1;
                continue;
            }
            if !batch.blended.is_empty() {
                let distance = (0..3)
                    .map(|i| u64::from(region[i].abs_diff(view.anchor[i])))
                    .sum();
                self.sorted_regions
                    .push((std::cmp::Reverse(distance), region));
                let eye = std::array::from_fn(|i| {
                    (frustum.eye_cell[i] - i64::from(region[i]) * EDGE as i64)
                        .clamp(0, EDGE as i64 - 1) as u8
                });
                if batch.sorted_from != Some(eye) {
                    if order_faces(&mut batch.blended, eye) {
                        let bytes = bytemuck::cast_slice(&batch.blended);
                        queue.write_buffer(data, data.size() - bytes.len() as u64, bytes);
                        stats.order_bytes += bytes.len();
                    }
                    batch.sorted_from = Some(eye);
                }
            }
            if batch.indices == 0 {
                continue;
            }
            pass.set_vertex_buffer(1, data.slice(..12));
            pass.set_index_buffer(data.slice(batch.split..), g::IndexFormat::Uint16);
            // Offset the slice so downlevel adapters need no base-vertex feature.
            for (page, start) in (0..batch.indices).step_by(Mesh::PAGE_INDICES).enumerate() {
                let offset = 12 + (page * Mesh::PAGE_VERTICES * size_of::<Vertex>()) as u64;
                pass.set_vertex_buffer(0, data.slice(offset..batch.split));
                pass.draw_indexed(
                    start..batch.indices.min(start + Mesh::PAGE_INDICES as u32),
                    0,
                    0..1,
                );
                stats.draws += 1;
            }
            stats.triangles += batch.indices as usize / 3;
        }
        for (batch, vertices) in self.moving.iter().zip([36u32, 8 * 36]) {
            let Some(moving) = batch.as_ref().filter(|m| visibility.moving && m.count > 0) else {
                continue;
            };
            let pipeline = &moving.pipeline;
            pass.set_pipeline(&pipeline.pipeline);
            pass.set_bind_group(0, &pipeline.bindings, &[]);
            pass.set_bind_group(1, &moving.tiles.group, &[]);
            pass.set_vertex_buffer(0, moving.buffer.slice(..));
            pass.draw(0..vertices, 0..moving.count);
            stats.draws += 1;
            stats.triangles += (vertices as usize / 3) * moving.count as usize;
        }
        if !self.sorted_regions.is_empty() {
            self.sorted_regions.sort_unstable();
            let blend = self.blend.as_ref().unwrap();
            pass.set_pipeline(&blend.pipeline);
            pass.set_bind_group(0, &blend.bindings, &[]);
            pass.set_bind_group(1, self.tiles.blend_group.as_ref().unwrap(), &[]);
            for (_, region) in &self.sorted_regions {
                let batch = &self.batches[region];
                let data = batch.data.as_ref().unwrap();
                let count = batch.blended.len();
                let start = data.size() - size_of_val(batch.blended.as_ref()) as u64;
                pass.set_vertex_buffer(0, data.slice(start..));
                pass.set_vertex_buffer(1, data.slice(..12));
                pass.draw(0..6, 0..count as u32);
                stats.triangles += count * 2;
                stats.draws += 1;
                stats.blended_draws += 1;
            }
        }
        drop(pass);
        if let Some(Shader {
            post: Some(post),
            prepared,
            ..
        }) = shader
        {
            post.encode(encoder, target, queries);
            stats.post_passes = prepared.passes();
            stats.post_bytes = prepared.bytes();
            stats.post_samples = prepared.samples();
            stats.draws += stats.post_passes;
            stats.triangles += stats.post_passes;
        } else if let Some((_, encoded)) = buffer {
            let encoded = encoded.clone();
            self.display
                .as_ref()
                .unwrap()
                .blitter
                .copy(&self.device, encoder, &encoded, target);
            stats.draws += 1;
            stats.triangles += 1;
        }
        stats
    }
}
