//! Borrowed protocol 47 Chunk Data (0x21) and Map Chunk Bulk (0x26),
//! after the ID and decompression.
//! Header and lengths: <https://raw.githubusercontent.com/PrismarineJS/minecraft-data/master/data/pc/1.8/proto.yml>
//! Bulk metadata order and skylight flag: <https://protocol.griefergames.dev/version/1.8.X#map-chunk-bulk>
//! Legacy state words and unload sentinel: <https://mineplugin.org/Protocol#Chunk_Data>
//! Cell order and light nibbles: <https://c4k3.github.io/wiki.vg/Chunk_Format.html>
//! The newer palette encoding in that last reference does not apply to 1.8.
use crate::{Error, Result, integer};
use std::collections::BTreeSet;

const STATES: usize = 4096 * 2;
const LIGHT: usize = 4096 / 2;
const BIOMES: usize = 16 * 16;
const BULK_HEADER: usize = 4 + 4 + 2;
// Local admission limit, independent of the decoded byte budget.
const MAX_BULK_COLUMNS: usize = 256;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Replace all sections. Missing sections are empty.
    Full,
    /// Replace only supplied sections of an existing column.
    Partial,
    /// Remove this column and invalidate adjacent meshes.
    Unload,
}

/// A validated view into one incoming frame. Never retain the transport buffer
/// past dispatch. Copy only sections that the session accepts.
#[derive(Clone, Copy)]
pub struct Column<'a> {
    x: i32,
    z: i32,
    mask: u16,
    kind: Kind,
    states: &'a [u8],
    block: &'a [u8],
    sky: Option<&'a [u8]>,
    biomes: Option<&'a [u8; BIOMES]>,
}

fn coordinates(payload: &[u8]) -> Result<(i32, i32, &[u8])> {
    let (x, rest) = payload.split_first_chunk().ok_or(Error::FrameSize)?;
    let (z, rest) = rest.split_first_chunk().ok_or(Error::FrameSize)?;
    Ok((i32::from_be_bytes(*x), i32::from_be_bytes(*z), rest))
}

/// The session supplies the dimension's skylight flag. No allocation or
/// inference from attacker-controlled lengths. A column has at most 16 sections.
pub fn decode(payload: &[u8], skylight: bool) -> Result<Column<'_>> {
    let (x, z, rest) = coordinates(payload)?;
    let (&full, rest) = rest.split_first().ok_or(Error::FrameSize)?;
    let (mask, mut payload) = rest.split_first_chunk().ok_or(Error::FrameSize)?;
    let mask = u16::from_be_bytes(*mask);
    let kind = match (full, mask) {
        (0, _) => Kind::Partial,
        (1, 0) => Kind::Unload,
        (1, _) => Kind::Full,
        _ => return Err(Error::Packet),
    };
    let declared = usize::try_from(integer(&mut payload, 5)?).map_err(|_| Error::FrameSize)?;
    if payload.len() != declared {
        return Err(Error::FrameSize);
    }
    // A full zero-mask packet unloads even when the sender included the
    // ordinary ground-up biome trailer. Never install biomes on an unload.
    if kind == Kind::Unload && declared == BIOMES {
        payload = &[];
    }
    let column = take_column(&mut payload, x, z, mask, kind, skylight)?;
    if !payload.is_empty() {
        return Err(Error::FrameSize);
    }
    Ok(column)
}

/// Separate the metadata table from the concatenated bodies and walk both in order.
/// Only return the batch once every column and the final boundary are valid.
/// Each entry is a full replacement, even an empty section mask with only biomes.
pub fn decode_bulk(payload: &[u8], skylight: bool) -> Result<Vec<Column<'_>>> {
    // The decoded packet budget includes at least one byte for the ID.
    if payload.len() >= crate::framing::MAX_DECODED {
        return Err(Error::FrameSize);
    }
    let (&sky, mut rest) = payload.split_first().ok_or(Error::FrameSize)?;
    if sky != u8::from(skylight) {
        return Err(Error::Packet);
    }
    let n = usize::try_from(integer(&mut rest, 5)?).map_err(|_| Error::FrameSize)?;
    if !(1..=MAX_BULK_COLUMNS).contains(&n) || rest.len() < n * (BULK_HEADER + BIOMES) {
        return Err(Error::FrameSize);
    }
    let (headers, mut bodies) = rest.split_at(n * BULK_HEADER);
    let mut seen = BTreeSet::new();
    let mut columns = Vec::with_capacity(n);
    for header in headers.as_chunks::<BULK_HEADER>().0 {
        let (x, z, mask) = coordinates(header)?;
        let mask = u16::from_be_bytes(mask.try_into().map_err(|_| Error::FrameSize)?);
        if !seen.insert((x, z)) {
            return Err(Error::Packet);
        }
        columns.push(take_column(&mut bodies, x, z, mask, Kind::Full, skylight)?);
    }
    if !bodies.is_empty() {
        return Err(Error::FrameSize);
    }
    Ok(columns)
}

fn take_column<'a>(
    bodies: &mut &'a [u8],
    x: i32,
    z: i32,
    mask: u16,
    kind: Kind,
    skylight: bool,
) -> Result<Column<'a>> {
    let count = mask.count_ones() as usize;
    let trailer = if kind == Kind::Full { BIOMES } else { 0 };
    let expected = count * (STATES + LIGHT + if skylight { LIGHT } else { 0 }) + trailer;
    let (payload, remaining) = bodies.split_at_checked(expected).ok_or(Error::FrameSize)?;
    *bodies = remaining;
    // All section state arrays precede all block-light arrays and sky arrays.
    let (states, rest) = payload.split_at(count * STATES);
    let (block, rest) = rest.split_at(count * LIGHT);
    let (sky, tail) = rest.split_at(rest.len() - trailer);
    let biomes = if kind == Kind::Full {
        Some(tail.try_into().map_err(|_| Error::FrameSize)?)
    } else {
        None
    };
    Ok(Column {
        x,
        z,
        mask,
        kind,
        states,
        block,
        sky: skylight.then_some(sky),
        biomes,
    })
}

impl<'a> Column<'a> {
    pub fn x(&self) -> i32 {
        self.x
    }
    pub fn z(&self) -> i32 {
        self.z
    }
    pub fn kind(&self) -> Kind {
        self.kind
    }
    pub fn mask(&self) -> u16 {
        self.mask
    }
    /// Row-major, indexed by z * 16 + x.
    pub fn biomes(&self) -> Option<&'a [u8; BIOMES]> {
        self.biomes
    }

    /// Select a section by its vertical section coordinate, not its wire order.
    pub fn section(&self, y: u8) -> Option<Section<'a>> {
        let bit = 1u16.checked_shl(u32::from(y))?;
        if self.mask & bit == 0 {
            return None;
        }
        let rank = (self.mask & (bit - 1)).count_ones() as usize;
        let lights = rank * LIGHT..(rank + 1) * LIGHT;
        Some(Section {
            states: &self.states[rank * STATES..(rank + 1) * STATES],
            block: &self.block[lights.clone()],
            sky: self.sky.map(|s| &s[lights]),
        })
    }
}

#[derive(Clone, Copy)]
pub struct Section<'a> {
    states: &'a [u8],
    block: &'a [u8],
    sky: Option<&'a [u8]>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cell {
    /// Full legacy state word, including the low four data bits.
    pub state: u16,
    pub block_light: u8,
    pub sky_light: Option<u8>,
}

impl Section<'_> {
    /// Expand wire XZY rows into XYZ order for direct scene indexing.
    /// Each output light stores block light low and sky light high, with zero
    /// in the sky nibble when the wire section has no skylight plane.
    pub fn unpack_xyz(&self, states: &mut [u16; 4096], light: &mut [u8; 4096]) {
        let wire_states = self.states.as_chunks::<32>().0;
        let wire_block = self.block.as_chunks::<8>().0;
        let wire_sky = self.sky.unwrap_or(&[0; LIGHT]).as_chunks::<8>().0;
        let states = states.as_chunks_mut::<16>().0;
        let light = light.as_chunks_mut::<16>().0;
        for z in 0..16 {
            for y in 0..16 {
                let src = y * 16 + z;
                let dst = z * 16 + y;
                let state_pairs = wire_states[src].as_chunks::<4>().0;
                let block_row = &wire_block[src];
                let sky_row = &wire_sky[src];
                let states = &mut states[dst];
                let light = &mut light[dst];
                for pair in 0..8 {
                    let x = pair * 2;
                    let [a0, a1, b0, b1] = state_pairs[pair];
                    states[x] = u16::from_le_bytes([a0, a1]);
                    states[x + 1] = u16::from_le_bytes([b0, b1]);
                    let block = block_row[pair];
                    let sky = sky_row[pair];
                    light[x] = (sky << 4) | (block & 15);
                    light[x + 1] = (sky & 0xf0) | (block >> 4);
                }
            }
        }
    }

    /// All coordinates are local to this 16Â³ section.
    pub fn cell(&self, x: u8, y: u8, z: u8) -> Option<Cell> {
        if (x | y | z) >= 16 {
            return None;
        }
        let i = usize::from(x) + 16 * usize::from(z) + 256 * usize::from(y);
        let light = |plane: &[u8]| (plane[i / 2] >> ((i & 1) * 4)) & 15;
        Some(Cell {
            state: u16::from_le_bytes([self.states[2 * i], self.states[2 * i + 1]]),
            block_light: light(self.block),
            sky_light: self.sky.map(light),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unpack_matches_each_cell_with_and_without_sky() {
        let mut wire_states = [0; STATES];
        for (i, word) in wire_states.as_chunks_mut::<2>().0.iter_mut().enumerate() {
            *word = ((i as u16).wrapping_mul(40507) ^ 0xbcde).to_le_bytes();
        }
        let block: [u8; LIGHT] =
            std::array::from_fn(|i| ((i ^ (i >> 8)) as u8).wrapping_mul(91) ^ 0x3b);
        let sky: [u8; LIGHT] =
            std::array::from_fn(|i| ((i ^ (i >> 8)) as u8).rotate_left(3).wrapping_add(0x47));
        for sky in [Some(sky.as_slice()), None] {
            let section = Section {
                states: &wire_states,
                block: &block,
                sky,
            };
            let mut states = [0; 4096];
            let mut light = [0xff; 4096];
            section.unpack_xyz(&mut states, &mut light);
            for z in 0..16 {
                for y in 0..16 {
                    for x in 0..16 {
                        let cell = section.cell(x, y, z).unwrap();
                        let i = usize::from(x) + 16 * usize::from(y) + 256 * usize::from(z);
                        assert_eq!(states[i], cell.state, "state at ({x}, {y}, {z})");
                        assert_eq!(light[i] & 15, cell.block_light, "block at ({x}, {y}, {z})");
                        assert_eq!(
                            light[i] >> 4,
                            cell.sky_light.unwrap_or(0),
                            "sky at ({x}, {y}, {z})"
                        );
                    }
                }
            }
        }
    }
}
