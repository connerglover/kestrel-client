//! Decode one bounded, static texture. The caller must also cap the file read.

use png::{BitDepth, ColorType, DecodeOptions, Decoder, Limits, Transformations};
use std::io::Cursor;

const MAX_BYTES: usize = 64 * 1024;

fn invalid_png(_: png::DecodingError) -> String {
    "Invalid or over-budget texture PNG".into()
}

/// Return row-major, straight-alpha RGBA8 samples without applying color profiles.
pub fn decode(bytes: &[u8]) -> Result<[[u8; 4]; 256], String> {
    if bytes.len() > MAX_BYTES {
        return Err("Texture PNG exceeds 64 KiB".into());
    }
    let mut options = DecodeOptions::default();
    options.set_ignore_checksums(false);
    options.set_skip_ancillary_crc_failures(false);
    options.set_ignore_text_chunk(true);
    options.set_ignore_iccp_chunk(true);

    let mut cursor = Cursor::new(bytes);
    let mut decoder = Decoder::new_with_options(&mut cursor, options);
    // The library's allocation limit is best effort. Bound input and output separately.
    decoder.set_limits(Limits { bytes: MAX_BYTES });
    decoder.set_transformations(Transformations::normalize_to_color8());
    let header = decoder.read_header_info().map_err(invalid_png)?;
    if (header.width, header.height) != (16, 16) {
        return Err("Expected a 16 by 16 texture".into());
    }

    let mut reader = decoder.read_info().map_err(invalid_png)?;
    if reader.info().animation_control.is_some() || reader.info().frame_control.is_some() {
        return Err("Animated textures are unsupported".into());
    }
    let mut samples = [0; 256 * 4];
    let frame = reader.next_frame(&mut samples).map_err(invalid_png)?;
    reader.finish().map_err(invalid_png)?;
    if cursor.position() != bytes.len() as u64 {
        return Err("Trailing bytes after the PNG".into());
    }

    let channels = frame.color_type.samples();
    if (frame.width, frame.height) != (16, 16)
        || frame.bit_depth != BitDepth::Eight
        || frame.color_type == ColorType::Indexed
        || frame.line_size != 16 * channels
    {
        return Err("Unsupported texture samples".into());
    }
    let mut pixels = [[0; 4]; 256];
    for (pixel, sample) in pixels.iter_mut().zip(samples.chunks_exact(channels)) {
        *pixel = match *sample {
            [gray] => [gray, gray, gray, 255],
            [gray, alpha] => [gray, gray, gray, alpha],
            [r, g, b] => [r, g, b, 255],
            [r, g, b, a] => [r, g, b, a],
            _ => return Err("Unsupported texture channels".into()),
        };
    }
    Ok(pixels)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(
        color: ColorType,
        depth: BitDepth,
        data: &[u8],
        width: u32,
        animate: bool,
    ) -> Vec<u8> {
        let mut bytes = Vec::new();
        {
            let mut encoder = png::Encoder::new(&mut bytes, width, 16);
            encoder.set_color(color);
            encoder.set_depth(depth);
            if color == ColorType::Indexed {
                encoder.set_palette(vec![9, 8, 7, 3, 2, 1]);
                encoder.set_trns(vec![0, 128]);
            }
            if animate {
                encoder.set_animated(1, 0).unwrap();
            }
            let mut writer = encoder.write_header().unwrap();
            writer.write_image_data(data).unwrap();
            writer.finish().unwrap();
        }
        bytes
    }

    #[test]
    fn expands_packed_palette_and_preserves_alpha_and_row_order() {
        let mut indices = [0; 32];
        indices[0] = 0x80;
        indices[31] = 1;
        let bytes = fixture(ColorType::Indexed, BitDepth::One, &indices, 16, false);
        let pixels = decode(&bytes).unwrap();
        assert_eq!(pixels[0], [3, 2, 1, 128]);
        assert_eq!(pixels[1], [9, 8, 7, 0]);
        assert_eq!(pixels[254], [9, 8, 7, 0]);
        assert_eq!(pixels[255], pixels[0]);
    }

    #[test]
    fn normalizes_grayscale_rgb_and_rgba() {
        for (color, depth, sample, expected) in [
            (
                ColorType::Grayscale,
                BitDepth::Sixteen,
                vec![8, 1],
                [8, 8, 8, 255],
            ),
            (
                ColorType::GrayscaleAlpha,
                BitDepth::Eight,
                vec![2, 10],
                [2, 2, 2, 10],
            ),
            (
                ColorType::Rgb,
                BitDepth::Eight,
                vec![1, 2, 3],
                [1, 2, 3, 255],
            ),
            (
                ColorType::Rgba,
                BitDepth::Eight,
                vec![1, 2, 3, 4],
                [1, 2, 3, 4],
            ),
        ] {
            let bytes = fixture(color, depth, &sample.repeat(256), 16, false);
            assert_eq!(decode(&bytes).unwrap(), [expected; 256]);
        }
    }

    #[test]
    fn rejects_invalid_size_animation_and_incomplete_or_appended_data() {
        let gray = |width, animate| {
            fixture(
                ColorType::Grayscale,
                BitDepth::Eight,
                &vec![1; width as usize * 16],
                width,
                animate,
            )
        };
        assert!(decode(&gray(15, false)).is_err());
        assert!(decode(&gray(16, true)).is_err());
        assert!(decode(&vec![0; MAX_BYTES + 1]).is_err());
        let mut bytes = gray(16, false);
        assert!(decode(&bytes[..bytes.len() - 1]).is_err());
        *bytes.last_mut().unwrap() ^= 1;
        assert!(decode(&bytes).is_err());
        let mut appended = gray(16, false);
        appended.push(0);
        assert!(decode(&appended).is_err());
    }
}
