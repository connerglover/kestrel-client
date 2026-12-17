//! A user-selected PNG atlas. Only coverage is retained, so text color stays
//! under the control of the HUD style.
use png::{BitDepth, ColorType};
use std::io::{self, Cursor, ErrorKind};

const MAX_INPUT: usize = 4 * 1024 * 1024;
const GRID: u32 = 16;

pub struct BitmapFont {
    pub(crate) side: u32,
    pub(crate) alpha: Vec<u8>,
    widths: [u8; 128],
}

fn invalid(cause: impl Into<Box<dyn std::error::Error + Send + Sync>>) -> io::Error {
    io::Error::new(ErrorKind::InvalidData, cause)
}

impl BitmapFont {
    /// Decode a static 16 × 16 grid in character-code order.
    pub fn decode(bytes: &[u8]) -> io::Result<Self> {
        if bytes.len() > MAX_INPUT {
            return Err(invalid("Bitmap font exceeds 4 MiB"));
        }
        let limits = png::Limits {
            bytes: 8 * 1024 * 1024,
        };
        let mut decoder = png::Decoder::new_with_limits(Cursor::new(bytes), limits);
        decoder.set_ignore_text_chunk(true);
        decoder.set_ignore_iccp_chunk(true);
        decoder.set_transformations(png::Transformations::normalize_to_color8());
        let header = decoder.read_header_info().map_err(invalid)?;
        let side = header.width;
        if header.height != side || !(128..=1024).contains(&side) || !side.is_multiple_of(GRID) {
            return Err(invalid(
                "Expected a square font atlas of 128–1024 pixels in multiples of 16",
            ));
        }
        let mut reader = decoder.read_info().map_err(invalid)?;
        if reader.info().animation_control.is_some() || reader.info().frame_control.is_some() {
            return Err(invalid("Animated bitmap fonts are unsupported"));
        }
        let channels = match reader.output_color_type() {
            (ColorType::Rgba, BitDepth::Eight) => 4,
            (ColorType::GrayscaleAlpha, BitDepth::Eight) => 2,
            _ => return Err(invalid("Bitmap font needs an alpha mask")),
        };
        // The caller's output allocation is separate from the PNG decoder's limit.
        let size = (side * side) as usize * channels;
        if reader.output_buffer_size() != Some(size) {
            return Err(invalid("Unexpected bitmap font buffer size"));
        }
        let mut pixels = vec![0; size];
        reader.next_frame(&mut pixels).map_err(invalid)?;
        reader.finish().map_err(invalid)?;
        let alpha: Vec<u8> = pixels
            .chunks_exact(channels)
            .map(|p| p[channels - 1])
            .collect();
        if alpha.iter().all(|&a| a == 0) || alpha.iter().all(|&a| a == 255) {
            return Err(invalid("Bitmap font is fully transparent or fully opaque"));
        }

        let mut font = Self {
            side,
            alpha,
            widths: [0; 128],
        };
        let tile = (font.side / GRID) as usize;
        for code in b'!'..=b'~' {
            let row = u32::from(code) / GRID;
            let column = u32::from(code) % GRID;
            let start = (row * font.side + column) as usize * tile;
            font.widths[code as usize] = font.alpha[start..]
                .chunks(font.side as usize)
                .take(tile)
                .filter_map(|line| line[..tile].iter().rposition(|&a| a != 0))
                .max()
                .map_or(0, |x| (x + 1) as u8);
        }
        Ok(font)
    }

    /// Right edge in tile pixels, including any left bearing. Space, controls,
    /// non-ASCII characters and blank tiles have no bitmap glyph.
    pub fn width(&self, ch: char) -> Option<u32> {
        let width = *self.widths.get(ch as usize)?;
        (width != 0).then_some(u32::from(width))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn encode(width: u32, height: u32, color: ColorType, pixels: &[u8], animated: bool) -> Vec<u8> {
        let mut bytes = Vec::new();
        let mut encoder = png::Encoder::new(&mut bytes, width, height);
        encoder.set_color(color);
        if color == ColorType::Indexed {
            encoder.set_palette(vec![255, 255, 255, 0, 0, 0]);
            encoder.set_trns(vec![0, 83]);
        }
        if animated {
            encoder.set_animated(1, 0).unwrap();
        }
        let mut writer = encoder.write_header().unwrap();
        writer.write_image_data(pixels).unwrap();
        writer.finish().unwrap();
        bytes
    }

    #[test]
    fn measures_the_last_covered_column_in_each_ascii_tile() {
        let mut pixels = [30, 140, 234, 0].repeat(128 * 128);
        for (x, y, a) in [
            (8, 32, 255),   // A
            (13, 39, 1),    // faint right edge on its last row
            (23, 34, 128),  // B
            (8, 16, 255),   // !
            (119, 63, 255), // ~
            (0, 16, 255),   // space
            (0, 0, 255),    // NUL
            (127, 63, 255), // DEL
            (8, 96, 255),   // non-ASCII
        ] {
            pixels[(y * 128 + x) * 4 + 3] = a;
        }
        let font = BitmapFont::decode(&encode(128, 128, ColorType::Rgba, &pixels, false)).unwrap();
        assert_eq!(font.side, 128);
        assert_eq!(font.alpha.len(), 128 * 128);
        assert_eq!(font.alpha[34 * 128 + 23], 128);
        assert_eq!(font.width('A'), Some(6));
        assert_eq!(font.width('B'), Some(8));
        assert_eq!(font.width('!'), Some(1));
        assert_eq!(font.width('~'), Some(8));
        for ch in ['C', ' ', '\0', '\x7f', 'Á', 'Ł'] {
            assert_eq!(font.width(ch), None);
        }
    }

    #[test]
    fn expands_palette_transparency() {
        let mut indices = vec![0; 128 * 128];
        indices[32 * 128 + 9] = 1;
        let font =
            BitmapFont::decode(&encode(128, 128, ColorType::Indexed, &indices, false)).unwrap();
        assert_eq!(font.width('A'), Some(2));
        assert_eq!(font.alpha[32 * 128 + 9], 83);
    }

    fn gray_alpha(width: u32, height: u32, animated: bool) -> Vec<u8> {
        let mut pixels = vec![0; (width * height * 2) as usize];
        pixels[1] = 255;
        encode(width, height, ColorType::GrayscaleAlpha, &pixels, animated)
    }

    #[test]
    fn enforces_grid_and_size_limits() {
        for (width, height) in [(112, 112), (129, 129), (128, 144), (1040, 1040)] {
            assert!(BitmapFont::decode(&gray_alpha(width, height, false)).is_err());
        }
        let font = BitmapFont::decode(&gray_alpha(1024, 1024, false)).unwrap();
        assert_eq!(font.alpha.len(), 1024 * 1024);
    }

    #[test]
    fn enforces_compressed_input_limit_before_decoding() {
        // Fill a private ancillary chunk to control the exact size of a valid PNG.
        let base = gray_alpha(128, 128, false).len();
        for size in [MAX_INPUT, MAX_INPUT + 1] {
            let mut bytes = Vec::new();
            let mut encoder = png::Encoder::new(&mut bytes, 128, 128);
            encoder.set_color(ColorType::GrayscaleAlpha);
            let mut writer = encoder.write_header().unwrap();
            writer
                .write_chunk(png::chunk::ChunkType(*b"paDd"), &vec![0; size - base - 12])
                .unwrap();
            let mut pixels = vec![0; 128 * 128 * 2];
            pixels[1] = 255;
            writer.write_image_data(&pixels).unwrap();
            writer.finish().unwrap();
            assert_eq!(bytes.len(), size);
            assert_eq!(BitmapFont::decode(&bytes).is_ok(), size <= MAX_INPUT);
        }
    }

    #[test]
    fn rejects_animation_truncation_and_invalid_png() {
        assert!(BitmapFont::decode(&gray_alpha(128, 128, true)).is_err());
        let valid = gray_alpha(128, 128, false);
        assert!(BitmapFont::decode(&valid[..valid.len() - 12]).is_err());
        assert!(BitmapFont::decode(b"corrupt").is_err());
    }

    #[test]
    fn rejects_missing_empty_and_opaque_masks() {
        for (color, pixel) in [
            (ColorType::Rgb, &[0, 255, 0][..]),
            (ColorType::Rgba, &[0, 0, 0, 0]),
            (ColorType::Rgba, &[0, 0, 0, 255]),
        ] {
            let bytes = encode(128, 128, color, &pixel.repeat(128 * 128), false);
            assert!(BitmapFont::decode(&bytes).is_err());
        }
    }
}
