//! The letters that the running game has, as a font for themes. They come from
//! its own pictures, or from those of the resource pack in use, and stay in memory.
use kestrel_interface::theme::Picture;
use std::collections::BTreeMap;

/// What themes call it.
pub const FAMILY: &str = "Minecraft";
/// The letters of the first picture, 16 in each row. \0 has none.
const FIRST: &str = "ÀÁÂÈÊËÍÓÔÕÚßãõğİıŒœŞşŴŵžȇ\0\0\0\0\0\0\0 !\"#$%&'()*+,-./0123456789:;<=>?@ABCDEFGHIJKLMNOPQRSTUVWXYZ[\\]^_`abcdefghijklmnopqrstuvwxyz{|}~\0ÇüéâäàåçêëèïîìÄÅÉæÆôöòûùÿÖÜø£Ø×ƒáíóúñÑªº¿®¬½¼¡«»░▒▓│┤╡╢╖╕╣║╗╝╜╛┐└┴┬├─┼╞╟╚╔╩╦╠═╬╧╨╤╥╙╘╒╓╫╪┘┌█▄▌▐▀αβΓπΣσμτΦΘΩδ∞∅∈∩≡±≥≤⌠⌡÷≈°∙·√ⁿ²■\0";
/// How large the font's grid is. Letters are 8 of the game's pixels high.
const EM: usize = 1024;
const PIXEL: usize = EM / 8;
/// Letters stand on the bottom of the seventh row.
const ABOVE: usize = 7 * PIXEL;

/// Whether a letter needs one of the additional pictures, and which.
pub fn page(letter: char) -> Option<u8> {
    let code = letter as u32;
    (code > 32 && code < 0x10000 && !FIRST.contains(letter)).then_some((code >> 8) as u8)
}

#[derive(Default)]
pub struct Letters {
    pub first: Option<Picture>,
    /// The player wants only the letters in `pages`.
    pub plain: bool,
    /// Where the letters in `pages` start and end, for each of them.
    pub sizes: Vec<u8>,
    pub pages: BTreeMap<u8, Picture>,
}

struct Glyph {
    letter: u32,
    advance: usize,
    /// Left, top, right and bottom from the top left corner.
    parts: Vec<[usize; 4]>,
}

/// The filled parts of a place in a picture, as few rectangles as rows allow.
fn parts(picture: &Picture, at: [usize; 2], size: [usize; 2], unit: usize) -> Vec<[usize; 4]> {
    let mut done = Vec::new();
    let mut open: Vec<[usize; 4]> = Vec::new();
    for y in 0..size[1] {
        let mut row = Vec::new();
        let mut from = None;
        for x in 0..=size[0] {
            let i = ((at[1] + y) * picture.width as usize + at[0] + x) * 4 + 3;
            let filled = x < size[0] && picture.rgba.get(i).is_some_and(|a| *a > 127);
            match (filled, from) {
                (true, None) => from = Some(x),
                (false, Some(start)) => {
                    row.push([start * unit, x * unit]);
                    from = None;
                }
                _ => {}
            }
        }
        let mut next = Vec::new();
        for part in open {
            match row.iter().position(|r| *r == [part[0], part[2]]) {
                Some(i) => {
                    row.remove(i);
                    next.push([part[0], part[1], part[2], (y + 1) * unit]);
                }
                None => done.push(part),
            }
        }
        next.extend(row.iter().map(|r| [r[0], y * unit, r[1], (y + 1) * unit]));
        open = next;
    }
    done.extend(open);
    done
}

impl Letters {
    fn glyphs(&self) -> Vec<Glyph> {
        let mut all = BTreeMap::new();
        if let Some(first) = self.first.as_ref().filter(|_| !self.plain) {
            let cell = (first.width / 16) as usize;
            for (i, letter) in FIRST.chars().enumerate() {
                if letter == '\0' || cell == 0 || !EM.is_multiple_of(cell) {
                    continue;
                }
                let at = [i % 16 * cell, i / 16 * cell];
                let used = |x: &usize| {
                    (0..cell).any(|y| {
                        let i = ((at[1] + y) * first.width as usize + at[0] + x) * 4 + 3;
                        first.rgba.get(i).is_some_and(|a| *a > 0)
                    })
                };
                let wide = (0..cell).rev().find(used).map_or(0, |x| x + 1);
                let wide = (0.5 + wide as f32 * 8. / cell as f32) as usize + 1;
                let glyph = Glyph {
                    letter: letter as u32,
                    advance: if letter == ' ' { 4 } else { wide } * PIXEL,
                    parts: parts(first, at, [cell; 2], EM / cell),
                };
                all.entry(glyph.letter).or_insert(glyph);
            }
        }
        for (page, picture) in &self.pages {
            let cell = (picture.width / 16) as usize;
            if cell < 16 || !EM.is_multiple_of(cell) {
                continue;
            }
            for i in 0..256 {
                let letter = u32::from(*page) << 8 | i as u32;
                let size = self.sizes.get(letter as usize).copied().unwrap_or(0);
                if size == 0 || all.contains_key(&letter) {
                    continue;
                }
                let (from, to) = ((size >> 4) as usize, (size & 15) as usize + 1);
                let wide = to.saturating_sub(from);
                let by = cell / 16;
                let at = [i % 16 * cell + from * by, i / 16 * cell];
                let glyph = Glyph {
                    letter,
                    advance: wide * PIXEL / 2 + PIXEL,
                    parts: parts(picture, at, [wide * by, cell], EM / cell),
                };
                all.insert(letter, glyph);
            }
        }
        all.into_values().collect()
    }

    /// Font files for normal, bold and slanted text, and for both together.
    pub fn fonts(&self) -> Vec<Vec<u8>> {
        let glyphs = self.glyphs();
        if glyphs.is_empty() {
            return Vec::new();
        }
        let looks = [(false, false), (true, false), (false, true), (true, true)];
        looks
            .map(|(bold, slanted)| font(&glyphs, bold, slanted))
            .into()
    }
}

fn put(to: &mut Vec<u8>, all: &[i64]) {
    to.extend(all.iter().flat_map(|n| (*n as u16).to_be_bytes()));
}
fn long(to: &mut Vec<u8>, all: &[u32]) {
    to.extend(all.iter().flat_map(|n| n.to_be_bytes()));
}

/// Write a TrueType file with these letters.
fn font(glyphs: &[Glyph], bold: bool, slanted: bool) -> Vec<u8> {
    let (em, above) = (EM as i64, ABOVE as i64);
    let below = em - above;
    // The game moves the top a pixel to the right and the bottom one to the left.
    let lean = |y: i64| if slanted { y / 4 - PIXEL as i64 } else { 0 };
    let (mut glyf, mut loca) = (Vec::new(), vec![0_u32, 0]);
    let mut hmtx = Vec::new();
    // The first one stands for letters that are missing.
    put(&mut hmtx, &[4 * PIXEL as i64, 0]);
    let mut most = 0;
    for g in glyphs {
        // Bold letters are drawn twice, one pixel apart.
        let copies = if bold { 2 } else { 1 };
        let shifted = |n: usize| {
            let all = g.parts.iter();
            all.map(move |p| [p[0] + n * PIXEL, p[1], p[2] + n * PIXEL, p[3]])
        };
        let all: Vec<_> = (0..copies).flat_map(shifted).collect();
        let left = all.iter().map(|p| p[0]).min().unwrap_or(0) as i64;
        let advance = g.advance + (copies - 1) * PIXEL;
        put(&mut hmtx, &[advance as i64, left]);
        if !all.is_empty() {
            most = most.max(all.len());
            let edge = |i: usize| all.iter().map(move |p| p[i] as i64);
            let right = edge(2).max().unwrap_or(0);
            let (top, bottom) = (edge(1).min().unwrap_or(0), edge(3).max().unwrap_or(0));
            let most = if slanted { PIXEL as i64 } else { 0 };
            put(&mut glyf, &[all.len() as i64, left - most, above - bottom]);
            put(&mut glyf, &[right + most, above - top]);
            let ends: Vec<_> = (1..=all.len() as i64).map(|i| i * 4 - 1).collect();
            put(&mut glyf, &ends);
            put(&mut glyf, &[0]);
            glyf.extend(std::iter::repeat_n(1_u8, all.len() * 4));
            let corners = all.iter().flat_map(|p| {
                let [l, t, r, b] = p.map(|n| n as i64);
                let (low, high) = (lean(em - b), lean(em - t));
                [
                    [l + low, above - b],
                    [l + high, above - t],
                    [r + high, above - t],
                    [r + low, above - b],
                ]
            });
            let corners: Vec<_> = corners.collect();
            for axis in 0..2 {
                let mut last = 0;
                for corner in &corners {
                    put(&mut glyf, &[corner[axis] - last]);
                    last = corner[axis];
                }
            }
            while !glyf.len().is_multiple_of(4) {
                glyf.push(0);
            }
        }
        loca.push(glyf.len() as u32);
    }
    let count = glyphs.len() as i64 + 1;

    let look = i64::from(bold) + 2 * i64::from(slanted);
    let mut head = Vec::new();
    long(&mut head, &[0x10000, 0x10000, 0, 0x5F0F_3CF5]);
    put(&mut head, &[0, em]);
    long(&mut head, &[0; 4]);
    put(&mut head, &[0, -below, 2 * em, above, look, 8]);
    put(&mut head, &[2, 1, 0]);

    let mut hhea = Vec::new();
    long(&mut hhea, &[0x10000]);
    put(&mut hhea, &[above, -below, 0, 2 * em, 0, 0, 2 * em, 1]);
    put(&mut hhea, &[0, 0, 0, 0, 0, 0, 0, count]);

    let mut maxp = Vec::new();
    long(&mut maxp, &[0x10000]);
    put(&mut maxp, &[count, most as i64 * 4, most as i64]);
    put(&mut maxp, &[0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0]);

    let mut os2 = Vec::new();
    let weight = if bold { 700 } else { 400 };
    put(&mut os2, &[4, em / 2, weight, 5, 0]);
    put(&mut os2, &[em / 2, em / 2, 0, 0, em / 2, em / 2, 0, em / 2]);
    put(&mut os2, &[PIXEL as i64, 3 * PIXEL as i64, 0]);
    os2.extend([0; 10 + 16 + 4]);
    put(
        &mut os2,
        &[[0x40, 0x20, 1, 0x21][look as usize], 0x20, 0xFFFF],
    );
    put(&mut os2, &[above, -below, 0, above, below]);
    long(&mut os2, &[1, 0]);
    put(&mut os2, &[5 * PIXEL as i64, 7 * PIXEL as i64, 0, 32, 1]);

    let mut cmap = Vec::new();
    put(&mut cmap, &[0, 1, 3, 10]);
    long(&mut cmap, &[12]);
    put(&mut cmap, &[12, 0]);
    let groups = glyphs.len() as u32;
    long(&mut cmap, &[16 + 12 * groups, 0, groups]);
    for (i, g) in glyphs.iter().enumerate() {
        long(&mut cmap, &[g.letter, g.letter, i as u32 + 1]);
    }

    let style = ["Regular", "Bold", "Italic", "Bold Italic"][look as usize];
    let names = [(1, FAMILY), (2, style), (4, FAMILY), (6, FAMILY)];
    let (mut name, mut text) = (Vec::new(), Vec::new());
    put(
        &mut name,
        &[0, names.len() as i64, 6 + 12 * names.len() as i64],
    );
    for (id, words) in names {
        let words: Vec<i64> = words.encode_utf16().map(i64::from).collect();
        let at = text.len() as i64;
        put(&mut name, &[3, 1, 0x409, id, 2 * words.len() as i64, at]);
        put(&mut text, &words);
    }
    name.extend(text);

    let mut post = Vec::new();
    long(&mut post, &[0x30000, 0]);
    put(&mut post, &[-(PIXEL as i64), PIXEL as i64]);
    long(&mut post, &[0; 5]);
    let mut places = Vec::new();
    long(&mut places, &loca);

    let tables: [(&[u8; 4], Vec<u8>); 10] = [
        (b"OS/2", os2),
        (b"cmap", cmap),
        (b"glyf", glyf),
        (b"head", head),
        (b"hhea", hhea),
        (b"hmtx", hmtx),
        (b"loca", places),
        (b"maxp", maxp),
        (b"name", name),
        (b"post", post),
    ];
    let mut file = Vec::new();
    long(&mut file, &[0x10000]);
    put(&mut file, &[10, 128, 3, 32]);
    let mut at = 12 + 16 * tables.len();
    for (tag, bytes) in &tables {
        file.extend_from_slice(*tag);
        long(&mut file, &[0, at as u32, bytes.len() as u32]);
        at += bytes.len().next_multiple_of(4);
    }
    for (_, bytes) in tables {
        file.extend(&bytes);
        file.resize(file.len().next_multiple_of(4), 0);
    }
    file
}

#[cfg(test)]
mod tests {
    use super::*;
    use kestrel_interface::{Contract, Theme, Ui};
    use std::rc::Rc;

    fn sheet(side: u32, filled: &[[u32; 2]]) -> Picture {
        let mut rgba = vec![0; (side * side * 4) as usize];
        for [x, y] in filled {
            rgba[((y * side + x) * 4 + 3) as usize] = 255;
        }
        Picture {
            width: side,
            height: side,
            rgba,
        }
    }

    #[test]
    fn letters_are_as_wide_as_in_the_game() {
        // An A of three columns, and a heart in the picture for U+27xx.
        let a = [8, 4 * 8];
        let mut sizes = vec![0; 0x10000];
        sizes[0x2764] = 0x0E;
        let heart = [4 * 16, 6 * 16];
        let letters = Letters {
            first: Some(sheet(128, &[a, [a[0] + 2, a[1] + 6]])),
            plain: false,
            sizes,
            pages: [(0x27, sheet(256, &[heart, [heart[0] + 14, heart[1]]]))].into(),
        };
        assert_eq!(page('A'), None);
        assert_eq!(page('\u{2764}'), Some(0x27));
        let source = r#"theme { api: 1  name: "T"  author: "T" }
screen s { row { each t in ["A", "AA", " ", "\u2764"] { text { piece: "line " + t  text: t  font: "Minecraft"  size: 16  line: 1 } }
  text { piece: "bold"  text: "A"  font: "Minecraft"  size: 16  line: 1  weight: 700 } } }"#;
        let source = source.replace("\\u2764", "\u{2764}");
        let contract = Contract {
            data: &[],
            actions: &[],
        };
        let none = |_: &str| Err(std::io::ErrorKind::NotFound.into());
        let theme = Theme::from_source(&source, none, contract, None).unwrap();
        let mut ui = Ui::new(Rc::new(theme), "s", Default::default(), &Default::default());
        let fonts = letters.fonts();
        assert_eq!(fonts.len(), 4);
        ui.set_font(FAMILY, fonts);
        ui.update(0., [400., 300.]);
        let wide: Vec<_> = ui.pieces().iter().map(|p| p.1.w).collect();
        assert_eq!(FIRST.chars().count(), 256);
        // Pixels of 2: three columns and a gap, twice that, 4 for a space.
        assert_eq!(wide, [8., 16., 8., 17., 10.]);
    }
}
