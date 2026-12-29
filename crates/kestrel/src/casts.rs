//! What casts shadows besides the blocks: the game's creatures and things once more, as the
//! sun or moon sees them. `World.java` has the official game draw this picture.
use kestrel_seam::{Casters, Lent};
use wgpu::util::DeviceExt;

const SHADER: &str = "
struct Sun { view: mat4x4f, cell: vec4i, rest: vec4f }
@group(0) @binding(0) var<uniform> sun: Sun;
@group(0) @binding(1) var pictures: texture_2d<f32>;
struct Point { @builtin(position) at: vec4f, @location(0) uv: vec2f, @location(1) alpha: f32 }
fn seen(p: vec3f, uv: vec2f, color: vec4f) -> Point {
  let at = sun.view * vec4f(p, 1.);
  // The matrix is made for OpenGL, where depth starts at -1.
  return Point(vec4f(at.xy, (at.z + at.w) * 0.5, at.w), uv, color.a);
}
@vertex fn moving(@location(0) p: vec3f, @location(1) uv: vec2f, @location(2) color: vec4f) -> Point {
  return seen(p, uv, color);
}
@vertex fn still(@location(0) p: vec3f, @location(1) uv: vec2f, @location(2) color: vec4f,
                 @location(3) origin: vec3i) -> Point {
  return seen(vec3f(origin - sun.cell.xyz) - sun.rest.xyz + p, uv, color);
}
@fragment fn far(v: Point) -> @location(0) f32 {
  let size = vec2f(textureDimensions(pictures));
  let texel = textureLoad(pictures, vec2i(clamp(v.uv * size, vec2f(0.), size - 1.)), 0);
  // Letters and what glows are never quite solid, and neither has a shadow.
  if v.alpha < 0.99 || texel.a < 0.5 { discard; }
  return v.at.z;
}";

pub struct Casts {
    pipes: [wgpu::RenderPipeline; 2],
    size: u32,
    stride: u64,
    picture: wgpu::TextureView,
    depth: wgpu::TextureView,
}
impl Casts {
    fn new(device: &wgpu::Device, size: u32, stride: u64) -> Self {
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("casts"),
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });
        let entry = |binding, visibility, ty| wgpu::BindGroupLayoutEntry {
            binding,
            visibility,
            ty,
            count: None,
        };
        let shape = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("casts"),
            entries: &[
                entry(
                    0,
                    wgpu::ShaderStages::VERTEX,
                    wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                ),
                entry(
                    1,
                    wgpu::ShaderStages::FRAGMENT,
                    wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                ),
            ],
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("casts"),
            bind_group_layouts: &[Some(&shape)],
            immediate_size: 0,
        });
        let corner = wgpu::VertexBufferLayout {
            array_stride: stride,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &[
                wgpu::VertexAttribute {
                    format: wgpu::VertexFormat::Float32x3,
                    offset: 0,
                    shader_location: 0,
                },
                wgpu::VertexAttribute {
                    format: wgpu::VertexFormat::Float32x2,
                    offset: 12,
                    shader_location: 1,
                },
                wgpu::VertexAttribute {
                    format: wgpu::VertexFormat::Unorm8x4,
                    offset: 24,
                    shader_location: 2,
                },
            ],
        };
        let origin = wgpu::VertexBufferLayout {
            array_stride: 12,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &wgpu::vertex_attr_array![3 => Sint32x3],
        };
        let formats = [
            wgpu::TextureFormat::R32Float,
            wgpu::TextureFormat::Depth32Float,
        ];
        let pipe = |entry, buffers: &[Option<wgpu::VertexBufferLayout<'_>>]| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("casts"),
                layout: Some(&layout),
                vertex: wgpu::VertexState {
                    module: &module,
                    entry_point: Some(entry),
                    compilation_options: Default::default(),
                    buffers,
                },
                primitive: Default::default(),
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: formats[1],
                    depth_write_enabled: Some(true),
                    depth_compare: Some(wgpu::CompareFunction::Less),
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                multisample: Default::default(),
                fragment: Some(wgpu::FragmentState {
                    module: &module,
                    entry_point: Some("far"),
                    compilation_options: Default::default(),
                    targets: &[Some(formats[0].into())],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let view = |format| {
            let texture = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("casts"),
                size: wgpu::Extent3d {
                    width: size,
                    height: size,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
                texture_binding_view_dimension: None,
            });
            texture.create_view(&Default::default())
        };
        let [picture, depth] = formats.map(view);
        Self {
            pipes: [
                pipe("moving", &[Some(corner.clone())]),
                pipe("still", &[Some(corner), Some(origin)]),
            ],
            size,
            stride,
            picture,
            depth,
        }
    }
}

/// Draw them into a picture as wide as `size` and answer with it.
pub fn draw(
    slot: &mut Option<Casts>,
    lent: &mut Lent<'_>,
    all: &Casters<'_>,
    sun: [f32; 16],
    size: u32,
) -> wgpu::TextureView {
    if !slot
        .as_ref()
        .is_some_and(|c| c.size == size && c.stride == all.stride)
    {
        *slot = None;
    }
    let casts = slot.get_or_insert_with(|| Casts::new(lent.device, size, all.stride));
    let cell = all.eye.map(f64::floor);
    let mut bytes: Vec<u8> = sun.iter().flat_map(|n| n.to_ne_bytes()).collect();
    bytes.extend(cell.iter().flat_map(|n| (*n as i32).to_ne_bytes()));
    bytes.extend([0; 4]);
    let rest = all
        .eye
        .iter()
        .zip(cell)
        .map(|(at, cell)| (at - cell) as f32);
    bytes.extend(rest.chain([0.]).flat_map(f32::to_ne_bytes));
    let sun = { lent.device }.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("casts"),
        contents: &bytes,
        usage: wgpu::BufferUsages::UNIFORM,
    });
    let group = lent.device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("casts"),
        layout: &casts.pipes[0].get_bind_group_layout(0),
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: sun.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::TextureView(all.pictures),
            },
        ],
    });
    let mut pass = lent.encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some("casts"),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view: &casts.picture,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations {
                load: wgpu::LoadOp::Clear(wgpu::Color::WHITE),
                store: wgpu::StoreOp::Store,
            },
        })],
        depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
            view: &casts.depth,
            depth_ops: Some(wgpu::Operations {
                load: wgpu::LoadOp::Clear(1.),
                store: wgpu::StoreOp::Discard,
            }),
            stencil_ops: None,
        }),
        ..Default::default()
    });
    pass.set_bind_group(0, &group, &[]);
    pass.set_pipeline(&casts.pipes[0]);
    pass.set_vertex_buffer(0, all.moving.slice(..));
    pass.set_index_buffer(all.corners.slice(..), wgpu::IndexFormat::Uint32);
    for (first, quads) in all.runs {
        pass.draw_indexed(0..quads * 6, first as i32, 0..1);
    }
    pass.set_pipeline(&casts.pipes[1]);
    pass.set_index_buffer(all.still_corners.slice(..), wgpu::IndexFormat::Uint32);
    for (vertices, origin, quads) in &all.still {
        pass.set_vertex_buffer(0, vertices.slice(..));
        pass.set_vertex_buffer(1, origin.slice(..));
        pass.draw_indexed(0..quads * 6, 0, 0..1);
    }
    casts.picture.clone()
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_shader_can_be_read() {
        wgpu::naga::front::wgsl::parse_str(super::SHADER).unwrap();
    }
}
