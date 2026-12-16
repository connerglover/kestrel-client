//! Explicit local, offscreen development capture. No desktop access.
use crate::paint::{Canvas, Painter};
use std::{error::Error, fs::File, io::BufWriter, path::Path, time::Duration};
use wgpu as gpu;

pub fn capture(c: &Canvas, path: &Path) -> Result<(), Box<dyn Error>> {
    let instance = gpu::Instance::default();
    let adapter = pollster::block_on(instance.request_adapter(&Default::default()))?;
    let info = adapter.get_info();
    eprintln!("GPU: {} ({:?})", info.name, info.backend);
    let (device, queue) = pollster::block_on(adapter.request_device(&Default::default()))?;
    let width = c.width as u32;
    let height = c.height as u32;
    let stride = (4 * width).next_multiple_of(256);
    let format = gpu::TextureFormat::Rgba8UnormSrgb;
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
        format,
        usage: gpu::TextureUsages::RENDER_ATTACHMENT | gpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let output = device.create_buffer(&gpu::BufferDescriptor {
        label: None,
        size: u64::from(stride) * u64::from(height),
        usage: gpu::BufferUsages::MAP_READ | gpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let painter = Painter::new(&device, &queue, format);
    let mut encoder = device.create_command_encoder(&Default::default());
    painter.render(
        &queue,
        &mut encoder,
        &tex.create_view(&Default::default()),
        c,
    );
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
    let mut png = png::Encoder::new(BufWriter::new(File::create_new(path)?), width, height);
    png.set_color(png::ColorType::Rgba);
    png.set_depth(png::BitDepth::Eight);
    let mut writer = png.write_header()?;
    writer.write_image_data(&pixels)?;
    writer.finish()?;
    Ok(())
}
