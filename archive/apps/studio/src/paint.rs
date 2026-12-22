//! A single, order-preserving instanced pass. The CPU keeps the glyph metrics,
//! and the GPU retains the atlas, backdrop, pipeline and instance buffer.
use crate::bitmap::BitmapFont;
use crate::sprite::{Placement, SpriteAtlas};
use bytemuck::{Pod, Zeroable};
use kestrel_runtime::theme::HudImage;
use kestrel_styles::BackgroundSize;
use kestrel_styles::{FontFamily, Style};
use std::sync::Arc;
use wgpu::{self as gpu, util::DeviceExt};

const MAX: usize = 16_384;
pub(crate) type Images = [Option<Arc<HudImage>>; 2];
pub(crate) fn load_images(data: &kestrel_store::Backgrounds) -> crate::Result<Images> {
    let decode = |encoded: &Option<String>| {
        encoded
            .as_deref()
            .map(HudImage::load)
            .transpose()
            .map(|image| image.map(Arc::new))
    };
    Ok([decode(&data.fps)?, decode(&data.keystrokes)?])
}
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
    pub(crate) images: Images,
    pub width: f32,
    pub height: f32,
    quads: Vec<Quad>,
    sprite_atlas: Option<Arc<SpriteAtlas>>,
    pub(crate) hud_font: Option<Arc<BitmapFont>>,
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
            images: Default::default(),
            height: 1.,
            quads: Vec::with_capacity(1024),
            hud_font: None,
            sprite_atlas: None,
        }
    }
    pub fn reset(&mut self, width: u32, height: u32) {
        self.width = width.max(1) as f32;
        self.height = height.max(1) as f32;
        self.quads.clear();
        self.images = Default::default();
        self.hud_font = None;
        self.sprite_atlas = None;
    }
    pub(crate) fn can_fit(&self, count: usize) -> bool {
        count <= MAX - self.quads.len()
    }
    /// Draw one mapped crop. All sprite quads between resets share an atlas.
    /// Returns false if the placement belongs to another atlas or is culled.
    pub fn sprite(&mut self, atlas: Arc<SpriteAtlas>, placement: Placement) -> bool {
        if atlas.id() != placement.atlas_id()
            || self
                .sprite_atlas
                .as_ref()
                .is_some_and(|active| active.id() != atlas.id())
        {
            return false;
        }
        let [w, h] = atlas.size().map(|n| n as f32);
        let [u, v, du, dv] = placement.uv();
        // The host mapped an integer crop. Keep its texel boundaries exact at
        // fractional destination scales and on non-power-of-two atlases.
        let texels = [u * w, v * h, du * w, dv * h].map(f32::round);
        if self
            .emit(placement.rect(), 0., 5., [255; 4], texels)
            .is_none()
        {
            return false;
        }
        self.sprite_atlas = Some(atlas);
        true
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
        self.paint_box(r, style, 0.);
    }
    pub(crate) fn image_box(&mut self, r: [f32; 4], style: Style, slot: usize) {
        if !style.background_image || self.images[slot].is_none() {
            return self.styled_box(r, style);
        }
        // Negative kinds are textured boxes. Keep the existing 64-byte instance
        // and one draw. The shader applies opacity once after compositing fills.
        let mode = match style.background_size {
            BackgroundSize::Cover => 0,
            BackgroundSize::Contain => 1,
            BackgroundSize::Stretch => 2,
            BackgroundSize::Tile => 3,
        };
        let encoded = (slot * 4 + mode) * 256 + (style.opacity * 255.).round() as usize;
        self.paint_box(r, style, -((encoded + 1) as f32));
    }
    fn paint_box(&mut self, r: [f32; 4], style: Style, kind: f32) {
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
        let fade = |color| if kind < 0. { color } else { fade(color) };
        let Some(q) = self.emit(r, 0., kind, fade(style.background), corners) else {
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
    /// Layout and painting use exactly the same advances. The fixed grid
    /// carries only a mask. KSS still controls color, opacity and scale.
    fn hud_glyph(&self, ch: char, size: f32, family: FontFamily) -> (f32, Option<[f32; 4]>) {
        if family == FontFamily::Resource
            && let Some(font) = self.hud_font.as_ref()
        {
            let tile = font.side / 16;
            if ch == ' ' {
                return (size * 0.5, None);
            }
            if let Some(w) = font.width(ch) {
                let code = ch as u32;
                let uv = [
                    ((code % 16) * tile) as f32,
                    ((code / 16) * tile) as f32,
                    w as f32,
                    tile as f32,
                ];
                return (size * (w as f32 / tile as f32 + 0.125), Some(uv));
            }
        }
        (GLYPHS[glyph_index(ch)].advance_width * (size / BASE), None)
    }

    pub fn hud_measure(&self, s: &str, size: f32, family: FontFamily) -> f32 {
        s.chars()
            .take(4096)
            .map(|ch| self.hud_glyph(ch, size, family).0)
            .sum()
    }

    pub fn hud_text(
        &mut self,
        [x, y]: [f32; 2],
        s: &str,
        size: f32,
        color: [u8; 4],
        family: FontFamily,
    ) -> f32 {
        let mut dx = 0.;
        for ch in s.chars().take(4096) {
            let (advance, uv) = self.hud_glyph(ch, size, family);
            if let Some(uv) = uv {
                self.emit(
                    [(x + dx).round(), y.round(), size * uv[2] / uv[3], size],
                    0.,
                    4.,
                    color,
                    uv,
                );
            } else if ch != ' ' {
                self.text([x + dx, y], ch.encode_utf8(&mut [0; 4]), size, color);
            }
            dx += advance;
        }
        dx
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
    pub font_bytes: usize,
    pub sprite_bytes: usize,
    pub image_bytes: usize,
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

fn bind_atlas(
    device: &gpu::Device,
    queue: &gpu::Queue,
    layout: &gpu::BindGroupLayout,
    label: &str,
    [width, height]: [u32; 2],
    format: gpu::TextureFormat,
    bytes: &[u8],
) -> gpu::BindGroup {
    let texture = device.create_texture_with_data(
        queue,
        &gpu::TextureDescriptor {
            label: Some(label),
            size: gpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            dimension: gpu::TextureDimension::D2,
            format,
            mip_level_count: 1,
            sample_count: 1,
            usage: gpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        },
        Default::default(),
        bytes,
    );
    device.create_bind_group(&gpu::BindGroupDescriptor {
        label: Some(label),
        layout,
        entries: &[gpu::BindGroupEntry {
            binding: 0,
            resource: gpu::BindingResource::TextureView(&texture.create_view(&Default::default())),
        }],
    })
}

fn bind_font(
    device: &gpu::Device,
    queue: &gpu::Queue,
    pipeline: &gpu::RenderPipeline,
    font: Option<&BitmapFont>,
) -> gpu::BindGroup {
    let (side, bytes) = font.map_or((1, &[0u8][..]), |f| (f.side, f.alpha.as_slice()));
    bind_atlas(
        device,
        queue,
        &pipeline.get_bind_group_layout(1),
        "Local HUD font mask",
        [side; 2],
        gpu::TextureFormat::R8Unorm,
        bytes,
    )
}

struct ImageBindings {
    images: Images,
    views: [gpu::TextureView; 2],
    empty: gpu::TextureView,
    group: gpu::BindGroup,
}
impl ImageBindings {
    fn bind(
        device: &gpu::Device,
        pipeline: &gpu::RenderPipeline,
        views: &[gpu::TextureView; 2],
    ) -> gpu::BindGroup {
        device.create_bind_group(&gpu::BindGroupDescriptor {
            label: Some("HUD backgrounds"),
            layout: &pipeline.get_bind_group_layout(3),
            entries: &[0, 1].map(|i| gpu::BindGroupEntry {
                binding: i as u32,
                resource: gpu::BindingResource::TextureView(&views[i]),
            }),
        })
    }
    fn new(device: &gpu::Device, pipeline: &gpu::RenderPipeline, empty: gpu::TextureView) -> Self {
        let views = [empty.clone(), empty.clone()];
        let group = Self::bind(device, pipeline, &views);
        Self {
            images: Default::default(),
            empty,
            views,
            group,
        }
    }
    fn update(
        &mut self,
        device: &gpu::Device,
        queue: &gpu::Queue,
        pipeline: &gpu::RenderPipeline,
        next: &Images,
    ) -> usize {
        let mut bytes = 0;
        let mut dirty = false;
        for (i, image) in next.iter().enumerate() {
            match (&self.images[i], image) {
                (None, None) => continue,
                (Some(old), Some(new)) if Arc::ptr_eq(old, new) => continue,
                _ => {}
            }
            self.views[i] = if let Some(data) = image {
                bytes += data.rgba.len();
                // Filter premultiplied samples so hidden RGB values at transparent
                // edges cannot bleed into a resized image.
                let mut pixels = data.rgba.clone();
                for p in pixels.as_chunks_mut::<4>().0 {
                    let alpha = u16::from(p[3]);
                    for c in &mut p[..3] {
                        *c = ((u16::from(*c) * alpha + 127) / 255) as u8;
                    }
                }
                device
                    .create_texture_with_data(
                        queue,
                        &gpu::TextureDescriptor {
                            label: Some("HUD background"),
                            size: gpu::Extent3d {
                                width: data.size[0],
                                height: data.size[1],
                                depth_or_array_layers: 1,
                            },
                            dimension: gpu::TextureDimension::D2,
                            mip_level_count: 1,
                            sample_count: 1,
                            format: gpu::TextureFormat::Rgba8Unorm,
                            usage: gpu::TextureUsages::TEXTURE_BINDING,
                            view_formats: &[],
                        },
                        Default::default(),
                        &pixels,
                    )
                    .create_view(&Default::default())
            } else {
                self.empty.clone()
            };
            self.images[i].clone_from(image);
            dirty = true;
        }
        if dirty {
            self.group = Self::bind(device, pipeline, &self.views);
        }
        bytes
    }
}

pub struct Painter {
    backgrounds: ImageBindings,
    device: gpu::Device,
    font: Option<Arc<BitmapFont>>,
    font_binding: gpu::BindGroup,
    empty_sprite_binding: gpu::BindGroup,
    sprite_binding: Option<(u64, gpu::BindGroup)>,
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
            device: device.clone(),
            backgrounds: ImageBindings::new(
                device,
                &pipeline,
                image(1, 1, gpu::TextureFormat::Rgba8Unorm, &[0; 4]),
            ),
            font: None,
            empty_sprite_binding: bind_atlas(
                device,
                queue,
                &pipeline.get_bind_group_layout(2),
                "Empty HUD sprite",
                [1; 2],
                gpu::TextureFormat::Rgba8Unorm,
                &[0; 4],
            ),
            sprite_binding: None,
            font_binding: bind_font(device, queue, &pipeline, None),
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
    /// Keep the last uploaded sprite sheet across hidden frames. Release it
    /// immediately when its resource selection ends, even if drawing stops.
    pub fn clear_sprites(&mut self) {
        self.sprite_binding = None;
    }

    fn paint(
        &mut self,
        queue: &gpu::Queue,
        encoder: &mut gpu::CommandEncoder,
        view: &gpu::TextureView,
        c: &Canvas,
        load: gpu::LoadOp<gpu::Color>,
    ) -> DrawStats {
        let same = match (&self.font, &c.hud_font) {
            (None, None) => true,
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            _ => false,
        };
        let mut font_bytes = 0;
        if !same {
            self.font_binding =
                bind_font(&self.device, queue, &self.pipeline, c.hud_font.as_deref());
            self.font.clone_from(&c.hud_font);
            font_bytes = self.font.as_ref().map_or(1, |font| font.alpha.len());
        }
        let image_bytes = self
            .backgrounds
            .update(&self.device, queue, &self.pipeline, &c.images);
        let mut sprite_bytes = 0;
        if let Some(atlas) = &c.sprite_atlas
            && self.sprite_binding.as_ref().map(|(id, _)| *id) != Some(atlas.id())
        {
            let binding = bind_atlas(
                &self.device,
                queue,
                &self.pipeline.get_bind_group_layout(2),
                "Local HUD sprites",
                atlas.size(),
                gpu::TextureFormat::Rgba8Unorm,
                atlas.rgba(),
            );
            self.sprite_binding = Some((atlas.id(), binding));
            sprite_bytes = atlas.rgba().len();
        }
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
        pass.set_bind_group(3, &self.backgrounds.group, &[]);
        pass.set_bind_group(0, &self.bindings, &[]);
        pass.set_bind_group(1, &self.font_binding, &[]);
        pass.set_bind_group(
            2,
            self.sprite_binding
                .as_ref()
                .map_or(&self.empty_sprite_binding, |(_, binding)| binding),
            &[],
        );
        pass.set_vertex_buffer(0, self.buffer.slice(..));
        if !c.quads.is_empty() {
            pass.draw(0..6, 0..c.quads.len() as u32);
        }
        DrawStats {
            draws: usize::from(!c.quads.is_empty()),
            instances: c.quads.len(),
            uploaded_bytes: std::mem::size_of_val(updated),
            font_bytes,
            image_bytes,
            sprite_bytes,
        }
    }
}
