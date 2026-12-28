//! Draws marks on the GPU. Themes never reach this layer directly.
use crate::{
    syntax::Name,
    theme::Picture,
    ui::{Area, Blend, Mark, Paint, Shade, Ui},
    value::Rgba,
};
use bytemuck::{Pod, Zeroable};
use cosmic_text::{CacheKey, SwashCache, SwashContent};
use std::{collections::HashMap, num::NonZeroU64, rc::Rc};
use wgpu::{self as gpu, util::DeviceExt};

/// Colors blend in display space, as designers expect from other tools.
pub const SCENE: gpu::TextureFormat = gpu::TextureFormat::Rgba8Unorm;
const ATLAS: u32 = 2048;
const PASSES: u64 = 256;

#[repr(C)]
#[derive(Clone, Copy, Default, Pod, Zeroable)]
struct Quad {
    area: [f32; 4],
    clip: [f32; 4],
    uv: [f32; 4],
    a: Rgba,
    b: Rgba,
    edge: Rgba,
    shape: [f32; 4],
    more: [f32; 4],
    turn: [f32; 4],
    clip_turn: [f32; 4],
}

#[derive(Clone, PartialEq, Eq, Hash)]
enum Glyph {
    Letter(CacheKey),
    /// Path, width, height, view and stroke, with sizes as bits.
    Icon(Name, [u32; 5]),
}
/// Atlas position, size and offset from the drawing origin.
#[derive(Clone, Copy)]
struct Slot {
    at: [u32; 2],
    size: [u32; 2],
    offset: [i32; 2],
}

#[derive(Clone, PartialEq)]
enum Source {
    None,
    Picture(Name),
    Behind,
    Lens,
}
enum Step {
    Draw {
        blend: Blend,
        source: Source,
        from: u32,
        to: u32,
    },
    Blur(f32),
    /// The same at full size, for glass that is clear enough to see through.
    Lens(f32),
}

struct Screen {
    size: [u32; 2],
    scene: gpu::TextureView,
    scene_group: gpu::BindGroup,
    soft: [(gpu::TextureView, gpu::BindGroup); 2],
    soft_size: [u32; 2],
    clear: Option<[(gpu::TextureView, gpu::BindGroup); 2]>,
}

/// What lies under an interface that is drawn as a page on a canvas.
#[derive(Clone, Copy, Default)]
struct Ground {
    page: Option<Area>,
    canvas: Option<Rgba>,
}

pub struct Renderer {
    device: gpu::Device,
    queue: gpu::Queue,
    /// Normal, add and multiply.
    quads: [gpu::RenderPipeline; 3],
    copy: gpu::RenderPipeline,
    place: gpu::RenderPipeline,
    shrink: gpu::RenderPipeline,
    blur: gpu::RenderPipeline,
    /// `copy` within the scene, whose format can differ from the output's.
    grab: gpu::RenderPipeline,
    texture_layout: gpu::BindGroupLayout,
    base: gpu::BindGroup,
    globals: gpu::Buffer,
    passes: gpu::Buffer,
    pass_group: gpu::BindGroup,
    pass_stride: u64,
    atlas: gpu::Texture,
    empty: gpu::BindGroup,
    pictures: HashMap<Name, (Rc<Picture>, gpu::BindGroup)>,
    screen: Option<Screen>,
    glyphs: HashMap<Glyph, Option<Slot>>,
    shelf: [u32; 3],
    full: bool,
    swash: SwashCache,
    buffer: gpu::Buffer,
}

impl Renderer {
    /// `output` is the format of the surface or texture that receives frames.
    pub fn new(device: &gpu::Device, queue: &gpu::Queue, output: gpu::TextureFormat) -> Self {
        let module = device.create_shader_module(gpu::include_wgsl!("shader.wgsl"));
        let uniform = |size: u64, dynamic| gpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: gpu::ShaderStages::VERTEX_FRAGMENT,
            ty: gpu::BindingType::Buffer {
                ty: gpu::BufferBindingType::Uniform,
                has_dynamic_offset: dynamic,
                min_binding_size: NonZeroU64::new(size),
            },
            count: None,
        };
        let texture = |binding| gpu::BindGroupLayoutEntry {
            binding,
            visibility: gpu::ShaderStages::FRAGMENT,
            ty: gpu::BindingType::Texture {
                sample_type: gpu::TextureSampleType::Float { filterable: true },
                view_dimension: gpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        };
        let layout = |entries: &[gpu::BindGroupLayoutEntry]| {
            device.create_bind_group_layout(&gpu::BindGroupLayoutDescriptor {
                label: Some("interface"),
                entries,
            })
        };
        let base_layout = layout(&[
            uniform(16, false),
            gpu::BindGroupLayoutEntry {
                binding: 1,
                visibility: gpu::ShaderStages::FRAGMENT,
                ty: gpu::BindingType::Sampler(gpu::SamplerBindingType::Filtering),
                count: None,
            },
            texture(2),
        ]);
        let texture_layout = layout(&[texture(0)]);
        let pass_layout = layout(&[uniform(16, true)]);
        let pipeline_layout = device.create_pipeline_layout(&gpu::PipelineLayoutDescriptor {
            label: Some("interface"),
            bind_group_layouts: &[
                Some(&base_layout),
                Some(&texture_layout),
                Some(&pass_layout),
            ],
            immediate_size: 0,
        });
        let pipeline = |vs: &str, fs: &str, format, blend, instanced: bool| {
            let attributes = gpu::vertex_attr_array![0 => Float32x4, 1 => Float32x4, 2 => Float32x4,
                3 => Float32x4, 4 => Float32x4, 5 => Float32x4, 6 => Float32x4, 7 => Float32x4,
                8 => Float32x4, 9 => Float32x4];
            let quads = [Some(gpu::VertexBufferLayout {
                array_stride: size_of::<Quad>() as u64,
                step_mode: gpu::VertexStepMode::Instance,
                attributes: &attributes,
            })];
            device.create_render_pipeline(&gpu::RenderPipelineDescriptor {
                label: Some(fs),
                layout: Some(&pipeline_layout),
                vertex: gpu::VertexState {
                    module: &module,
                    entry_point: Some(vs),
                    compilation_options: Default::default(),
                    buffers: if instanced { &quads } else { &[] },
                },
                primitive: gpu::PrimitiveState {
                    topology: if instanced {
                        gpu::PrimitiveTopology::TriangleStrip
                    } else {
                        gpu::PrimitiveTopology::TriangleList
                    },
                    ..Default::default()
                },
                depth_stencil: None,
                multisample: Default::default(),
                fragment: Some(gpu::FragmentState {
                    module: &module,
                    entry_point: Some(fs),
                    compilation_options: Default::default(),
                    targets: &[Some(gpu::ColorTargetState {
                        format,
                        blend,
                        write_mask: gpu::ColorWrites::ALL,
                    })],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let normal = gpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING;
        let quads = [
            (gpu::BlendFactor::One, gpu::BlendFactor::OneMinusSrcAlpha),
            (gpu::BlendFactor::One, gpu::BlendFactor::One),
            (gpu::BlendFactor::Dst, gpu::BlendFactor::OneMinusSrcAlpha),
        ]
        .map(|(src_factor, dst_factor)| {
            let color = gpu::BlendComponent {
                src_factor,
                dst_factor,
                ..normal.color
            };
            let blend = gpu::BlendState { color, ..normal };
            pipeline("vs", "fs", SCENE, Some(blend), true)
        });
        let copy = pipeline("full", "copy", output, None, false);
        let place = pipeline("placed", "place", SCENE, None, false);
        let shrink = pipeline("full", "shrink", SCENE, None, false);
        let blur = pipeline("full", "blur", SCENE, None, false);
        let grab = pipeline("full", "copy", SCENE, None, false);

        let buffer = |label, size, usage| {
            device.create_buffer(&gpu::BufferDescriptor {
                label: Some(label),
                size,
                usage: usage | gpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        };
        let globals = buffer("globals", 16, gpu::BufferUsages::UNIFORM);
        let pass_stride = u64::from(device.limits().min_uniform_buffer_offset_alignment).max(16);
        let passes = buffer("passes", pass_stride * PASSES, gpu::BufferUsages::UNIFORM);
        let quad_buffer = buffer("quads", 64 << 10, gpu::BufferUsages::VERTEX);
        let sampler = device.create_sampler(&gpu::SamplerDescriptor {
            mag_filter: gpu::FilterMode::Linear,
            min_filter: gpu::FilterMode::Linear,
            mipmap_filter: gpu::MipmapFilterMode::Linear,
            ..Default::default()
        });
        let atlas = device.create_texture(&gpu::TextureDescriptor {
            label: Some("glyphs"),
            size: extent([ATLAS; 2]),
            mip_level_count: 1,
            sample_count: 1,
            dimension: gpu::TextureDimension::D2,
            format: gpu::TextureFormat::R8Unorm,
            usage: gpu::TextureUsages::TEXTURE_BINDING | gpu::TextureUsages::COPY_DST,
            texture_binding_view_dimension: None,
            view_formats: &[],
        });
        let base = device.create_bind_group(&gpu::BindGroupDescriptor {
            label: Some("base"),
            layout: &base_layout,
            entries: &[
                gpu::BindGroupEntry {
                    binding: 0,
                    resource: globals.as_entire_binding(),
                },
                gpu::BindGroupEntry {
                    binding: 1,
                    resource: gpu::BindingResource::Sampler(&sampler),
                },
                gpu::BindGroupEntry {
                    binding: 2,
                    resource: gpu::BindingResource::TextureView(
                        &atlas.create_view(&Default::default()),
                    ),
                },
            ],
        });
        let pass_group = device.create_bind_group(&gpu::BindGroupDescriptor {
            label: Some("pass"),
            layout: &pass_layout,
            entries: &[gpu::BindGroupEntry {
                binding: 0,
                resource: gpu::BindingResource::Buffer(gpu::BufferBinding {
                    buffer: &passes,
                    offset: 0,
                    size: NonZeroU64::new(16),
                }),
            }],
        });
        let blank = Picture {
            width: 1,
            height: 1,
            rgba: vec![0; 4],
        };
        let empty = upload(device, queue, &texture_layout, &blank);
        Self {
            device: device.clone(),
            queue: queue.clone(),
            quads,
            copy,
            place,
            shrink,
            blur,
            grab,
            texture_layout,
            base,
            globals,
            passes,
            pass_group,
            pass_stride,
            atlas,
            empty,
            pictures: HashMap::new(),
            screen: None,
            glyphs: HashMap::new(),
            shelf: [0; 3],
            full: false,
            swash: SwashCache::new(),
            buffer: quad_buffer,
        }
    }

    /// Forget one theme's fonts and pictures before drawing another.
    pub fn reset(&mut self) {
        self.pictures.clear();
        self.clear_glyphs();
    }
    fn clear_glyphs(&mut self) {
        self.glyphs.clear();
        self.shelf = [0; 3];
        self.full = false;
        self.swash = SwashCache::new();
    }

    /// Draw the interface as a page on a larger canvas, moved and zoomed.
    /// `behind` is what the page itself covers, such as a game's frame.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_page(
        &mut self,
        ui: &mut Ui,
        dpi: f32,
        size: [u32; 2],
        page: Area,
        canvas: Rgba,
        behind: Option<&gpu::TextureView>,
        output: &gpu::TextureView,
    ) {
        let mut marks = ui.paint(dpi);
        for mark in &mut marks {
            for turn in [&mut mark.turn, &mut mark.clip_turn] {
                *turn = turn.placed(1., [page.x.round(), page.y.round()]);
            }
            for area in [&mut mark.area, &mut mark.clip] {
                area.x += page.x.round();
                area.y += page.y.round();
            }
        }
        let ground = Ground {
            page: Some(page),
            canvas: Some(canvas),
        };
        self.draw_marks(ui, marks, size, behind, ground, output);
    }

    /// Draw the interface's current frame into `output`.
    pub fn draw(&mut self, ui: &mut Ui, dpi: f32, size: [u32; 2], output: &gpu::TextureView) {
        self.draw_over(ui, dpi, size, None, output);
    }

    /// Draw on top of `behind`, such as a game's frame. Glass blurs it too.
    /// `behind` is an opaque picture of the same size, already submitted.
    pub fn draw_over(
        &mut self,
        ui: &mut Ui,
        dpi: f32,
        size: [u32; 2],
        behind: Option<&gpu::TextureView>,
        output: &gpu::TextureView,
    ) {
        let marks = ui.paint(dpi);
        self.draw_marks(ui, marks, size, behind, Ground::default(), output);
    }

    fn draw_marks(
        &mut self,
        ui: &mut Ui,
        marks: Vec<Mark>,
        size: [u32; 2],
        behind: Option<&gpu::TextureView>,
        ground: Ground,
        output: &gpu::TextureView,
    ) {
        let below = behind.is_some() || ground.canvas.is_some();
        let whole = below.then_some(Area {
            x: 0.,
            y: 0.,
            w: size[0] as f32,
            h: size[1] as f32,
        });
        let (mut quads, mut steps) = self.prepare(ui, &marks, whole);
        if self.full {
            // Start over with only the glyphs on screen.
            self.clear_glyphs();
            (quads, steps) = self.prepare(ui, &marks, whole);
        }
        if self.screen.as_ref().is_none_or(|s| s.size != size) {
            self.screen = Some(self.make_screen(size));
        }
        let lens = steps.iter().any(|s| matches!(s, Step::Lens(_)));
        if lens && self.screen.as_ref().is_some_and(|s| s.clear.is_none()) {
            let made = [self.target(size), self.target(size)];
            self.screen = self.screen.take().map(|s| Screen {
                clear: Some(made),
                ..s
            });
        }
        let bytes: &[u8] = bytemuck::cast_slice(&quads);
        if bytes.len() as u64 > self.buffer.size() {
            self.buffer = self
                .device
                .create_buffer_init(&gpu::util::BufferInitDescriptor {
                    label: Some("quads"),
                    contents: bytes,
                    usage: gpu::BufferUsages::VERTEX | gpu::BufferUsages::COPY_DST,
                });
        } else {
            self.queue.write_buffer(&self.buffer, 0, bytes);
        }
        let globals = [size[0] as f32, size[1] as f32, 0., 0.];
        self.queue
            .write_buffer(&self.globals, 0, bytemuck::cast_slice(&globals));
        let behind = behind.map(|b| bind(&self.device, &self.texture_layout, b));
        self.encode(&steps, size, behind.as_ref(), ground, output);
    }

    fn encode(
        &self,
        steps: &[Step],
        size: [u32; 2],
        behind: Option<&gpu::BindGroup>,
        ground: Ground,
        output: &gpu::TextureView,
    ) {
        let Some(screen) = &self.screen else { return };
        let mut encoder = self.device.create_command_encoder(&Default::default());
        let mut settings = Vec::<u8>::new();
        let mut pass_at = |step: [f32; 2], size: [u32; 2]| {
            let offset = settings.len() as u32;
            let values = [step[0], step[1], size[0] as f32, size[1] as f32];
            settings.extend_from_slice(bytemuck::cast_slice(&values));
            settings.resize(
                settings.len().next_multiple_of(self.pass_stride as usize),
                0,
            );
            offset
        };
        fn begin<'a>(
            encoder: &'a mut gpu::CommandEncoder,
            view: &gpu::TextureView,
            clear: Option<gpu::Color>,
        ) -> gpu::RenderPass<'a> {
            encoder.begin_render_pass(&gpu::RenderPassDescriptor {
                label: Some("interface"),
                color_attachments: &[Some(gpu::RenderPassColorAttachment {
                    view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: gpu::Operations {
                        load: clear.map_or(gpu::LoadOp::Load, gpu::LoadOp::Clear),
                        store: gpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            })
        }
        let mut full = |encoder: &mut gpu::CommandEncoder,
                        pipeline: &gpu::RenderPipeline,
                        from: &gpu::BindGroup,
                        to: &gpu::TextureView,
                        step: [f32; 2],
                        size: [u32; 2]| {
            let offset = pass_at(step, size);
            let mut pass = begin(encoder, to, Some(gpu::Color::TRANSPARENT));
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, &self.base, &[]);
            pass.set_bind_group(1, from, &[]);
            pass.set_bind_group(2, &self.pass_group, &[offset]);
            pass.draw(0..3, 0..1);
        };
        let mut fresh = true;
        if let Some([r, g, b, a]) = ground.canvas.map(|c| c.map(f64::from)) {
            let color = gpu::Color { r, g, b, a };
            let mut pass = begin(&mut encoder, &screen.scene, Some(color));
            if let (Some(behind), Some(p)) = (behind, ground.page) {
                pass.set_viewport(p.x.round(), p.y.round(), p.w, p.h, 0., 1.);
                pass.set_pipeline(&self.place);
                pass.set_bind_group(0, &self.base, &[]);
                pass.set_bind_group(1, behind, &[]);
                pass.set_bind_group(2, &self.pass_group, &[0]);
                pass.draw(0..3, 0..1);
            }
            fresh = false;
        } else if let Some(behind) = behind {
            full(
                &mut encoder,
                &self.place,
                behind,
                &screen.scene,
                [0.; 2],
                size,
            );
            fresh = false;
        }
        let mut at = 0;
        while at < steps.len() || fresh {
            {
                let clear = fresh.then_some(gpu::Color::TRANSPARENT);
                let mut pass = begin(&mut encoder, &screen.scene, clear);
                fresh = false;
                pass.set_bind_group(0, &self.base, &[]);
                pass.set_bind_group(2, &self.pass_group, &[0]);
                pass.set_vertex_buffer(0, self.buffer.slice(..));
                while let Some(Step::Draw {
                    blend,
                    source,
                    from,
                    to,
                }) = steps.get(at)
                {
                    pass.set_pipeline(&self.quads[*blend as usize]);
                    let texture = match source {
                        Source::None => &self.empty,
                        Source::Picture(name) => {
                            self.pictures.get(name).map_or(&self.empty, |p| &p.1)
                        }
                        Source::Behind => &screen.soft[0].1,
                        Source::Lens => screen.clear.as_ref().map_or(&self.empty, |c| &c[0].1),
                    };
                    pass.set_bind_group(1, texture, &[]);
                    pass.draw(0..4, *from..*to);
                    at += 1;
                }
            }
            if let Some(Step::Blur(radius)) = steps.get(at) {
                let [a, b] = &screen.soft;
                let small = screen.soft_size;
                full(
                    &mut encoder,
                    &self.shrink,
                    &screen.scene_group,
                    &a.0,
                    [0.; 2],
                    small,
                );
                let step = (radius / 4. / std::f32::consts::SQRT_2).max(0.01);
                for _ in 0..2 {
                    full(&mut encoder, &self.blur, &a.1, &b.0, [step, 0.], small);
                    full(&mut encoder, &self.blur, &b.1, &a.0, [0., step], small);
                }
                at += 1;
            }
            if let (Some(Step::Lens(radius)), Some([a, b])) = (steps.get(at), &screen.clear) {
                let scene = &screen.scene_group;
                full(&mut encoder, &self.grab, scene, &a.0, [0.; 2], size);
                if *radius > 0.3 {
                    full(
                        &mut encoder,
                        &self.blur,
                        &a.1,
                        &b.0,
                        [radius / 2., 0.],
                        size,
                    );
                    full(
                        &mut encoder,
                        &self.blur,
                        &b.1,
                        &a.0,
                        [0., radius / 2.],
                        size,
                    );
                }
                at += 1;
            }
        }
        full(
            &mut encoder,
            &self.copy,
            &screen.scene_group,
            output,
            [0.; 2],
            size,
        );
        self.queue.write_buffer(&self.passes, 0, &settings);
        self.queue.submit([encoder.finish()]);
    }

    fn target(&self, size: [u32; 2]) -> (gpu::TextureView, gpu::BindGroup) {
        let view = self
            .device
            .create_texture(&gpu::TextureDescriptor {
                label: Some("interface target"),
                size: extent(size),
                mip_level_count: 1,
                sample_count: 1,
                dimension: gpu::TextureDimension::D2,
                format: SCENE,
                usage: gpu::TextureUsages::RENDER_ATTACHMENT | gpu::TextureUsages::TEXTURE_BINDING,
                texture_binding_view_dimension: None,
                view_formats: &[],
            })
            .create_view(&Default::default());
        let group = bind(&self.device, &self.texture_layout, &view);
        (view, group)
    }
    fn make_screen(&self, size: [u32; 2]) -> Screen {
        let soft_size = size.map(|s| s.div_ceil(4));
        let (scene, scene_group) = self.target(size);
        Screen {
            size,
            scene,
            scene_group,
            soft: [self.target(soft_size), self.target(soft_size)],
            soft_size,
            clear: None,
        }
    }

    fn prepare(
        &mut self,
        ui: &mut Ui,
        marks: &[Mark],
        behind: Option<Area>,
    ) -> (Vec<Quad>, Vec<Step>) {
        let mut quads: Vec<Quad> = Vec::with_capacity(marks.len() * 2);
        let mut steps: Vec<Step> = Vec::new();
        // Everything drawn since the last blur, to know when glass needs a new one.
        let mut since: Vec<Area> = behind.into_iter().collect();
        let mut blurred: Option<(f32, bool)> = None;
        let mut blurs = 0;
        for mark in marks {
            let start = quads.len() as u32;
            let mut quad = Quad {
                area: flat(mark.area),
                clip: flat(mark.clip),
                shape: [mark.radius, 0., mark.clip_radius, 0.],
                more: [0., 0., mark.opacity, 0.],
                turn: mark.turn.0,
                clip_turn: mark.clip_turn.0,
                ..Default::default()
            };
            let mut source = None;
            let mut blend = mark.blend;
            let bounds = mark.turn.around(&mark.area);
            match &mark.paint {
                Paint::Fill {
                    a,
                    b,
                    angle,
                    border,
                    border_color,
                    dash,
                } => {
                    (quad.a, quad.b, quad.edge) = (*a, *b, *border_color);
                    (quad.shape[1], quad.shape[3]) = (*border, *dash);
                    quad.more[1] = angle.to_radians();
                    quads.push(quad);
                }
                Paint::Shadow { color, blur, glow } => {
                    quad.a = *color;
                    quad.shape[3] = *blur;
                    quad.more[0] = 1.;
                    quad.more[3] = f32::from(u8::from(*glow));
                    quads.push(quad);
                }
                Paint::Glass {
                    blur,
                    saturate,
                    lens,
                    a,
                    b,
                    angle,
                    border,
                    border_color,
                } => {
                    // It already holds what is below it.
                    blend = Blend::Normal;
                    let sharp = lens.is_some();
                    let near = blurred.is_some_and(|r| r.1 == sharp && (r.0 - blur).abs() < 0.5);
                    if (!near || since.iter().any(|s| s.meets(&bounds))) && blurs < 24 {
                        steps.push(if sharp {
                            Step::Lens(*blur)
                        } else {
                            Step::Blur(*blur)
                        });
                        since.clear();
                        blurred = Some((*blur, sharp));
                        blurs += 1;
                    }
                    (quad.a, quad.b, quad.edge) = (*a, *b, *border_color);
                    quad.shape[1] = *border;
                    quad.shape[3] = *saturate;
                    quad.more = [4., angle.to_radians(), mark.opacity, 0.];
                    if let Some(lens) = lens {
                        quad.more[0] = 5.;
                        quad.uv = *lens;
                        source = Some(Source::Lens);
                    } else {
                        source = Some(Source::Behind);
                    }
                    quads.push(quad);
                }
                Paint::Picture {
                    name,
                    picture,
                    uv,
                    crisp,
                } => {
                    self.keep(name, picture);
                    quad.uv = *uv;
                    quad.more[0] = 3.;
                    quad.more[3] = f32::from(u8::from(*crisp));
                    source = Some(Source::Picture(name.clone()));
                    quads.push(quad);
                }
                Paint::Border {
                    name,
                    picture,
                    edge,
                    cut,
                    tiles,
                    crisp,
                } => {
                    self.keep(name, picture);
                    quad.uv = [cut[0], cut[1], tiles[0], tiles[1]];
                    quad.shape[3] = *edge;
                    quad.more[0] = 6.;
                    quad.more[3] = f32::from(u8::from(*crisp));
                    source = Some(Source::Picture(name.clone()));
                    quads.push(quad);
                }
                Paint::Text {
                    shaped,
                    color,
                    scale,
                    shade,
                } => {
                    quad.more[0] = 2.;
                    quad.shape[0] = 0.;
                    for run in shaped.buffer.layout_runs() {
                        let origin = (mark.area.x, mark.area.y + run.line_y * scale);
                        for glyph in run.glyphs {
                            let own = glyph.color_opt;
                            let glyph = glyph.physical(origin, *scale);
                            let key = Glyph::Letter(glyph.cache_key);
                            let Some(slot) = self.glyph(key, ui) else {
                                continue;
                            };
                            let own = own.filter(|_| *shade != Shade::Flat);
                            quad.a =
                                own.map_or(*color, |c| c.as_rgba().map(|n| f32::from(n) / 255.));
                            if let Shade::Darker(by) = shade {
                                quad.a[..3].iter_mut().for_each(|c| *c *= by);
                            }
                            quads.push(place(quad, slot, [glyph.x, glyph.y]));
                        }
                    }
                }
                Paint::Icon {
                    path,
                    view,
                    stroke,
                    color,
                } => {
                    let size = [mark.area.w, mark.area.h].map(|s| s.round().clamp(1., 1024.));
                    let bits = [size[0], size[1], view[0], view[1], *stroke].map(f32::to_bits);
                    if let Some(slot) = self.glyph(Glyph::Icon(path.clone(), bits), ui) {
                        quad.a = *color;
                        quad.more[0] = 2.;
                        quad.shape[0] = 0.;
                        let at = [mark.area.x.round() as i32, mark.area.y.round() as i32];
                        quads.push(place(quad, slot, at));
                    }
                }
            }
            since.push(bounds);
            let end = quads.len() as u32;
            if end == start {
                continue;
            }
            // Marks without a texture can join any batch.
            match steps.last_mut() {
                Some(Step::Draw {
                    blend: was,
                    source: last,
                    to,
                    ..
                }) if *was == blend
                    && (source.is_none()
                        || *last == Source::None
                        || source.as_ref() == Some(last)) =>
                {
                    if let Some(source) = source {
                        *last = source;
                    }
                    *to = end;
                }
                _ => steps.push(Step::Draw {
                    blend,
                    source: source.unwrap_or(Source::None),
                    from: start,
                    to: end,
                }),
            }
        }
        (quads, steps)
    }

    /// Upload a picture unless it is there already.
    fn keep(&mut self, name: &Name, picture: &Rc<Picture>) {
        let same = |p: &(Rc<Picture>, _)| Rc::ptr_eq(&p.0, picture);
        if self.pictures.get(name).is_some_and(same) {
            return;
        }
        if let Some(kind) = live(name) {
            self.pictures.retain(|n, _| live(n) != Some(kind));
        }
        let group = upload(&self.device, &self.queue, &self.texture_layout, picture);
        self.pictures.insert(name.clone(), (picture.clone(), group));
    }

    fn glyph(&mut self, key: Glyph, ui: &mut Ui) -> Option<Slot> {
        if let Some(slot) = self.glyphs.get(&key) {
            return *slot;
        }
        let made = match &key {
            Glyph::Letter(letter) => self
                .swash
                .get_image_uncached(&mut ui.texts.fonts, *letter)
                .map(|image| {
                    let p = image.placement;
                    let data = match image.content {
                        SwashContent::Mask => image.data,
                        // Color glyphs draw as a single-color shape.
                        _ => image.data.as_chunks::<4>().0.iter().map(|p| p[3]).collect(),
                    };
                    (data, [p.width, p.height], [p.left, -p.top])
                }),
            Glyph::Icon(path, bits) => {
                let [w, h, vw, vh, stroke] = bits.map(f32::from_bits);
                draw_icon(path, [w, h], [vw, vh], stroke)
            }
        };
        let slot = made.and_then(|(data, size, offset)| {
            if size[0] == 0 || size[1] == 0 {
                return None;
            }
            let at = self.reserve(size)?;
            self.queue.write_texture(
                gpu::TexelCopyTextureInfo {
                    texture: &self.atlas,
                    mip_level: 0,
                    origin: gpu::Origin3d {
                        x: at[0],
                        y: at[1],
                        z: 0,
                    },
                    aspect: gpu::TextureAspect::All,
                },
                &data,
                gpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(size[0]),
                    rows_per_image: None,
                },
                extent(size),
            );
            Some(Slot { at, size, offset })
        });
        self.glyphs.insert(key, slot);
        slot
    }

    /// Simple shelves. The atlas restarts when it fills up.
    fn reserve(&mut self, [w, h]: [u32; 2]) -> Option<[u32; 2]> {
        let [mut x, mut y, mut row] = self.shelf;
        if x + w + 1 > ATLAS {
            (x, y, row) = (0, y + row, 0);
        }
        if w + 1 > ATLAS || y + h + 1 > ATLAS {
            self.full = true;
            return None;
        }
        self.shelf = [x + w + 1, y, row.max(h + 1)];
        Some([x, y])
    }
}

type Bitmap = (Vec<u8>, [u32; 2], [i32; 2]);

fn draw_icon(path: &str, size: [f32; 2], view: [f32; 2], stroke: f32) -> Option<Bitmap> {
    use cosmic_text::Transform;
    use kurbo::PathEl;
    use swash::zeno::{Cap, Command, Fill, Join, Mask, Stroke};
    let v = |p: kurbo::Point| (p.x as f32, p.y as f32).into();
    let path: Vec<Command> = kurbo::BezPath::from_svg(path)
        .ok()?
        .iter()
        .map(|e| match e {
            PathEl::MoveTo(p) => Command::MoveTo(v(p)),
            PathEl::LineTo(p) => Command::LineTo(v(p)),
            PathEl::QuadTo(a, p) => Command::QuadTo(v(a), v(p)),
            PathEl::CurveTo(a, b, p) => Command::CurveTo(v(a), v(b), v(p)),
            PathEl::ClosePath => Command::Close,
        })
        .collect();
    let scale = (size[0] / view[0]).min(size[1] / view[1]);
    let offset = [0, 1].map(|i| (size[i] - view[i] * scale) / 2.);
    let (w, h) = (size[0] as u32, size[1] as u32);
    let mut pen = Stroke::new(stroke.max(0.01));
    pen.cap(Cap::Round).join(Join::Round);
    let mut mask = Mask::new(&path);
    if stroke > 0. {
        mask.style(pen);
    } else {
        mask.style(Fill::EvenOdd);
    }
    mask.transform(Some(Transform::scale(scale, scale)))
        .render_offset((offset[0], offset[1]))
        .size(w, h);
    let (data, _) = mask.render();
    Some((data, [w, h], [0, 0]))
}

fn place(mut quad: Quad, slot: Slot, at: [i32; 2]) -> Quad {
    let side = ATLAS as f32;
    quad.area = [
        (at[0] + slot.offset[0]) as f32,
        (at[1] + slot.offset[1]) as f32,
        slot.size[0] as f32,
        slot.size[1] as f32,
    ];
    quad.uv = [
        slot.at[0] as f32 / side,
        slot.at[1] as f32 / side,
        slot.size[0] as f32 / side,
        slot.size[1] as f32 / side,
    ];
    quad
}
fn flat(a: Area) -> [f32; 4] {
    [a.x, a.y, a.w, a.h]
}
fn extent([width, height]: [u32; 2]) -> gpu::Extent3d {
    gpu::Extent3d {
        width,
        height,
        depth_or_array_layers: 1,
    }
}
fn bind(
    device: &gpu::Device,
    layout: &gpu::BindGroupLayout,
    view: &gpu::TextureView,
) -> gpu::BindGroup {
    device.create_bind_group(&gpu::BindGroupDescriptor {
        label: Some("interface texture"),
        layout,
        entries: &[gpu::BindGroupEntry {
            binding: 0,
            resource: gpu::BindingResource::TextureView(view),
        }],
    })
}

/// Names of pictures that are replaced often, followed by a kind and a number.
pub const LIVE: &str = "live ";
/// The kind of such a picture. A new one takes the place of the others of its kind.
pub(crate) fn live(name: &str) -> Option<&str> {
    let (kind, _) = name.strip_prefix(LIVE)?.rsplit_once(' ')?;
    Some(kind)
}

/// Upload with smaller copies, so shrunken pictures stay smooth.
fn upload(
    device: &gpu::Device,
    queue: &gpu::Queue,
    layout: &gpu::BindGroupLayout,
    picture: &Picture,
) -> gpu::BindGroup {
    // Copies of a whole screen are drawn at their own size.
    let most = if picture.width * picture.height > 3 << 20 {
        1
    } else {
        5
    };
    let levels = (picture.width.max(picture.height).ilog2() + 1).min(most);
    let mut size = [picture.width, picture.height];
    let mut data = picture.rgba.clone();
    let mut chain = data.clone();
    let mut at = size;
    for _ in 1..levels {
        let next = at.map(|s| (s / 2).max(1));
        let mut small = Vec::with_capacity((next[0] * next[1] * 4) as usize);
        for y in 0..next[1] {
            for x in 0..next[0] {
                let pixel = |dx: u32, dy: u32| {
                    let x = (x * 2 + dx).min(at[0] - 1);
                    let y = (y * 2 + dy).min(at[1] - 1);
                    ((y * at[0] + x) * 4) as usize
                };
                let from = [pixel(0, 0), pixel(1, 0), pixel(0, 1), pixel(1, 1)];
                for c in 0..4 {
                    let sum: u32 = from.iter().map(|i| u32::from(data[i + c])).sum();
                    small.push((sum / 4) as u8);
                }
            }
        }
        chain.extend_from_slice(&small);
        data = small;
        at = next;
    }
    size = size.map(|s| s.max(1));
    let texture = device.create_texture_with_data(
        queue,
        &gpu::TextureDescriptor {
            label: Some("picture"),
            size: extent(size),
            mip_level_count: levels,
            sample_count: 1,
            dimension: gpu::TextureDimension::D2,
            format: gpu::TextureFormat::Rgba8Unorm,
            usage: gpu::TextureUsages::TEXTURE_BINDING,
            texture_binding_view_dimension: None,
            view_formats: &[],
        },
        gpu::util::TextureDataOrder::LayerMajor,
        &chain,
    );
    bind(device, layout, &texture.create_view(&Default::default()))
}

#[test]
fn icons_with_repeated_arcs_draw_completely() {
    // A magnifier: two half circles from one command, then its handle.
    let path = "M10.500 4.500a6 6 0 1 1 0 12 6 6 0 0 1 0-12M15 15l4.500 4.500";
    let (data, [w, _], _) = draw_icon(path, [24.; 2], [24.; 2], 1.5).unwrap();
    let dark = |x: u32, y: u32| data[(y * w + x) as usize] > 60;
    for (x, y) in [(10, 4), (4, 10), (16, 10), (10, 16), (18, 18)] {
        assert!(dark(x, y), "Nothing at {x}, {y}");
    }
    assert!(!dark(10, 10));
    assert!(draw_icon("not a path", [24.; 2], [24.; 2], 1.).is_none());
}
