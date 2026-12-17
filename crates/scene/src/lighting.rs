//! Bounded light transport for host-supplied volumes. Cells outside the volume
//! supply no light except for open sky directly above the upper Y boundary.
//! Include a halo when shading subregions. Solve off the rendering thread.

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct Light {
    pub sky: u8,
    pub block: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Optics {
    opacity: u8,
    emission: u8,
}

impl Optics {
    pub const AIR: Self = Self {
        opacity: 0,
        emission: 0,
    };
    pub const SOLID: Self = Self {
        opacity: 15,
        emission: 0,
    };

    pub const fn new(opacity: u8, emission: u8) -> Option<Self> {
        if opacity <= 15 && emission <= 15 {
            Some(Self { opacity, emission })
        } else {
            None
        }
    }
}

const PAD: usize = crate::EDGE + 2;

/// One byte per cell, including a one-cell halo so border faces sample
/// exactly the same light as internal faces. Independent of the solved volume.
#[derive(PartialEq, Eq)]
pub struct Section([u8; PAD * PAD * PAD]);

impl Section {
    /// Import light supplied by an external world without simulating it again.
    /// Local coordinates include the one-cell border (-1 through 16).
    pub fn from_samples(mut sample: impl FnMut([i32; 3]) -> Light) -> Option<Self> {
        let mut result = Section([0; PAD * PAD * PAD]);
        for (i, dst) in result.0.iter_mut().enumerate() {
            let xyz = [i % PAD, i / PAD % PAD, i / (PAD * PAD)].map(|c| c as i32 - 1);
            let light = sample(xyz);
            if light.sky > 15 || light.block > 15 {
                return None;
            }
            *dst = light.sky << 4 | light.block;
        }
        Some(result)
    }

    /// Import X-fastest packed light (sky high, block low). Neighbor order is
    /// -X, +X, -Y, +Y, -Z, +Z. Only face samples are used, so missing
    /// neighbors and all diagonal halo cells remain dark.
    pub fn from_packed(center: &crate::Cells, neighbors: [Option<&crate::Cells>; 6]) -> Self {
        use crate::EDGE;
        let mut result = Section([0; PAD * PAD * PAD]);
        let rows = result.0.as_chunks_mut::<PAD>().0;
        let [left, right, below, above, back, front] = neighbors;
        for z in 0..EDGE {
            let plane = (z + 1) * PAD;
            for y in 0..EDGE {
                let start = (z * EDGE + y) * EDGE;
                let row = &mut rows[plane + y + 1];
                row[1..=EDGE].copy_from_slice(&center[start..start + EDGE]);
                if let Some(src) = left {
                    row[0] = src[start + EDGE - 1];
                }
                if let Some(src) = right {
                    row[PAD - 1] = src[start];
                }
            }
            if let Some(src) = below {
                let end = (z + 1) * EDGE * EDGE;
                rows[plane][1..=EDGE].copy_from_slice(&src[end - EDGE..end]);
            }
            if let Some(src) = above {
                let start = z * EDGE * EDGE;
                rows[plane + PAD - 1][1..=EDGE].copy_from_slice(&src[start..start + EDGE]);
            }
        }
        for y in 0..EDGE {
            if let Some(src) = back {
                let start = ((EDGE - 1) * EDGE + y) * EDGE;
                rows[y + 1][1..=EDGE].copy_from_slice(&src[start..start + EDGE]);
            }
            if let Some(src) = front {
                let start = y * EDGE;
                rows[(PAD - 1) * PAD + y + 1][1..=EDGE].copy_from_slice(&src[start..start + EDGE]);
            }
        }
        result
    }

    pub(crate) fn face(&self, index: usize, side: usize) -> u8 {
        let x = index % crate::EDGE;
        let y = index / crate::EDGE % crate::EDGE;
        let z = index / crate::EDGE.pow(2);
        let i = x + 1 + PAD * (y + 1 + PAD * (z + 1));
        let stride = [1, PAD, PAD * PAD][side / 2];
        let outside = self.0[if side.is_multiple_of(2) {
            i - stride
        } else {
            i + stride
        }];
        // A light source illuminates its own surface even inside solid geometry.
        (outside & 0xf0) | (outside & 15).max(self.0[i] & 15)
    }
}

pub struct Volume {
    size: [usize; 3],
    cells: Vec<Optics>,
    samples: Vec<Light>,
    valid: bool,
}

impl Volume {
    pub const MAX_CELLS: usize = 1 << 22;

    pub fn new(size: [usize; 3]) -> Option<Self> {
        let count = size.into_iter().try_fold(1usize, usize::checked_mul)?;
        if !(1..=Self::MAX_CELLS).contains(&count) {
            return None;
        }
        Some(Self {
            size,
            cells: vec![Optics::AIR; count],
            samples: vec![Light::default(); count],
            valid: false,
        })
    }

    fn index(&self, [x, y, z]: [usize; 3]) -> Option<usize> {
        let [w, h, d] = self.size;
        (x < w && y < h && z < d).then(|| x + w * (y + h * z))
    }

    /// Returns false for an out-of-bounds edit. Repeating an edit is a no-op.
    pub fn set(&mut self, position: [usize; 3], cell: Optics) -> bool {
        let Some(i) = self.index(position) else {
            return false;
        };
        self.valid &= self.cells[i] == cell;
        self.cells[i] = cell;
        true
    }

    /// Never return a stale result after edits.
    pub fn light(&self, position: [usize; 3]) -> Option<Light> {
        self.valid.then_some(())?;
        Some(self.samples[self.index(position)?])
    }

    /// The origin is the first interior cell. Refuse incomplete halos.
    pub fn section(&self, origin: [usize; 3]) -> Option<Section> {
        if !self.valid
            || origin
                .iter()
                .zip(self.size)
                .any(|(&a, n)| a == 0 || a >= n.saturating_sub(crate::EDGE))
        {
            return None;
        }
        let [x, y, z] = origin.map(|n| n - 1);
        let mut result = Section([0; PAD * PAD * PAD]);
        for (row, out) in result.0.as_chunks_mut::<PAD>().0.iter_mut().enumerate() {
            let start = self.index([x, y + row % PAD, z + row / PAD])?;
            for (dst, sample) in out.iter_mut().zip(&self.samples[start..start + PAD]) {
                *dst = sample.sky << 4 | sample.block;
            }
        }
        Some(result)
    }

    /// Recompute after a batch of edits. Light removal starts from zero so
    /// old paths cannot survive if a source disappears or a roof is replaced.
    pub fn solve(&mut self) {
        if self.valid {
            return;
        }
        let [w, h, d] = self.size;
        let mut levels: [Vec<u32>; 16] = std::array::from_fn(|_| Vec::new());
        for (i, (sample, cell)) in self.samples.iter_mut().zip(&self.cells).enumerate() {
            *sample = Light {
                sky: 0,
                block: cell.emission,
            };
            if cell.emission > 1 {
                levels[cell.emission as usize].push(i as u32);
            }
        }
        self.flood::<false>(&mut levels);
        for z in 0..d {
            for x in 0..w {
                // Only direct, unattenuated daylight travels arbitrarily far.
                for y in (0..h).rev() {
                    let i = x + w * (y + h * z);
                    let sky = 15 - self.cells[i].opacity;
                    self.samples[i].sky = sky;
                    if sky > 1 {
                        levels[sky as usize].push(i as u32);
                    }
                    if sky < 15 {
                        break;
                    }
                }
            }
        }
        self.flood::<true>(&mut levels);
        self.valid = true;
    }

    // Process the strongest sources first. Once a cell is reached, any
    // later path pays the same destination cost from an equal or weaker source.
    fn flood<const SKY: bool>(&mut self, levels: &mut [Vec<u32>; 16]) {
        let [w, h, _] = self.size;
        let plane = w * h;
        for level in (2..=15u8).rev() {
            while let Some(i) = levels[level as usize].pop() {
                let i = i as usize;
                let current = self.samples[i];
                if (if SKY { current.sky } else { current.block }) != level {
                    continue;
                }
                let mut visit = |to: usize| {
                    let next = level.saturating_sub(self.cells[to].opacity.max(1));
                    let dst = &mut self.samples[to];
                    let slot = if SKY { &mut dst.sky } else { &mut dst.block };
                    if next > *slot {
                        *slot = next;
                        if next > 1 {
                            levels[next as usize].push(to as u32);
                        }
                    }
                };
                let x = i % w;
                let y = i % plane / w;
                if x > 0 {
                    visit(i - 1)
                }
                if x + 1 < w {
                    visit(i + 1)
                }
                if y > 0 {
                    visit(i - w)
                }
                if y + 1 < h {
                    visit(i + w)
                }
                if i >= plane {
                    visit(i - plane)
                }
                if i + plane < self.cells.len() {
                    visit(i + plane)
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packed_faces_match_coordinate_samples_with_missing_neighbors() {
        use crate::{Cells, EDGE};
        let cells: [Cells; 7] = std::array::from_fn(|n| {
            std::array::from_fn(|i| {
                (n * 53 + i * 17 + (i / EDGE) * 7 + (i / EDGE.pow(2)) * 29) as u8
            })
        });
        for mask in [0, 0b111111, 0b101010, 0b010101] {
            let neighbors =
                std::array::from_fn(|side| (mask & (1 << side) != 0).then_some(&cells[side + 1]));
            let packed = Section::from_packed(&cells[0], neighbors);
            let sampled = Section::from_samples(|xyz| {
                let width = EDGE as i32;
                let src = match xyz.map(|v| v.div_euclid(width)) {
                    [0, 0, 0] => Some(&cells[0]),
                    [-1, 0, 0] => neighbors[0],
                    [1, 0, 0] => neighbors[1],
                    [0, -1, 0] => neighbors[2],
                    [0, 1, 0] => neighbors[3],
                    [0, 0, -1] => neighbors[4],
                    [0, 0, 1] => neighbors[5],
                    _ => None,
                };
                let [x, y, z] = xyz.map(|v| v.rem_euclid(width) as usize);
                let byte = src.map_or(0, |s| s[x + EDGE * (y + EDGE * z)]);
                Light {
                    sky: byte >> 4,
                    block: byte & 15,
                }
            })
            .unwrap();
            for i in 0..cells[0].len() {
                for side in 0..6 {
                    assert_eq!(
                        packed.face(i, side),
                        sampled.face(i, side),
                        "{mask:b} cell {i} side {side}"
                    );
                }
            }
            assert!(packed == sampled);
        }
    }

    #[test]
    fn bounds_and_dirty_reads() {
        assert!(Volume::new([0, 1, 1]).is_none());
        assert!(Volume::new([usize::MAX, 2, 1]).is_none());
        assert!(Volume::new([Volume::MAX_CELLS + 1, 1, 1]).is_none());
        assert!(Optics::new(16, 0).is_none());
        assert!(Optics::new(0, 16).is_none());
        let mut volume = Volume::new([1, 1, 1]).unwrap();
        assert_eq!(volume.light([0; 3]), None);
        volume.solve();
        assert!(!volume.set([0, 0, usize::MAX], Optics::SOLID));
        assert!(volume.set([0; 3], Optics::AIR));
        assert_eq!(volume.light([0; 3]).unwrap().sky, 15);
        assert!(volume.set([0; 3], Optics::SOLID));
        assert_eq!(volume.light([0; 3]), None);
        volume.solve();
        assert_eq!(volume.light([0; 3]), Some(Light::default()));
    }

    #[test]
    fn graded_glass_sky_and_independent_light_removal() {
        let mut volume = Volume::new([1, 32, 1]).unwrap();
        volume.set([0, 17, 0], Optics::new(3, 0).unwrap());
        volume.set([0, 0, 0], Optics::new(15, 15).unwrap());
        volume.solve();
        for (y, sky, block) in [
            (30, 15, 0),
            (17, 12, 0),
            (16, 11, 0),
            (10, 5, 5),
            (1, 0, 14),
            (0, 0, 15),
        ] {
            assert_eq!(volume.light([0, y, 0]), Some(Light { sky, block }));
        }
        volume.set([0, 17, 0], Optics::AIR);
        volume.set([0, 0, 0], Optics::AIR);
        volume.solve();
        assert_eq!(volume.light([0, 0, 0]), Some(Light { sky: 15, block: 0 }));
    }
}
