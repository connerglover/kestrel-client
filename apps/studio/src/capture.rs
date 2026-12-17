//! Explicit local, offscreen development capture. No desktop access.
use crate::paint::{Canvas, DrawStats, Painter};
use std::{error::Error, fs::File, io::BufWriter, path::Path, time::Duration};
use wgpu as gpu;

/// Persistent GPU session for offline testing. There is no desktop surface.
pub struct Offscreen {
    device: gpu::Device,
    queue: gpu::Queue,
    painter: Painter,
    format: gpu::TextureFormat,
}

pub const FORMAT: gpu::TextureFormat = gpu::TextureFormat::Rgba8UnormSrgb;

impl Offscreen {
    pub fn new() -> Result<Self, Box<dyn Error>> {
        Self::rgba8(true)
    }
    pub fn rgba8(srgb: bool) -> Result<Self, Box<dyn Error>> {
        Self::open(srgb, false)
    }

    /// Only the explicit profiler opts into hardware timestamp collection.
    pub fn profiling() -> Result<Self, Box<dyn Error>> {
        Self::open(true, true)
    }

    fn open(srgb: bool, timings: bool) -> Result<Self, Box<dyn Error>> {
        let format = if srgb {
            FORMAT
        } else {
            gpu::TextureFormat::Rgba8Unorm
        };
        let instance = gpu::Instance::default();
        let adapter = pollster::block_on(instance.request_adapter(&Default::default()))?;
        let info = adapter.get_info();
        eprintln!("GPU: {} ({:?})", info.name, info.backend);
        let timestamps = gpu::Features::TIMESTAMP_QUERY;
        let (device, queue) = if timings && adapter.features().contains(timestamps) {
            pollster::block_on(adapter.request_device(&gpu::DeviceDescriptor {
                required_features: timestamps,
                ..Default::default()
            }))?
        } else {
            pollster::block_on(adapter.request_device(&Default::default()))?
        };
        let painter = Painter::new(&device, &queue, format);
        Ok(Self {
            device,
            queue,
            painter,
            format,
        })
    }
    pub fn readback(&mut self, c: &Canvas) -> Result<(Vec<u8>, DrawStats), Box<dyn Error>> {
        self.readback_with(c, |_, _, _, _| Ok(false))
    }

    pub fn queue(&self) -> &gpu::Queue {
        &self.queue
    }

    pub fn device(&self) -> &gpu::Device {
        &self.device
    }

    /// Return true after encoding a host pass to retain its color under the HUD.
    /// Return false for a standalone HUD with the usual black background.
    pub fn readback_with(
        &mut self,
        c: &Canvas,
        host: impl FnOnce(
            &gpu::Queue,
            &mut gpu::CommandEncoder,
            &gpu::TextureView,
            [u32; 2],
        ) -> Result<bool, Box<dyn Error>>,
    ) -> Result<(Vec<u8>, DrawStats), Box<dyn Error>> {
        let Self {
            device,
            queue,
            painter,
            format,
        } = self;
        let width = c.width as u32;
        let height = c.height as u32;
        if width == 0
            || height == 0
            || width.max(height) > device.limits().max_texture_dimension_2d
            || u64::from(width) * u64::from(height) > 16 * 1024 * 1024
        {
            return Err("Invalid offscreen target dimensions".into());
        }
        let stride = (4 * width).next_multiple_of(256);
        let tex = device.create_texture(&gpu::TextureDescriptor {
            label: Some("test surface"),
            size: gpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: gpu::TextureDimension::D2,
            format: *format,
            usage: gpu::TextureUsages::RENDER_ATTACHMENT | gpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let output = device.create_buffer(&gpu::BufferDescriptor {
            label: None,
            size: u64::from(stride) * u64::from(height),
            usage: gpu::BufferUsages::MAP_READ | gpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let mut encoder = device.create_command_encoder(&Default::default());
        let view = tex.create_view(&Default::default());
        let stats = if host(queue, &mut encoder, &view, [width, height])? {
            painter.overlay(queue, &mut encoder, &view, c)
        } else {
            painter.render(queue, &mut encoder, &view, c)
        };
        encoder.copy_texture_to_buffer(
            tex.as_image_copy(),
            gpu::TexelCopyBufferInfo {
                buffer: &output,
                layout: gpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(stride),
                    rows_per_image: None,
                },
            },
            tex.size(),
        );
        let idx = queue.submit([encoder.finish()]);
        let (tx, rx) = std::sync::mpsc::channel();
        output.slice(..).map_async(gpu::MapMode::Read, move |r| {
            let _ = tx.send(r);
        });
        device.poll(gpu::PollType::Wait {
            submission_index: Some(idx),
            timeout: Some(Duration::from_secs(10)),
        })?;
        rx.recv_timeout(Duration::from_secs(1))??;
        let data = output.slice(..).get_mapped_range()?;
        let pixels: Vec<_> = data
            .chunks_exact(stride as usize)
            .flat_map(|row| &row[..(width * 4) as usize])
            .copied()
            .collect();
        Ok((pixels, stats))
    }
}

pub fn capture(c: &Canvas, path: &Path) -> Result<(), Box<dyn Error>> {
    let (pixels, stats) = Offscreen::new()?.readback(c)?;
    eprintln!(
        "{} instances, {} draw(s), {} bytes uploaded",
        stats.instances, stats.draws, stats.uploaded_bytes
    );
    let (width, height) = (c.width as u32, c.height as u32);
    let mut png = png::Encoder::new(BufWriter::new(File::create_new(path)?), width, height);
    png.set_color(png::ColorType::Rgba);
    png.set_depth(png::BitDepth::Eight);
    let mut writer = png.write_header()?;
    writer.write_image_data(&pixels)?;
    writer.finish()?;
    Ok(())
}
