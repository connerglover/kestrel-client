// SPDX-License-Identifier: GPL-3.0-only
//! Headless solid-quad compositor. Synchronous readback is for verification only.
#![forbid(unsafe_code)]

pub mod glyphs;
pub mod graph;

use std::fmt;
use std::ops::Range;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
    mpsc,
};
use std::time::{Duration, Instant};

pub(crate) const MAX_QUADS: usize = 16_384;
const MAX_SIDE: u32 = 4096;
const MAX_COVERAGE: u64 = 64 * 1024 * 1024;
const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
// Float32x4 clip bounds followed by Unorm8x4 color.
const STRIDE: usize = 20;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Quad {
    /// Top-left x, y, width, height in pixels. Positive y points down.
    pub rect: [f32; 4],
    /// Straight linear RGBA. Premultiplied once by the vertex shader.
    pub rgba: [u8; 4],
}

#[derive(Debug, PartialEq, Eq)]
pub enum RenderError {
    Size,
    InvalidRect,
    Budget,
    Adapter,
    Device,
    Readback,
    NoFrame,
    Deadline,
}

impl fmt::Display for RenderError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Size => "offscreen dimensions must each be 1 to 4096 pixels",
            Self::InvalidRect => "rectangle has invalid dimensions or non-finite bounds",
            Self::Budget => "quad count or covered pixel budget exceeded",
            Self::Adapter => "no compatible graphics adapter available",
            Self::Device => "graphics device unavailable or failed, recreate the renderer",
            Self::Readback => "offscreen readback failed or timed out, recreate the renderer",
            Self::NoFrame => "no completed frame to capture",
            Self::Deadline => "offscreen draw deadline expired",
        })
    }
}
impl std::error::Error for RenderError {}

pub struct Renderer {
    name: String,
    device: wgpu::Device,
    queue: wgpu::Queue,
    failed: Arc<AtomicBool>,
    pipeline: wgpu::RenderPipeline,
    texture: wgpu::Texture,
    view: wgpu::TextureView,
    staging: wgpu::Buffer,
    pitch: u32,
    instances: wgpu::Buffer,
    // Confirmed resident prefix. A shorter draw leaves the tail intact.
    uploaded: Vec<u8>,
    last_upload_bytes: usize,
    completed: bool,
    scratch: Vec<u8>,
}

impl Renderer {
    /// Allocate one fixed-size offscreen target, a persistent instance buffer and a readback buffer.
    pub fn new(width: u32, height: u32) -> Result<Self, RenderError> {
        if !(1..=MAX_SIDE).contains(&width) || !(1..=MAX_SIDE).contains(&height) {
            return Err(RenderError::Size);
        }
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            ..Default::default()
        }))
        .map_err(|_| RenderError::Adapter)?;
        let (device, queue) = pollster::block_on(adapter.request_device(&Default::default()))
            .map_err(|_| RenderError::Device)?;
        // Suppress the default panic handler. An error invalidates the entire device epoch.
        let failed = Arc::new(AtomicBool::new(false));
        let fault = failed.clone();
        device.on_uncaptured_error(Arc::new(move |_: wgpu::Error| {
            fault.store(true, Ordering::Release)
        }));
        let lost = failed.clone();
        device.set_device_lost_callback(move |_, _| lost.store(true, Ordering::Release));

        let pipeline = pipeline(&device);
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("offscreen RGBA"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            dimension: wgpu::TextureDimension::D2,
            mip_level_count: 1,
            sample_count: 1,
            format: FORMAT,
            view_formats: &[],
            texture_binding_view_dimension: None,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        });
        let view = texture.create_view(&Default::default());
        let pitch = (width * 4).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        let staging = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("readback"),
            size: u64::from(pitch) * u64::from(height),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let instances = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("ordered quads"),
            size: (MAX_QUADS * STRIDE) as u64,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::VERTEX,
            mapped_at_creation: false,
        });
        if failed.load(Ordering::Acquire) {
            return Err(RenderError::Device);
        }
        Ok(Self {
            name: adapter.get_info().name,
            device,
            queue,
            failed,
            pipeline,
            texture,
            view,
            staging,
            pitch,
            instances,
            uploaded: Vec::new(),
            last_upload_bytes: 0,
            completed: false,
            scratch: Vec::new(),
        })
    }

    pub fn adapter_name(&self) -> &str {
        &self.name
    }

    /// Instance bytes written for the last successfully completed draw. Zero before
    /// the first success. Failed attempts leave this measurement unchanged.
    pub fn last_upload_bytes(&self) -> usize {
        self.last_upload_bytes
    }

    /// Clear to transparent, paint in slice order, and return tightly packed rows of
    /// premultiplied linear RGBA8, top row first. Input is validated before any GPU write.
    pub fn render(&mut self, quads: &[Quad]) -> Result<Vec<u8>, RenderError> {
        self.draw(quads, None, |renderer, mut encoder| {
            renderer.encode_copy(&mut encoder);
            renderer.readback(encoder.finish())
        })
    }

    /// Finish a draw without mapping or transferring pixels. The wait covers
    /// this submission only. It does not measure presentation or display time.
    pub fn draw_until(&mut self, quads: &[Quad], deadline: Instant) -> Result<(), RenderError> {
        self.draw(quads, Some(deadline), |renderer, encoder| {
            let index = renderer
                .queue
                .submit([encoder.finish()])
                .ok_or(RenderError::Device)?;
            let timeout = deadline
                .saturating_duration_since(Instant::now())
                .min(Duration::from_secs(5));
            renderer
                .device
                .poll(wgpu::PollType::Wait {
                    submission_index: Some(index),
                    timeout: Some(timeout),
                })
                .map_err(|_| RenderError::Deadline)?;
            if renderer.failed.load(Ordering::Acquire) {
                return Err(RenderError::Device);
            }
            if Instant::now() >= deadline {
                return Err(RenderError::Deadline);
            }
            Ok(())
        })
    }

    /// Read the most recent completed texture without redrawing or uploading.
    pub fn capture(&mut self) -> Result<Vec<u8>, RenderError> {
        if self.failed.load(Ordering::Acquire) {
            return Err(RenderError::Device);
        }
        if !self.completed {
            return Err(RenderError::NoFrame);
        }
        let mut encoder = self.device.create_command_encoder(&Default::default());
        self.encode_copy(&mut encoder);
        self.readback(encoder.finish())
            .inspect_err(|_| self.invalidate())
    }

    fn invalidate(&mut self) {
        self.failed.store(true, Ordering::Release);
        self.uploaded.clear();
        self.completed = false;
    }

    fn draw<T>(
        &mut self,
        quads: &[Quad],
        deadline: Option<Instant>,
        finish: impl FnOnce(&Self, wgpu::CommandEncoder) -> Result<T, RenderError>,
    ) -> Result<T, RenderError> {
        if self.failed.load(Ordering::Acquire) {
            return Err(RenderError::Device);
        }
        let size = self.texture.size();
        pack(&mut self.scratch, quads, size.width, size.height)?;
        let changed = upload_range(&self.uploaded, &self.scratch);
        if deadline.is_some_and(|end| Instant::now() >= end) {
            return Err(RenderError::Deadline);
        }
        if !changed.is_empty() {
            self.queue.write_buffer(
                &self.instances,
                changed.start as u64,
                &self.scratch[changed.clone()],
            );
        }
        let mut encoder = self.device.create_command_encoder(&Default::default());
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &self.view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            if !self.scratch.is_empty() {
                pass.set_pipeline(&self.pipeline);
                pass.set_vertex_buffer(0, self.instances.slice(..));
                pass.draw(0..4, 0..(self.scratch.len() / STRIDE) as u32);
            }
        }
        let result = finish(self, encoder).inspect_err(|_| self.invalidate())?;
        if changed.end > self.uploaded.len() {
            self.uploaded.resize(changed.end, 0);
        }
        self.last_upload_bytes = changed.len();
        self.uploaded[changed.clone()].copy_from_slice(&self.scratch[changed]);
        self.completed = true;
        Ok(result)
    }

    fn encode_copy(&self, encoder: &mut wgpu::CommandEncoder) {
        encoder.copy_texture_to_buffer(
            self.texture.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &self.staging,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(self.pitch),
                    rows_per_image: None,
                },
            },
            self.texture.size(),
        );
    }

    fn readback(&self, commands: wgpu::CommandBuffer) -> Result<Vec<u8>, RenderError> {
        let index = self.queue.submit([commands]).ok_or(RenderError::Device)?;
        let slice = self.staging.slice(..);
        let (send, recv) = mpsc::sync_channel(1);
        slice.map_async(wgpu::MapMode::Read, move |result| {
            let _ = send.send(result);
        });
        self.device
            .poll(wgpu::PollType::Wait {
                submission_index: Some(index),
                timeout: Some(Duration::from_secs(5)),
            })
            .map_err(|_| RenderError::Readback)?;
        if self.failed.load(Ordering::Acquire) || !matches!(recv.try_recv(), Ok(Ok(()))) {
            return Err(RenderError::Readback);
        }
        let mapped = slice
            .get_mapped_range()
            .map_err(|_| RenderError::Readback)?;
        let row_bytes = self.texture.width() as usize * 4;
        let mut pixels = Vec::with_capacity(row_bytes * self.texture.height() as usize);
        for row in mapped.chunks_exact(self.pitch as usize) {
            pixels.extend_from_slice(&row[..row_bytes]);
        }
        drop(mapped);
        self.staging.unmap();
        Ok(pixels)
    }
}

/// Smallest contiguous write covering all changes at their absolute offsets.
/// Both offset and length must be multiples of wgpu's copy alignment.
fn upload_range(resident: &[u8], frame: &[u8]) -> Range<usize> {
    const WORD: usize = wgpu::COPY_BUFFER_ALIGNMENT as usize;
    const { assert!(STRIDE.is_multiple_of(WORD)) };
    if resident.starts_with(frame) {
        return 0..0;
    }
    let old = resident.as_chunks::<WORD>().0;
    let new = frame.as_chunks::<WORD>().0;
    // Compare large equal regions in bulk. A word-by-word walk across a mostly
    // unchanged scene otherwise costs more CPU time than the upload it avoids.
    const BLOCK: usize = 1024 / WORD;
    let shared = old.len().min(new.len());
    let mut first = 0;
    while first + BLOCK <= shared && old[first..first + BLOCK] == new[first..first + BLOCK] {
        first += BLOCK;
    }
    while first < shared && old[first] == new[first] {
        first += 1;
    }
    let mut end = new.len();
    // Only trim a matching suffix at the same offsets. New bytes must be written.
    while end <= old.len() && end >= first + BLOCK && old[end - BLOCK..end] == new[end - BLOCK..end]
    {
        end -= BLOCK;
    }
    while end > first && end <= old.len() && old[end - 1] == new[end - 1] {
        end -= 1;
    }
    first * WORD..end * WORD
}

fn pack(output: &mut Vec<u8>, quads: &[Quad], width: u32, height: u32) -> Result<(), RenderError> {
    output.clear();
    if quads.len() > MAX_QUADS {
        return Err(RenderError::Budget);
    }
    let (w, h) = (width as f32, height as f32);
    let mut covered = 0u64;
    for q in quads {
        let [x, y, dx, dy] = q.rect;
        let (right, bottom) = (x + dx, y + dy);
        if dx < 0. || dy < 0. || ![x, y, right, bottom].into_iter().all(f32::is_finite) {
            return Err(RenderError::InvalidRect);
        }
        let (x, y, right, bottom) = (x.max(0.), y.max(0.), right.min(w), bottom.min(h));
        if x >= right || y >= bottom || q.rgba[3] == 0 {
            continue;
        }
        covered += (right.ceil() - x.floor()) as u64 * (bottom.ceil() - y.floor()) as u64;
        if covered > MAX_COVERAGE {
            return Err(RenderError::Budget);
        }
        for value in [
            2. * x / w - 1.,
            1. - 2. * y / h,
            2. * right / w - 1.,
            1. - 2. * bottom / h,
        ] {
            output.extend_from_slice(&value.to_le_bytes());
        }
        output.extend_from_slice(&q.rgba);
    }
    Ok(())
}

fn pipeline(device: &wgpu::Device) -> wgpu::RenderPipeline {
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("solid quads"),
        source: wgpu::ShaderSource::Wgsl(include_str!("quad.wgsl").into()),
    });
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("solid quads"),
        layout: None,
        cache: None,
        multiview_mask: None,
        depth_stencil: None,
        multisample: Default::default(),
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleStrip,
            ..Default::default()
        },
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: Some("vertex"),
            compilation_options: Default::default(),
            buffers: &[Some(wgpu::VertexBufferLayout {
                array_stride: STRIDE as u64,
                step_mode: wgpu::VertexStepMode::Instance,
                attributes: &wgpu::vertex_attr_array![0=>Float32x4,1=>Unorm8x4],
            })],
        },
        fragment: Some(wgpu::FragmentState {
            module: &shader,
            entry_point: Some("fragment"),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format: FORMAT,
                blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn changed_ranges_are_aligned_and_cover_new_bytes() {
        let old = [0; STRIDE * 3];
        assert_eq!(upload_range(&old, &old[..STRIDE]), 0..0);
        assert_eq!(upload_range(&old[..STRIDE], &old), STRIDE..old.len());
        for i in 0..old.len() {
            let mut new = old;
            new[i] = 1;
            let offset = i / 4 * 4;
            assert_eq!(upload_range(&old, &new), offset..offset + 4);
        }
        let mut shorter = [0; STRIDE * 2];
        shorter[5] = 1;
        shorter[22] = 1;
        assert_eq!(upload_range(&old, &shorter), 4..24);
        assert_eq!(upload_range(&shorter, &old), 4..old.len());
    }

    #[test]
    fn upload_metric_tracks_confirmed_resident_bytes() -> Result<(), RenderError> {
        let mut renderer = Renderer::new(2, 1)?;
        assert_eq!(renderer.last_upload_bytes(), 0);
        let left = Quad {
            rect: [0., 0., 1., 1.],
            rgba: [255; 4],
        };
        let right = Quad {
            rect: [1., 0., 1., 1.],
            rgba: [10, 20, 30, 255],
        };
        renderer.render(&[left])?;
        assert_eq!(renderer.last_upload_bytes(), STRIDE);
        renderer.render(&[left, right])?;
        assert_eq!(renderer.last_upload_bytes(), STRIDE);
        let recolored = Quad {
            rgba: [215, 20, 30, 255],
            ..right
        };
        let expected = [left.rgba, recolored.rgba].concat();
        assert_eq!(renderer.render(&[left, recolored])?, expected);
        assert_eq!(renderer.last_upload_bytes(), 4);

        let invalid = Quad {
            rect: [0., 0., -1., 1.],
            ..left
        };
        assert_eq!(
            renderer.render(&[right, invalid]),
            Err(RenderError::InvalidRect)
        );
        assert_eq!(renderer.last_upload_bytes(), 4);
        assert_eq!(renderer.render(&[left, recolored])?, expected);
        assert_eq!(renderer.last_upload_bytes(), 0);
        assert_eq!(renderer.render(&[left])?, [left.rgba, [0; 4]].concat());
        assert_eq!(renderer.last_upload_bytes(), 0);
        assert_eq!(renderer.render(&[])?, [0; 8]);
        assert_eq!(renderer.last_upload_bytes(), 0);
        assert_eq!(renderer.render(&[left, recolored])?, expected);
        assert_eq!(renderer.last_upload_bytes(), 0);

        // Model a device-lost notification without disrupting the real GPU.
        renderer.failed.store(true, Ordering::Release);
        assert_eq!(
            renderer.render(&[left, recolored]),
            Err(RenderError::Device)
        );
        Ok(())
    }

    #[test]
    fn invalid_inputs_and_work_budgets() {
        for size in [(0, 1), (2, u32::MAX), (MAX_SIDE + 1, 1)] {
            assert!(matches!(
                Renderer::new(size.0, size.1),
                Err(RenderError::Size)
            ));
        }
        let mut bytes = vec![];
        let solid = Quad {
            rect: [0., 0., 4096., 4096.],
            rgba: [255; 4],
        };
        for rect in [
            [0., f32::NAN, 1., 1.],
            [f32::MAX, 0., f32::MAX, 1.],
            [0., 0., -1., 1.],
        ] {
            assert_eq!(
                pack(&mut bytes, &[Quad { rect, ..solid }], 2, 2),
                Err(RenderError::InvalidRect)
            );
        }
        pack(&mut bytes, &[solid; 4], 4096, 4096).unwrap();
        assert_eq!(
            pack(&mut bytes, &[solid; 5], 4096, 4096),
            Err(RenderError::Budget)
        );
        let repeated = vec![solid; MAX_QUADS + 1];
        pack(&mut bytes, &repeated[..MAX_QUADS], 1, 1).unwrap();
        assert_eq!(bytes.len(), MAX_QUADS * STRIDE);
        assert_eq!(pack(&mut bytes, &repeated, 1, 1), Err(RenderError::Budget));
    }

    #[test]
    fn offscreen_order_clipping_and_reuse() -> Result<(), RenderError> {
        let mut r = Renderer::new(3, 2)?;
        let red = Quad {
            rect: [-1., 0., 3., 1.],
            rgba: [255, 0, 0, 255],
        };
        let blue = Quad {
            rect: [1., 0., 1., 2.],
            rgba: [0, 0, 255, 128],
        };
        let expected = [
            [255, 0, 0, 255],
            [127, 0, 128, 255],
            [0; 4],
            [0; 4],
            [0, 0, 128, 128],
            [0; 4],
        ]
        .concat();
        assert_eq!(r.render(&[red, blue])?, expected);
        assert_eq!(r.render(&[red, blue])?, expected);
        assert_eq!(r.render(&[blue, red])?[4..8], red.rgba);
        assert_eq!(r.render(&[])?, [0; 24]);
        Ok(())
    }
}
