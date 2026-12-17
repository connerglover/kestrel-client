//! Protocol 47 block updates after the packet ID and decompression.
//! IDs, field order and position layout: <https://raw.githubusercontent.com/PrismarineJS/minecraft-data/master/data/pc/1.8/proto.yml>
//! Horizontal nibble order only: <https://c4k3.github.io/wiki.vg/Protocol.html#Multi_Block_Change>

use crate::{Error, Result, integer, pose};

// Match the client's admitted columns. Restrict update work per packet to
// one column's cell count even if a sender repeats the same position.
const MAX_COLUMN: u32 = 1_875_000;
const MAX_CHANGES: usize = 16 * 16 * 256;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Change {
    pub position: [i32; 3],
    /// The complete state word, including the four metadata bits.
    pub state: u16,
}

fn check_column(x: i32, z: i32) -> Result<()> {
    if x.unsigned_abs() > MAX_COLUMN || z.unsigned_abs() > MAX_COLUMN {
        return Err(Error::Packet);
    }
    Ok(())
}

fn state(bytes: &mut &[u8]) -> Result<u16> {
    u16::try_from(integer(bytes, 5)?).map_err(|_| Error::Packet)
}

/// Decode a single Block Change (0x23). Spawn Position uses the same wire
/// position, but block updates must also fit the client's column and height.
pub fn single(payload: &[u8]) -> Result<Change> {
    let (packed, mut rest) = payload.split_first_chunk::<8>().ok_or(Error::FrameSize)?;
    let position = pose::spawn(packed)?;
    let [x, y, z] = position;
    check_column(x.div_euclid(16), z.div_euclid(16))?;
    if !(0..=255).contains(&y) {
        return Err(Error::Packet);
    }
    let state = state(&mut rest)?;
    if !rest.is_empty() {
        return Err(Error::FrameSize);
    }
    Ok(Change { position, state })
}

/// Decode Multi Block Change (0x22) in wire order. A malformed record rejects
/// the entire packet before any edits can reach the presentation state.
pub fn multi(payload: &[u8]) -> Result<Vec<Change>> {
    let (x, rest) = payload.split_first_chunk().ok_or(Error::FrameSize)?;
    let (z, mut rest) = rest.split_first_chunk().ok_or(Error::FrameSize)?;
    let (x, z) = (i32::from_be_bytes(*x), i32::from_be_bytes(*z));
    check_column(x, z)?;
    let count = usize::try_from(integer(&mut rest, 5)?).map_err(|_| Error::FrameSize)?;
    // Each record consists of two position bytes and a 1–5 byte VarInt.
    if count > MAX_CHANGES || !(count * 3..=count * 7).contains(&rest.len()) {
        return Err(Error::FrameSize);
    }

    let mut changes = Vec::with_capacity(count);
    for _ in 0..count {
        let (&[xz, y], tail) = rest.split_first_chunk().ok_or(Error::FrameSize)?;
        rest = tail;
        changes.push(Change {
            position: [
                x * 16 + i32::from(xz >> 4),
                i32::from(y),
                z * 16 + i32::from(xz & 15),
            ],
            state: state(&mut rest)?,
        });
    }
    if !rest.is_empty() {
        return Err(Error::FrameSize);
    }
    Ok(changes)
}
