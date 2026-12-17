//! A single, order-preserving instanced pass. The CPU keeps the glyph metrics,
//! and the GPU retains the atlas, backdrop, pipeline and instance buffer.
use bytemuck::{Pod, Zeroable};
use kestrel_styles::Style;
use wgpu::{self as gpu, util::DeviceExt};

const MAX: usize = 16_384;
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable, PartialEq)]
struct Quad {
    clip: [f32; 4],
    pixels: [f32; 4],
    // Color stops, stroke and direction share one 16-byte attribute block.
    rgba: [u8; 4],
    end: [u8; 4],
    stroke: [u8; 4],
    direction: [i16; 2],
    // Texture coordinates for images and glyphs, TL/TR/BR/BL radii for boxes.
    uv: [f32; 4],
}
struct Glyph {
    width: usize,
    height: usize,
    xmin: i32,
    ymin: i32,
    advance_width: f32,
    uv: [f32; 4],
}
include!(concat!(env!("OUT_DIR"), "/studio-glyphs.rs"));

pub struct Canvas {
    pub width: f32,
    pub height: f32,
    quads: Vec<Quad>,
}
fn glyph_index(ch: char) -> usize {
    match ch {
        ' '..='~' => ch as usize - 32,
        _ => EXTRA.chars().position(|c| c == ch).map_or(31, |i| 95 + i),
    }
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
        );
    }
    fn emit(
        &mut self,
        [x, y, w, h]: [f32; 4],
        radius: f32,
        kind: f32,
        rgba: [u8; 4],
        uv: [f32; 4],
    ) -> Option<&mut Quad> {
        if self.quads.len() >= MAX
            || w <= 0.
            || h <= 0.
            || x >= self.width
            || y >= self.height
            || x + w <= 0.
            || y + h <= 0.
        {
            return None;
        }
        self.quads.push(Quad {
            clip: [
                x * 2. / self.width - 1.,
                1. - y * 2. / self.height,
                w * 2. / self.width,
                -h * 2. / self.height,
            ],
            pixels: [w, h, radius.max(0.), kind],
            rgba,
            end: rgba,
            stroke: [0; 4],
            direction: [0; 2],
            uv,
        });
        self.quads.last_mut()
    }
    pub fn rect(&mut self, r: [f32; 4], radius: f32, color: [u8; 4]) {
        self.emit(r, 0., 0., color, [radius.max(0.); 4]);
    }
    /// Paint an ordered KSS box without a pipeline switch or intermediate texture.
    pub fn styled_box(&mut self, r: [f32; 4], style: Style) {
        let [x, y, w, h] = r;
        let scale = style.scale;
        let corners = style.radii(w / scale, h / scale).map(|v| v * scale);
        let fade = |mut color: [u8; 4]| {
            color[3] = (f32::from(color[3]) * style.opacity).round() as u8;
            color
        };
        if let Some(shadow) = style.shadow {
            // Analytic distance falloff stays constant-cost per pixel. The extra
            // footprint is capped independently of the logical HUD scale.
            let blur = (shadow.blur * scale).min(16.);
            let outer = [
                x + shadow.x * scale - blur,
                y + shadow.y * scale - blur,
                w + blur * 2.,
                h + blur * 2.,
            ];
            self.emit(outer, blur, 3., fade(shadow.color), corners);
        }
        let Some(q) = self.emit(r, 0., 0., fade(style.background), corners) else {
            return;
        };
        if let Some(g) = style.gradient {
            let (sin, cos) = g.angle.to_radians().sin_cos();
            q.direction = [sin, -cos].map(|v| (v * 32767.).round() as i16);
            q.rgba = fade(g.start);
            q.end = fade(g.end);
        }
        if let Some(border) = style.border {
            q.pixels[2] = (border.width * scale).min(w.min(h) * 0.5);
            q.stroke = fade(border.color);
        }
    }
    pub fn measure(s: &str, size: f32) -> f32 {
        s.chars()
            .take(4096)
            .map(|ch| GLYPHS[glyph_index(ch)].advance_width * (size / BASE))
            .sum()
    }
    pub fn text(&mut self, [x, y]: [f32; 2], s: &str, size: f32, color: [u8; 4]) -> f32 {
        let factor = size / BASE;
        let mut dx = 0.;
        for ch in s.chars().take(4096) {
            let m = &GLYPHS[glyph_index(ch)];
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
                    m.uv,
                );
            }
            dx += m.advance_width * factor;
        }
        dx
    }
}
/// One ordered draw, including text. Uploaded bytes exclude immutable resources.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DrawStats {
    pub instances: usize,
    pub draws: usize,
    pub uploaded_bytes: usize,
}

fn dirty_range(previous: &[Quad], next: &[Quad]) -> std::ops::Range<usize> {
    let first = previous
        .iter()
        .zip(next)
        .take_while(|(a, b)| a == b)
        .count();
    let mut end = next.len();
    while end > first && previous.get(end - 1) == Some(&next[end - 1]) {
        end -= 1;
    }
    first..end
}

pub struct Painter {
    pipeline: gpu::RenderPipeline,
    bindings: gpu::BindGroup,
    buffer: gpu::Buffer,
    last: Vec<Quad>,
}
impl Painter {
    pub fn new(device: &gpu::Device, queue: &gpu::Queue, format: gpu::TextureFormat) -> Self {
        Self::create(device, queue, format, true)
    }
    /// HUDs composited on another surface need no Studio artwork.
    pub fn for_overlay(
        device: &gpu::Device,
        queue: &gpu::Queue,
        format: gpu::TextureFormat,
    ) -> Self {
        Self::create(device, queue, format, false)
    }
    fn create(
        device: &gpu::Device,
        queue: &gpu::Queue,
        format: gpu::TextureFormat,
        backdrop: bool,
    ) -> Self {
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
            WIDTH,
            HEIGHT,
            gpu::TextureFormat::R8Unorm,
            include_bytes!(concat!(env!("OUT_DIR"), "/studio-atlas.bin")),
        );
        let scene = if backdrop {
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
        } else {
            image(1, 1, gpu::TextureFormat::Rgba8Unorm, &[0; 4])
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
                attributes:&gpu::vertex_attr_array![0=>Float32x4,1=>Float32x4,2=>Unorm8x4,3=>Unorm8x4,4=>Unorm8x4,5=>Snorm16x2,6=>Float32x4]})]},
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
            last: Vec::with_capacity(1024),
        }
    }
    pub fn render(
        &mut self,
        queue: &gpu::Queue,
        encoder: &mut gpu::CommandEncoder,
        view: &gpu::TextureView,
        c: &Canvas,
    ) -> DrawStats {
        self.paint(
            queue,
            encoder,
            view,
            c,
            gpu::LoadOp::Clear(gpu::Color::BLACK),
        )
    }
    /// Composite on a host frame without clearing its color attachment.
    pub fn overlay(
        &mut self,
        queue: &gpu::Queue,
        encoder: &mut gpu::CommandEncoder,
        view: &gpu::TextureView,
        c: &Canvas,
    ) -> DrawStats {
        self.paint(queue, encoder, view, c, gpu::LoadOp::Load)
    }
    fn paint(
        &mut self,
        queue: &gpu::Queue,
        encoder: &mut gpu::CommandEncoder,
        view: &gpu::TextureView,
        c: &Canvas,
        load: gpu::LoadOp<gpu::Color>,
    ) -> DrawStats {
        let changed = dirty_range(&self.last, &c.quads);
        self.last.truncate(c.quads.len());
        let updated = &c.quads[changed.clone()];
        if !updated.is_empty() {
            let offset = changed.start * std::mem::size_of::<Quad>();
            queue.write_buffer(&self.buffer, offset as u64, bytemuck::cast_slice(updated));
            self.last.resize(c.quads.len(), Quad::zeroed());
            self.last[changed].copy_from_slice(updated);
        }
        let mut pass = encoder.begin_render_pass(&gpu::RenderPassDescriptor {
            label: Some("Development surface"),
            color_attachments: &[Some(gpu::RenderPassColorAttachment {
                view,
                resolve_target: None,
                depth_slice: None,
                ops: gpu::Operations {
                    load,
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
        if !c.quads.is_empty() {
            pass.draw(0..6, 0..c.quads.len() as u32);
        }
        DrawStats {
            draws: usize::from(!c.quads.is_empty()),
            instances: c.quads.len(),
            uploaded_bytes: std::mem::size_of_val(updated),
        }
    }
}
