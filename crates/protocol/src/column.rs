//! Borrowed protocol 47 Chunk Data (0x21), after the ID and decompression.
//! Header and lengths: <https://raw.githubusercontent.com/PrismarineJS/minecraft-data/master/data/pc/1.8/proto.yml>
//! Legacy state words and unload sentinel: <https://mineplugin.org/Protocol#Chunk_Data>
//! Cell order and light nibbles: <https://c4k3.github.io/wiki.vg/Chunk_Format.html>
//! The newer palette encoding in that last reference does not apply to 1.8.
use crate::{Error, Result, integer};

const STATES: usize = 4096 * 2;
const LIGHT: usize = 4096 / 2;
const BIOMES: usize = 16 * 16;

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

/// The session supplies the dimension's skylight flag. No allocation or
/// inference from attacker-controlled lengths. A column has at most 16 sections.
pub fn decode(payload: &[u8], skylight: bool) -> Result<Column<'_>> {
    let (x, rest) = payload.split_first_chunk().ok_or(Error::FrameSize)?;
    let (z, rest) = rest.split_first_chunk().ok_or(Error::FrameSize)?;
    let (&full, rest) = rest.split_first().ok_or(Error::FrameSize)?;
    let (mask, mut payload) = rest.split_first_chunk().ok_or(Error::FrameSize)?;
    let x = i32::from_be_bytes(*x);
    let z = i32::from_be_bytes(*z);
    let mask = u16::from_be_bytes(*mask);
    let kind = match (full, mask) {
        (0, _) => Kind::Partial,
        (1, 0) => Kind::Unload,
        (1, _) => Kind::Full,
        _ => return Err(Error::Packet),
    };
    let declared = usize::try_from(integer(&mut payload, 5)?).map_err(|_| Error::FrameSize)?;
    let count = mask.count_ones() as usize;
    // A full zero-mask packet unloads even when the sender included the
    // ordinary ground-up biome trailer. Never install biomes on an unload.
    let trailer = match kind {
        Kind::Full => BIOMES,
        Kind::Unload if declared == BIOMES => BIOMES,
        _ => 0,
    };
    let expected = count * (STATES + LIGHT + if skylight { LIGHT } else { 0 }) + trailer;
    if declared != expected || payload.len() != expected {
        return Err(Error::FrameSize);
    }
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
    /// All coordinates are local to this 16³ section.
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
