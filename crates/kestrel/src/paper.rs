//! A picture of chat messages, drawn with the game's own letters on a dark ground.
use image::{Rgba, RgbaImage};

const ACROSS: u32 = 330;
const LINE: u32 = 11;
const LARGER: u32 = 2;

/// Each message has colors and words in turn, with U+001F between them.
// shortcut: only the letters of ascii.png, others become a question mark. Ask the game for the
// rest of its font if someone misses them.
pub fn draw(messages: &[String], letters: &RgbaImage) -> RgbaImage {
    let cell = (letters.width() / 16).max(1);
    let place = |c: char| {
        let at = if c.is_ascii_graphic() { c as u32 } else { '?' as u32 };
        [at % 16 * cell, at / 16 * cell]
    };
    let inked = |[x, y]: [u32; 2]| letters.get_pixel_checked(x, y).is_some_and(|p| p[3] > 25);
    // How far the next letter is, in eighths of a cell.
    let wide = |c: char| {
        if c == ' ' {
            return 4;
        }
        let [x, y] = place(c);
        let last = (0..cell).rev().find(|&i| (0..cell).any(|j| inked([x + i, y + j])));
        last.map_or(4, |l| (l * 8 / cell) + 2)
    };
    let mut rows: Vec<Vec<(u32, [u8; 3], char)>> = Vec::new();
    for message in messages.iter().take(200) {
        let mut row = Vec::new();
        let mut x = 0;
        let parts: Vec<_> = message.split('\u{1f}').collect();
        for part in parts.chunks_exact(2) {
            let color = u32::from_str_radix(part[0], 16).unwrap_or(0xff_ff_ff);
            let [_, r, g, b] = color.to_be_bytes();
            for word in part[1].split_inclusive(' ') {
                let long: u32 = word.trim_end().chars().map(wide).sum();
                if x > 0 && x + long > ACROSS {
                    rows.push(std::mem::take(&mut row));
                    x = 8;
                }
                for c in word.chars() {
                    row.push((x, [r, g, b], c));
                    x += wide(c);
                }
            }
        }
        rows.push(row);
    }
    let size = [ACROSS + 12, rows.len() as u32 * LINE + 11].map(|n| n * LARGER);
    let mut sheet = RgbaImage::from_pixel(size[0], size[1], Rgba([18, 22, 28, 255]));
    for (line, row) in rows.iter().enumerate() {
        for &(x, color, c) in row {
            if c == ' ' {
                continue;
            }
            let [from_x, from_y] = place(c);
            let to = [6 + x, 7 + line as u32 * LINE].map(|n| n * LARGER);
            for (off, color) in [(LARGER, color.map(|n| n / 4)), (0, color)] {
                for (j, i) in (0..8 * LARGER).flat_map(|j| (0..8 * LARGER).map(move |i| (j, i))) {
                    let fine = |n: u32| n * cell / (8 * LARGER);
                    if inked([from_x + fine(i), from_y + fine(j)])
                        && let Some(to) = sheet.get_pixel_mut_checked(to[0] + off + i, to[1] + off + j)
                    {
                        *to = Rgba([color[0], color[1], color[2], 255]);
                    }
                }
            }
        }
    }
    sheet
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn long_messages_go_on_below() {
        let letters = RgbaImage::from_pixel(128, 128, Rgba([255; 4]));
        let long = format!("ff0000\u{1f}{}", "word ".repeat(20));
        let one = draw(&["00ff00\u{1f}hi".into()], &letters);
        let more = draw(&[long, "odd".into(), "x\u{1f}é".into()], &letters);
        assert_eq!(one.height(), (LINE + 11) * LARGER);
        assert!(more.height() > one.height() + 2 * LINE * LARGER);
        assert_eq!(one.get_pixel(12, 14).0, [0, 255, 0, 255]);
    }
}
