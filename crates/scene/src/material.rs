//! CPU-side material preparation. Call outside the frame loop with host-supplied data.
use png::{BitDepth, ColorType, DecodeOptions, Decoder, Limits, Transformations};
use std::io::{self, Cursor, Error, ErrorKind::InvalidData};

const MAX_FILE: usize = 4 << 20;
const MAX_INPUT: usize = 32 << 20;
const MAX_LAYERS_BYTES: usize = 64 << 20;

/// Tightly packed, top-to-bottom sRGB RGBA8 layers. Layer zero is white so
/// that an unassigned cell keeps its palette color when sampled.
pub struct Materials {
    pub(crate) side: u32,
    pub(crate) layers: Vec<u8>,
    pub(crate) lookup: [u32; 256],
}

impl Default for Materials {
    fn default() -> Self {
        Self {
            side: 1,
            layers: vec![255; 4],
            lookup: [0; 256],
        }
    }
}

impl Materials {
    /// Decode one static, opaque PNG per supplied cell ID (1–255), in input order.
    /// Supply square sRGB images in power-of-two sizes up to 512. Smaller tiles
    /// repeat each texel to match the largest. Input is limited to 4 MiB
    /// per PNG and 32 MiB total. The array including white is limited to 64 MiB.
    pub fn decode<'a>(entries: impl IntoIterator<Item = (u8, &'a [u8])>) -> io::Result<Self> {
        let mut materials = Self::default();
        let mut images = Vec::new();
        let mut total = 0;
        for (id, bytes) in entries {
            let layer = &mut materials.lookup[id as usize];
            if id == 0 || *layer != 0 {
                return Err(Error::new(InvalidData, "zero or duplicate material ID"));
            }
            if bytes.len() > MAX_FILE || total + bytes.len() > MAX_INPUT {
                return Err(Error::new(InvalidData, "material input exceeds byte limit"));
            }
            total += bytes.len();
            images.push(bytes);
            *layer = images.len() as u32;
        }

        let count = images.len() + 1;
        // Size every layer before allocating. One high-res override can raise
        // the storage requirement for all the lower-resolution fallbacks.
        for bytes in &images {
            let mut header =
                Decoder::new_with_limits(Cursor::new(*bytes), Limits { bytes: MAX_FILE });
            let (side, height) = header.read_header_info()?.size();
            if side != height || side > 512 || !side.is_power_of_two() {
                return Err(Error::new(InvalidData, "invalid material dimensions"));
            }
            materials.side = materials.side.max(side);
        }
        let stride = (materials.side * materials.side * 4) as usize;
        if count * stride > MAX_LAYERS_BYTES {
            return Err(Error::new(InvalidData, "material array exceeds byte limit"));
        }
        materials.layers = vec![255; count * stride];
        let mut scratch = Vec::new();
        let mut small = Vec::new();
        let mut options = DecodeOptions::default();
        options.set_ignore_text_chunk(true);
        options.set_ignore_iccp_chunk(true);
        options.set_ignore_checksums(false);
        options.set_skip_ancillary_crc_failures(false);
        for (index, bytes) in images.into_iter().enumerate() {
            let mut input = Cursor::new(bytes);
            let mut decoder = Decoder::new_with_options(&mut input, options.clone());
            decoder.set_limits(Limits { bytes: MAX_FILE });
            decoder.set_transformations(Transformations::ALPHA);
            let start = (index + 1) * stride;
            let target = &mut materials.layers[start..start + stride];
            let mut reader = decoder.read_info()?;
            if reader.info().animation_control.is_some() || reader.info().frame_control.is_some() {
                return Err(Error::new(
                    InvalidData,
                    "animated materials are unsupported",
                ));
            }
            let size = reader.output_buffer_size().ok_or(InvalidData)?;
            scratch.resize(size, 0);
            let frame = reader.next_frame(&mut scratch)?;
            reader.finish()?;
            if input.position() != bytes.len() as u64 {
                return Err(Error::new(InvalidData, "trailing data after material"));
            }
            if frame.width == materials.side {
                copy_opaque(&frame, &scratch, target)?;
            } else {
                let width = frame.width as usize;
                small.resize(width * width * 4, 0);
                copy_opaque(&frame, &scratch, &mut small)?;
                let side = materials.side as usize;
                let factor = side / width;
                for (y, row) in target.chunks_exact_mut(side * 4).enumerate() {
                    let start = (y / factor) * width * 4;
                    for (x, pixel) in row.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                        let from = start + (x / factor) * 4;
                        pixel.copy_from_slice(&small[from..from + 4]);
                    }
                }
            }
        }
        Ok(materials)
    }
}

fn copy_opaque(frame: &png::OutputInfo, pixels: &[u8], target: &mut [u8]) -> io::Result<()> {
    // ALPHA expands palette and transparency. Keep both bytes of 16-bit alpha
    // through validation. Stripping to 8 bits first would accept 0xfffe.
    let step = match frame.bit_depth {
        BitDepth::Eight => 1,
        BitDepth::Sixteen => 2,
        _ => return Err(Error::new(InvalidData, "unsupported material depth")),
    };
    let channels = match frame.color_type {
        ColorType::Rgba => 4,
        ColorType::GrayscaleAlpha => 2,
        _ => return Err(Error::new(InvalidData, "unsupported material format")),
    };
    let (output, _) = target.as_chunks_mut::<4>();
    if pixels.len() != output.len() * channels * step {
        return Err(Error::new(InvalidData, "unexpected material pixel count"));
    }
    for (src, dst) in pixels.chunks_exact(channels * step).zip(output) {
        if src[(channels - 1) * step..].iter().any(|&a| a != 255) {
            return Err(Error::new(InvalidData, "materials must be opaque"));
        }
        let rgb = if channels == 2 {
            [src[0]; 3]
        } else {
            [src[0], src[step], src[step * 2]]
        };
        dst[..3].copy_from_slice(&rgb);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn encode(
        width: u32,
        height: u32,
        pixels: &[u8],
        configure: impl FnOnce(&mut png::Encoder<&mut Vec<u8>>),
    ) -> Vec<u8> {
        let mut file = Vec::new();
        let mut encoder = png::Encoder::new(&mut file, width, height);
        configure(&mut encoder);
        let mut writer = encoder.write_header().unwrap();
        writer.write_image_data(pixels).unwrap();
        writer.finish().unwrap();
        file
    }

    fn gray(width: u32, height: u32) -> Vec<u8> {
        encode(width, height, &vec![123; (width * height) as usize], |_| {})
    }

    #[test]
    fn empty_and_unmapped_cells_use_white() {
        for m in [Materials::default(), Materials::decode([]).unwrap()] {
            assert_eq!(m.side, 1);
            assert_eq!(m.lookup, [0; 256]);
            assert_eq!(m.layers, [255; 4]);
        }
        let rgb = encode(2, 2, &[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12], |e| {
            e.set_color(ColorType::Rgb)
        });
        let gray = gray(2, 2);
        let m = Materials::decode([(255, rgb.as_slice()), (1, &gray)]).unwrap();
        assert_eq!(m.side, 2);
        assert_eq!(
            (m.lookup[0], m.lookup[1], m.lookup[2], m.lookup[255]),
            (0, 2, 0, 1)
        );
        assert_eq!(&m.layers[..16], &[255; 16]);
        assert_eq!(
            &m.layers[16..32],
            &[1, 2, 3, 255, 4, 5, 6, 255, 7, 8, 9, 255, 10, 11, 12, 255]
        );
        assert_eq!(&m.layers[32..], &[123, 123, 123, 255].repeat(4));
    }

    #[test]
    fn all_nonzero_ids_are_available_once() {
        let file = gray(1, 1);
        let m = Materials::decode((1..=255).map(|id| (id, file.as_slice()))).unwrap();
        assert_eq!(m.lookup, std::array::from_fn(|id| id as u32));
        assert_eq!(m.layers.len(), 256 * 4);
        assert!(Materials::decode([(0, file.as_slice())]).is_err());
        assert!(Materials::decode([(5, file.as_slice()); 2]).is_err());
    }

    #[test]
    fn rejects_invalid_dimensions() {
        for file in [gray(2, 1), gray(3, 3), gray(1024, 1024)] {
            assert!(Materials::decode([(1, file.as_slice())]).is_err());
        }
    }

    #[test]
    fn mixed_size_nearest_preserves_texels_in_both_orders() {
        let tile = encode(2, 2, &[11, 22, 33, 44], |_| {});
        let large = gray(4, 4);
        let mut entries = [(1, tile.as_slice()), (2, large.as_slice())];
        for _ in 0..2 {
            let m = Materials::decode(entries).unwrap();
            let i = m.lookup[1] as usize * 64;
            assert_eq!(m.side, 4);
            assert_eq!(
                m.layers[i..i + 64]
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .map(|p| p[0])
                    .collect::<Vec<_>>(),
                [
                    11, 11, 22, 22, 11, 11, 22, 22, 33, 33, 44, 44, 33, 33, 44, 44
                ]
            );
            entries.reverse();
        }
        let mut items = vec![(1, large.as_slice()); 64];
        for (i, item) in items.iter_mut().enumerate() {
            item.0 = (i + 1) as u8;
        }
        let high = gray(512, 512);
        items[63].1 = &high;
        assert!(Materials::decode(items).is_err());
    }

    #[test]
    fn checks_compressed_and_expanded_limits_before_decoding_pixels() {
        let input = vec![0; MAX_FILE + 1];
        for result in [
            Materials::decode([(1, input.as_slice())]),
            Materials::decode((1..=9).map(|id| (id, &input[..MAX_FILE]))),
        ] {
            assert_eq!(
                result.err().unwrap().to_string(),
                "material input exceeds byte limit"
            );
        }
        let file = gray(512, 512);
        assert!(Materials::decode([(1, file.as_slice())]).is_ok());
        // 64 supplied layers plus white would retain 65 MiB.
        assert!(Materials::decode((1..=64).map(|id| (id, file.as_slice()))).is_err());
    }

    #[test]
    fn validates_transparency_before_downsampling() {
        let rgba16 = |alpha| {
            encode(1, 1, &[12, 1, 34, 2, 56, 3, 255, alpha], |e| {
                e.set_color(ColorType::Rgba);
                e.set_depth(BitDepth::Sixteen);
            })
        };
        let valid = rgba16(255);
        let m = Materials::decode([(1, valid.as_slice())]).unwrap();
        assert_eq!(&m.layers[4..], &[12, 34, 56, 255]);
        let indexed = encode(1, 1, &[0], |e| {
            e.set_color(ColorType::Indexed);
            e.set_palette(vec![9, 8, 7]);
            e.set_trns(vec![0]);
        });
        let rgba = encode(1, 1, &[9, 8, 7, 254], |e| e.set_color(ColorType::Rgba));
        for file in [rgba16(254), indexed, rgba] {
            assert!(Materials::decode([(1, valid.as_slice()), (2, &file)]).is_err());
        }
    }

    #[test]
    fn rejects_animation_truncation_corruption_and_trailing_data() {
        let animated = encode(1, 1, &[7], |e| e.set_animated(1, 0).unwrap());
        assert!(Materials::decode([(1, animated.as_slice())]).is_err());
        let mut file = gray(1, 1);
        let length = file.len();
        for n in 0..length {
            assert!(Materials::decode([(1, &file[..n])]).is_err());
        }
        file.push(0);
        assert!(Materials::decode([(1, file.as_slice())]).is_err());
        file.pop();
        file[length - 1] ^= 1;
        assert!(Materials::decode([(1, file.as_slice())]).is_err());
    }
}
