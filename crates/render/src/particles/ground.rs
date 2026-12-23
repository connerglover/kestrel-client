//! The blocks that particles bounce off.
use super::V;

const EDGE: usize = 16;
pub(crate) struct Ground {
    /// Loaded sections in each direction.
    size: [usize; 3],
    parts: Vec<Option<Box<[u8; 4096]>>>,
    /// Which block numbers fill their whole cell.
    full: [bool; 256],
}

/// How much of its cell a block that isn't whole fills, from below.
fn height(id: u8) -> f32 {
    match id {
        // Lower halves, stairs, beds and cakes.
        44 | 126 | 182 | 53 | 67 | 108 | 109 | 114 | 128 | 134..=136 | 156 | 163 | 164 | 180 => 0.5,
        26 | 92 => 0.5,
        60 => 0.94,
        88 | 54 | 130 | 146 => 0.88,
        78 => 0.125,
        171 => 0.06,
        20 | 95 | 79 | 18 | 161 => 1.,
        _ => 0.,
    }
}

impl Ground {
    pub fn new(world: [u32; 3]) -> Self {
        let size = world.map(|n| n as usize / EDGE);
        Self {
            parts: (0..size.iter().product()).map(|_| None).collect(),
            size,
            full: [false; 256],
        }
    }
    pub fn full(&mut self, full: &[bool]) {
        for (to, from) in self.full.iter_mut().zip(full) {
            *to = *from;
        }
    }
    fn place(&self, [x, y, z]: [usize; 3]) -> Option<usize> {
        let [w, h, d] = self.size;
        (x < w && y < h && z < d).then(|| x + w * (z + d * y))
    }
    /// Blocks in x, z, y order.
    pub fn put(&mut self, corner: [u32; 3], ids: &[u8; 4096]) {
        if let Some(i) = self.place(corner.map(|n| n as usize / EDGE)) {
            let empty = ids.iter().all(|id| *id == 0);
            self.parts[i] = (!empty).then(|| Box::new(*ids));
        }
    }
    pub fn shift(&mut self, by: [i32; 2]) {
        let old = std::mem::take(&mut self.parts);
        self.parts = (0..old.len()).map(|_| None).collect();
        let edge = EDGE as i32;
        if by.iter().any(|n| n % edge != 0) {
            return; // They come again.
        }
        let [w, _, d] = self.size;
        for (i, part) in old.into_iter().enumerate() {
            let (x, z, y) = (i % w, i / w % d, i / w / d);
            let to = [(x, by[0]), (z, by[1])].map(|(n, by)| n as i32 - by / edge);
            if let [Ok(x), Ok(z)] = to.map(usize::try_from)
                && let Some(i) = self.place([x, y, z])
            {
                self.parts[i] = part;
            }
        }
    }
    fn at(&self, p: V) -> u8 {
        if p.iter().any(|n| *n < 0.) {
            return 0;
        }
        let [x, y, z] = p.map(|n| n as usize);
        let place = self.place([x / EDGE, y / EDGE, z / EDGE]);
        let part = place.and_then(|i| self.parts[i].as_ref());
        part.map_or(0, |p| p[x % EDGE + EDGE * (z % EDGE) + 256 * (y % EDGE)])
    }
    pub fn solid(&self, p: V) -> bool {
        let id = self.at(p);
        id != 0 && (self.full[id as usize] || p[1].fract() < height(id))
    }
    pub fn wet(&self, p: V) -> bool {
        // The surface of water is a little below the top of its block.
        matches!(self.at(p), 8 | 9)
            && (p[1].fract() < 0.88 || matches!(self.at([p[0], p[1] + 1., p[2]]), 8 | 9))
    }
}
