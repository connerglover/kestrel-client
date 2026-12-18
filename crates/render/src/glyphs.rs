// SPDX-License-Identifier: GPL-3.0-only

//! Original bitmap lettering for offscreen diagnostics. Each row uses five
//! bits, leftmost pixel first. No system fonts or external assets are loaded.

use crate::{MAX_QUADS, Quad};

const MAX_LABEL: usize = 64;

fn rows(byte: u8) -> Option<[u8; 7]> {
    Some(match byte {
        b'0' => [
            0b01110, 0b10001, 0b10011, 0b10101, 0b11001, 0b10001, 0b01110,
        ],
        b'1' => [
            0b00100, 0b01100, 0b10100, 0b00100, 0b00100, 0b00100, 0b11111,
        ],
        b'2' => [
            0b01110, 0b10001, 0b00001, 0b00010, 0b00100, 0b01000, 0b11111,
        ],
        b'3' => [
            0b11110, 0b00001, 0b00001, 0b01110, 0b00001, 0b00001, 0b11110,
        ],
        b'4' => [
            0b00010, 0b00110, 0b01010, 0b10010, 0b11111, 0b00010, 0b00010,
        ],
        b'5' => [
            0b11111, 0b10000, 0b10000, 0b11110, 0b00001, 0b00001, 0b11110,
        ],
        b'6' => [
            0b00110, 0b01000, 0b10000, 0b11110, 0b10001, 0b10001, 0b01110,
        ],
        b'7' => [
            0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b01000, 0b01000,
        ],
        b'8' => [
            0b01110, 0b10001, 0b10001, 0b01110, 0b10001, 0b10001, 0b01110,
        ],
        b'9' => [
            0b01110, 0b10001, 0b10001, 0b01111, 0b00001, 0b00010, 0b01100,
        ],
        b'F' => [
            0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b10000,
        ],
        b'P' => [
            0b11110, 0b10001, 0b10001, 0b11110, 0b10000, 0b10000, 0b10000,
        ],
        b'S' => [
            0b01111, 0b10000, 0b10000, 0b01110, 0b00001, 0b00001, 0b11110,
        ],
        b'W' => [
            0b10001, 0b10001, 0b10001, 0b10101, 0b10101, 0b10101, 0b01010,
        ],
        b'A' => [
            0b01110, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001,
        ],
        b'D' => [
            0b11100, 0b10010, 0b10001, 0b10001, 0b10001, 0b10010, 0b11100,
        ],
        b'J' => [
            0b00111, 0b00010, 0b00010, 0b00010, 0b00010, 0b10010, 0b01100,
        ],
        b'L' => [
            0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b11111,
        ],
        b'R' => [
            0b11110, 0b10001, 0b10001, 0b11110, 0b10100, 0b10010, 0b10001,
        ],
        b'-' => [0, 0, 0, 0b11111, 0, 0, 0],
        b' ' => [0; 7],
        _ => return None,
    })
}

/// Append a single diagnostic label at its top left, with a height of `size`
/// physical pixels. Characters advance by 6/7 of that height, including spaces.
/// Accepts up to 64 bytes from `0123456789FPSWADJLR- `. Errors leave the
/// destination unchanged. The caller accounts for combined per-plugin work.
pub fn text(
    quads: &mut Vec<Quad>,
    text: &str,
    x: f32,
    y: f32,
    size: f32,
    color: [u8; 4],
) -> Result<(), &'static str> {
    if text.len() > MAX_LABEL {
        return Err("diagnostic label too long");
    }
    if !x.is_finite() || !y.is_finite() || !(f32::MIN_POSITIVE..=1024.0).contains(&size) {
        return Err("invalid diagnostic glyph placement");
    }
    // Count the first bit of each horizontal run before reserving any space.
    // At most three runs per row gives 64 * 7 * 3 = 1344 quads per call.
    let mut glyphs = [[0; 7]; MAX_LABEL];
    let mut runs = 0;
    for (slot, byte) in glyphs.iter_mut().zip(text.bytes()) {
        *slot = rows(byte).ok_or("unsupported diagnostic glyph")?;
        for &row in slot.iter() {
            runs += (row & !(row >> 1)).count_ones() as usize;
        }
    }
    if quads.len().saturating_add(runs) > MAX_QUADS {
        return Err("diagnostic label exceeds quad limit");
    }
    quads
        .try_reserve(runs)
        .map_err(|_| "diagnostic glyph allocation failed")?;
    let cell = size / 7.0;
    for (index, glyph) in glyphs[..text.len()].iter().enumerate() {
        for (line, &row) in glyph.iter().enumerate() {
            let mut start = None;
            // Column five is the blank inter-character gap and ends any open run.
            for col in 0..=5 {
                if (row << col) & 0b10000 != 0 {
                    start.get_or_insert(col);
                } else if let Some(first) = start.take() {
                    quads.push(Quad {
                        rect: [
                            x + (index * 6 + first) as f32 * cell,
                            y + line as f32 * cell,
                            (col - first) as f32 * cell,
                            cell,
                        ],
                        rgba: color,
                    });
                }
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const INK: [u8; 4] = [23, 41, 52, 128];

    #[test]
    fn space_advances_and_runs_merge_without_altering_color() {
        let mut q = Vec::new();
        text(&mut q, "F -", -1.0, 3.0, 14.0, INK).unwrap();
        assert_eq!(q.len(), 8);
        assert_eq!(q[0].rect, [-1.0, 3.0, 10.0, 2.0]);
        assert_eq!(q[3].rect, [-1.0, 9.0, 8.0, 2.0]);
        assert_eq!(q[6].rect, [-1.0, 15.0, 2.0, 2.0]);
        assert_eq!(q[7].rect, [23.0, 9.0, 10.0, 2.0]);
        assert!(q.iter().all(|quad| quad.rgba == INK));
    }

    #[test]
    fn each_glyph_reconstructs_its_unique_bitmap_without_overdraw() {
        let mut seen = std::collections::HashSet::new();
        for label in "0123456789FPSWADJLR- ".chars() {
            let mut q = Vec::new();
            text(&mut q, &label.to_string(), 0.0, 0.0, 7.0, INK).unwrap();
            let mut pixels = [0u8; 7];
            for quad in q {
                let [x, y, w, h] = quad.rect;
                assert!(w >= 1.0 && x + w <= 5.0 && h == 1.0);
                for col in x as usize..(x + w) as usize {
                    let mask = 0b10000 >> col;
                    assert_eq!(pixels[y as usize] & mask, 0);
                    pixels[y as usize] |= mask;
                }
            }
            assert_eq!(Some(pixels), rows(label as u8));
            assert!(seen.insert(pixels));
        }
    }

    #[test]
    fn rejects_bad_input_without_appending_a_partial_label() {
        let mut q = Vec::new();
        text(&mut q, &"W".repeat(MAX_LABEL), 0.0, 0.0, 1024.0, INK).unwrap();
        let len = q.len();
        for invalid in ["FPS\n", "Fé", "W?", &"1".repeat(MAX_LABEL + 1)] {
            assert!(text(&mut q, invalid, 0.0, 0.0, 14.0, INK).is_err());
        }
        for size in [0.0, -1.0, f32::NAN, f32::INFINITY, 1025.0] {
            assert!(text(&mut q, "A", 0.0, 0.0, size, INK).is_err());
        }
        assert!(text(&mut q, "P", f32::NAN, 0.0, 7.0, INK).is_err());
        assert!(text(&mut q, "S", 0.0, f32::INFINITY, 7.0, INK).is_err());
        assert_eq!(q.len(), len);
    }

    #[test]
    fn charges_actual_geometry_at_the_limit() {
        let mut q = Vec::new();
        q.resize_with(MAX_QUADS - 1, || Quad {
            rect: [1.0; 4],
            rgba: INK,
        });
        assert!(text(&mut q, "--", 0.0, 0.0, 7.0, INK).is_err());
        text(&mut q, " - ", 0.0, 0.0, 7.0, INK).unwrap();
        text(&mut q, " ", 0.0, 0.0, 7.0, INK).unwrap();
        assert!(text(&mut q, "-", 0.0, 0.0, 7.0, INK).is_err());
        assert_eq!(q.len(), MAX_QUADS);
    }
}
