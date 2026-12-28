//! Single-use offscreen color targets for trusted host captures.
use std::{fmt, sync::mpsc, time::Duration};
use wgpu as gpu;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    Format,
    Dimensions,
    BufferLimit,
    Poll,
    MapTimeout,
    Map,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Format => "unsupported offscreen color format",
            Self::Dimensions => "invalid offscreen target dimensions",
            Self::BufferLimit => "offscreen copy exceeds buffer limit",
            Self::Poll => "offscreen submission did not complete",
            Self::MapTimeout => "offscreen readback timed out",
            Self::Map => "offscreen buffer mapping failed",
        })
    }
}

impl std::error::Error for Error {}

#[derive(Debug, PartialEq, Eq)]
struct Layout {
    row: u32,
    stride: u32,
    bytes: u64,
    bgra: bool,
}

impl Layout {
    fn new(
        format: gpu::TextureFormat,
        [width, height]: [u32; 2],
        limits: &gpu::Limits,
    ) -> Result<Self, Error> {
        use gpu::TextureFormat::*;
        let bgra = match format {
            Rgba8Unorm | Rgba8UnormSrgb => false,
            Bgra8Unorm | Bgra8UnormSrgb => true,
            _ => return Err(Error::Format),
        };
        if width == 0
            || height == 0
            || width.max(height) > limits.max_texture_dimension_2d
            || u64::from(width) * u64::from(height) > 16 * 1024 * 1024
        {
            return Err(Error::Dimensions);
        }
        // The pixel cap bounds a nonempty row to 64 MiB before alignment.
        let row = width * 4;
        let stride = row.next_multiple_of(gpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        let bytes = u64::from(stride) * u64::from(height);
        if bytes > limits.max_buffer_size || bytes > isize::MAX as u64 {
            return Err(Error::BufferLimit);
        }
        Ok(Self {
            row,
            stride,
            bytes,
            bgra,
        })
    }

    fn rgba(&self, mapped: &[u8]) -> Result<Vec<u8>, Error> {
        if mapped.len() as u64 != self.bytes {
            return Err(Error::Map);
        }
        let rows = mapped.chunks_exact(self.stride as usize);
        let mut pixels = Vec::with_capacity(rows.len() * self.row as usize);
        for row in rows {
            pixels.extend_from_slice(&row[..self.row as usize]);
        }
        if self.bgra {
            for pixel in pixels.as_chunks_mut::<4>().0 {
                pixel.swap(0, 2);
            }
        }
        Ok(pixels)
    }
}

/// Encode into this view and pass the same device's queue and encoder to read.
pub struct Target {
    device: gpu::Device,
    view: gpu::TextureView,
    output: gpu::Buffer,
    layout: Layout,
}

impl Target {
    pub fn new(
        device: &gpu::Device,
        format: gpu::TextureFormat,
        size: [u32; 2],
    ) -> Result<Self, Error> {
        let layout = Layout::new(format, size, &device.limits())?;
        let texture = device.create_texture(&gpu::TextureDescriptor {
            label: Some("offscreen color"),
            size: gpu::Extent3d {
                width: size[0],
                height: size[1],
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: gpu::TextureDimension::D2,
            format,
            usage: gpu::TextureUsages::RENDER_ATTACHMENT | gpu::TextureUsages::COPY_SRC,
            texture_binding_view_dimension: None,
            view_formats: &[],
        });
        let output = device.create_buffer(&gpu::BufferDescriptor {
            label: Some("offscreen readback"),
            size: layout.bytes,
            usage: gpu::BufferUsages::MAP_READ | gpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        Ok(Self {
            device: device.clone(),
            view: texture.create_view(&Default::default()),
            output,
            layout,
        })
    }

    pub fn view(&self) -> &gpu::TextureView {
        &self.view
    }

    /// Submit once, wait for this copy and return contiguous RGBA8 rows.
    /// Channel values retain the target's original linear or sRGB encoding.
    pub fn read(
        self,
        queue: &gpu::Queue,
        mut encoder: gpu::CommandEncoder,
    ) -> Result<Vec<u8>, Error> {
        let texture = self.view.texture();
        encoder.copy_texture_to_buffer(
            texture.as_image_copy(),
            gpu::TexelCopyBufferInfo {
                buffer: &self.output,
                layout: gpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(self.layout.stride),
                    rows_per_image: None,
                },
            },
            texture.size(),
        );
        let index = queue.submit([encoder.finish()]);
        let (tx, rx) = mpsc::channel();
        let slice = self.output.slice(..);
        slice.map_async(gpu::MapMode::Read, move |result| {
            let _ = tx.send(result);
        });
        self.device
            .poll(gpu::PollType::Wait {
                submission_index: index,
                timeout: Some(Duration::from_secs(10)),
            })
            .map_err(|_| Error::Poll)?;
        rx.recv_timeout(Duration::from_secs(1))
            .map_err(|err| match err {
                mpsc::RecvTimeoutError::Timeout => Error::MapTimeout,
                mpsc::RecvTimeoutError::Disconnected => Error::Map,
            })?
            .map_err(|_| Error::Map)?;
        let mapped = slice.get_mapped_range().map_err(|_| Error::Map)?;
        self.layout.rgba(&mapped)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpu::TextureFormat::*;

    #[test]
    fn rejects_invalid_extents_and_checks_padded_buffer_size() {
        let mut limits = gpu::Limits {
            max_texture_dimension_2d: 8192,
            max_buffer_size: 64 << 20,
            ..Default::default()
        };
        for size in [
            [0, 1],
            [1, 0],
            [8193, 1],
            [1, 8193],
            [4096, 4097],
            [u32::MAX; 2],
        ] {
            assert_eq!(
                Layout::new(Rgba8Unorm, size, &limits),
                Err(Error::Dimensions)
            );
        }
        let max = Layout::new(Rgba8Unorm, [4096; 2], &limits).unwrap();
        assert_eq!(max.bytes, 64 << 20);
        assert_eq!(max.stride, max.row);
        limits.max_buffer_size = 1023;
        assert_eq!(
            Layout::new(Rgba8Unorm, [65, 2], &limits),
            Err(Error::BufferLimit)
        );
        limits.max_buffer_size = 1024;
        let padded = Layout::new(Rgba8Unorm, [65, 2], &limits).unwrap();
        assert_eq!((padded.row, padded.stride, padded.bytes), (260, 512, 1024));
    }

    #[test]
    fn only_normalized_eight_bit_color_is_supported() {
        for format in [Rgba8Uint, Rgba8Snorm, Rgba16Float, Depth32Float, R8Unorm] {
            assert_eq!(
                Layout::new(format, [1, 1], &Default::default()),
                Err(Error::Format)
            );
        }
    }

    #[test]
    fn strips_padding_and_preserves_alpha_and_encoding() {
        let mut rows = [255; 512];
        rows[..4].copy_from_slice(&[1, 2, 3, 4]);
        rows[256..260].copy_from_slice(&[5, 6, 7, 8]);
        for (format, expected) in [
            (Rgba8Unorm, [1, 2, 3, 4, 5, 6, 7, 8]),
            (Rgba8UnormSrgb, [1, 2, 3, 4, 5, 6, 7, 8]),
            (Bgra8Unorm, [3, 2, 1, 4, 7, 6, 5, 8]),
            (Bgra8UnormSrgb, [3, 2, 1, 4, 7, 6, 5, 8]),
        ] {
            let layout = Layout::new(format, [1, 2], &Default::default()).unwrap();
            assert_eq!(layout.rgba(&rows).unwrap(), expected);
            assert_eq!(layout.rgba(&rows[..511]), Err(Error::Map));
        }
    }
}
