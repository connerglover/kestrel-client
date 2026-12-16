//! A single, order-preserving instanced pass. The CPU keeps the glyph metrics,
//! and the GPU retains the atlas, backdrop, pipeline and instance buffer.
use bytemuck::{Pod, Zeroable};
use std::sync::OnceLock;
use wgpu::{self as gpu, util::DeviceExt};

const MAX: usize = 16_384;
const SIZE: usize = 1024;
const CELL: usize = 64;
const BASE: f32 = 40.;
const EXTRA: &str = "–←→↑↓×−·✓⌘›‹▲▼⊕◉●○…↩↪↔⌃⌄◆";
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Quad {
    clip: [f32; 4],
    pixels: [f32; 4],
    rgba: [f32; 4],
    uv: [f32; 4],
}
struct Glyph {
    m: fontdue::Metrics,
    uv: [f32; 4],
}
struct Atlas {
    glyphs: Vec<Glyph>,
    data: Vec<u8>,
}
fn atlas() -> &'static Atlas {
    static ATLAS: OnceLock<Atlas> = OnceLock::new();
    ATLAS.get_or_init(|| {
        let font = fontdue::Font::from_bytes(
            include_bytes!("../../../prototypes/Manrope.ttf").as_slice(),
            fontdue::FontSettings::default(),
        )
        .expect("bundled OFL typeface");
        let mut data = vec![0u8; SIZE * SIZE];
        let glyphs = (' '..='~')
            .chain(EXTRA.chars())
            .enumerate()
            .map(|(i, ch)| {
                let (m, bytes) = font.rasterize(ch, BASE);
                let x = i % 16 * CELL + 2;
                let y = i / 16 * CELL + 2;
                assert!(m.width < CELL - 3 && m.height < CELL - 3 && y + m.height < SIZE);
                for row in 0..m.height {
                    let from = row * m.width;
                    let dest = (y + row) * SIZE + x;
                    data[dest..dest + m.width].copy_from_slice(&bytes[from..from + m.width]);
                }
                Glyph {
                    m,
                    uv: [x, y, m.width, m.height].map(|v| v as f32 / SIZE as f32),
                }
            })
            .collect();
        Atlas { glyphs, data }
    })
}

pub struct Canvas {
    pub width: f32,
    pub height: f32,
    quads: Vec<Quad>,
}
impl Default for Canvas {
    fn default() -> Self {
        Self::new()
    }
}
impl Canvas {
    pub fn new() -> Self {
        Self {
            width: 1.,
            height: 1.,
            quads: Vec::with_capacity(1024),
        }
    }
    pub fn reset(&mut self, width: u32, height: u32) {
        self.width = width.max(1) as f32;
        self.height = height.max(1) as f32;
        self.quads.clear();
    }
    pub fn backdrop(&mut self) {
        let ratio = (self.width / self.height) / (1672. / 941.);
        let u = ratio.min(1.);
        let v = (1. / ratio).min(1.);
        self.emit(
            [0., 0., self.width, self.height],
            0.,
            2.,
            [255; 4],
            [(1. - u) / 2., (1. - v) / 2., u, v],
        )
    }
    fn emit(
        &mut self,
        [x, y, w, h]: [f32; 4],
        radius: f32,
        kind: f32,
        rgba: [u8; 4],
        uv: [f32; 4],
    ) {
        if self.quads.len() >= MAX
            || w <= 0.
            || h <= 0.
            || x >= self.width
            || y >= self.height
            || x + w <= 0.
            || y + h <= 0.
        {
            return;
        }
        self.quads.push(Quad {
            clip: [
                x * 2. / self.width - 1.,
                1. - y * 2. / self.height,
                w * 2. / self.width,
                -h * 2. / self.height,
            ],
            pixels: [w, h, radius.max(0.), kind],
            rgba: rgba.map(|v| f32::from(v) / 255.),
            uv,
        })
    }
    pub fn rect(&mut self, r: [f32; 4], radius: f32, color: [u8; 4]) {
        self.emit(r, radius, 0., color, [0.; 4])
    }
    pub fn measure(s: &str, size: f32) -> f32 {
        let atlas = atlas();
        s.chars()
            .map(|v| {
                atlas.glyphs[if v.is_ascii_graphic() || v == ' ' {
                    v as usize - 32
                } else {
                    31
                }]
                .m
                .advance_width
                    * size
                    / BASE
            })
            .sum()
    }
    pub fn text(&mut self, [x, y]: [f32; 2], s: &str, size: f32, color: [u8; 4]) -> f32 {
        let atlas = atlas();
        let factor = size / BASE;
        let mut dx = 0.;
        for ch in s.chars().take(4096) {
            let i = match ch {
                ' '..='~' => ch as usize - 32,
                _ => EXTRA.chars().position(|c| c == ch).map_or(31, |i| 95 + i),
            };
            let g = &atlas.glyphs[i];
            let m = g.m;
            if m.width > 0 {
                self.emit(
                    [
                        (x + dx + m.xmin as f32 * factor).round(),
                        (y + size * 0.89 - (m.height as i32 + m.ymin) as f32 * factor).round(),
                        m.width as f32 * factor,
                        m.height as f32 * factor,
                    ],
                    0.,
                    1.,
                    color,
                    g.uv,
                );
            }
            dx += m.advance_width * factor;
        }
        dx
    }
}
pub struct Painter {
    pipeline: gpu::RenderPipeline,
    bindings: gpu::BindGroup,
    buffer: gpu::Buffer,
}
impl Painter {
    pub fn new(device: &gpu::Device, queue: &gpu::Queue, format: gpu::TextureFormat) -> Self {
        let image = |width, height, format, data: &[u8]| {
            device
                .create_texture_with_data(
                    queue,
                    &gpu::TextureDescriptor {
                        label: Some("Kestrel immutable image"),
                        size: gpu::Extent3d {
                            width,
                            height,
                            depth_or_array_layers: 1,
                        },
                        mip_level_count: 1,
                        sample_count: 1,
                        dimension: gpu::TextureDimension::D2,
                        format,
                        usage: gpu::TextureUsages::TEXTURE_BINDING,
                        view_formats: &[],
                    },
                    Default::default(),
                    data,
                )
                .create_view(&Default::default())
        };
        let glyphs = image(
            SIZE as u32,
            SIZE as u32,
            gpu::TextureFormat::R8Unorm,
            &atlas().data,
        );
        let scene = {
            let data = include_bytes!("../../../prototypes/valley.png");
            let mut decoder = png::Decoder::new(std::io::Cursor::new(data.as_slice()))
                .read_info()
                .expect("bundled artwork");
            let mut rgb = vec![0; decoder.output_buffer_size().unwrap()];
            let info = decoder.next_frame(&mut rgb).unwrap();
            assert_eq!(info.color_type, png::ColorType::Rgb);
            let mut rgba = Vec::with_capacity(rgb.len() / 3 * 4);
            for px in rgb.as_chunks::<3>().0 {
                rgba.extend_from_slice(px);
                rgba.push(255)
            }
            image(
                info.width,
                info.height,
                gpu::TextureFormat::Rgba8Unorm,
                &rgba,
            )
        };
        let sampler = device.create_sampler(&gpu::SamplerDescriptor {
            min_filter: gpu::FilterMode::Linear,
            mag_filter: gpu::FilterMode::Linear,
            ..Default::default()
        });
        let module = device.create_shader_module(gpu::include_wgsl!("ui.wgsl"));
        let pipeline=device.create_render_pipeline(&gpu::RenderPipelineDescriptor{
            label:Some("Kestrel ordered compositor"),layout:None,
            vertex:gpu::VertexState{module:&module,entry_point:Some("vs"),compilation_options:Default::default(),buffers:&[Some(gpu::VertexBufferLayout{
                array_stride:std::mem::size_of::<Quad>() as u64,step_mode:gpu::VertexStepMode::Instance,
                attributes:&gpu::vertex_attr_array![0=>Float32x4,1=>Float32x4,2=>Float32x4,3=>Float32x4]})]},
            fragment:Some(gpu::FragmentState{module:&module,entry_point:Some(if format.is_srgb(){"fs_srgb"}else{"fs"}),compilation_options:Default::default(),targets:&[Some(gpu::ColorTargetState{format,blend:Some(gpu::BlendState::ALPHA_BLENDING),write_mask:gpu::ColorWrites::ALL})]}),
            depth_stencil:None,primitive:Default::default(),multisample:Default::default(),multiview_mask:None,cache:None
        });
        let bindings = device.create_bind_group(&gpu::BindGroupDescriptor {
            label: None,
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[
                gpu::BindGroupEntry {
                    binding: 0,
                    resource: gpu::BindingResource::TextureView(&glyphs),
                },
                gpu::BindGroupEntry {
                    binding: 1,
                    resource: gpu::BindingResource::TextureView(&scene),
                },
                gpu::BindGroupEntry {
                    binding: 2,
                    resource: gpu::BindingResource::Sampler(&sampler),
                },
            ],
        });
        let buffer = device.create_buffer(&gpu::BufferDescriptor {
            label: Some("Ordered quads"),
            size: (MAX * std::mem::size_of::<Quad>()) as u64,
            usage: gpu::BufferUsages::VERTEX | gpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        Self {
            pipeline,
            bindings,
            buffer,
        }
    }
    pub fn render(
        &self,
        queue: &gpu::Queue,
        encoder: &mut gpu::CommandEncoder,
        view: &gpu::TextureView,
        c: &Canvas,
    ) {
        if !c.quads.is_empty() {
            queue.write_buffer(&self.buffer, 0, bytemuck::cast_slice(&c.quads))
        }
        let mut pass = encoder.begin_render_pass(&gpu::RenderPassDescriptor {
            label: Some("Development surface"),
            color_attachments: &[Some(gpu::RenderPassColorAttachment {
                view,
                resolve_target: None,
                depth_slice: None,
                ops: gpu::Operations {
                    load: gpu::LoadOp::Clear(gpu::Color::BLACK),
                    store: gpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.bindings, &[]);
        pass.set_vertex_buffer(0, self.buffer.slice(..));
        pass.draw(0..6, 0..c.quads.len() as u32);
    }
}
