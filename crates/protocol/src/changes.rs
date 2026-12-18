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

#[derive(Debug, PartialEq)]
pub struct Explosion {
    /// Air edits in wire order. Only apply these to known terrain.
    pub changes: Vec<Change>,
    /// Server-supplied impulse, not a position or a client movement request.
    pub motion: [f32; 3],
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

/// Explosion (0x27). The 1.8 schema above defines the wire format. For air
/// edits and integer-relative offsets only, see
/// <https://c4k3.github.io/wiki.vg/Protocol.html#Explosion>.
pub fn explosion(mut payload: &[u8]) -> Result<Explosion> {
    fn number(input: &mut &[u8]) -> Result<f32> {
        let (word, rest) = input.split_first_chunk().ok_or(Error::FrameSize)?;
        *input = rest;
        let value = f32::from_be_bytes(*word);
        // Local numeric guard, matching the pose envelope. Reject infinities
        // and NaNs before conversion, including in the unused radius.
        if !(-32_000_000.0..=32_000_000.0).contains(&value) {
            return Err(Error::Packet);
        }
        Ok(value)
    }

    // int(center) truncates toward zero, also for negative fractions.
    // <https://docs.oracle.com/javase/specs/jls/se8/html/jls-5.html#jls-5.1.3>
    let x = number(&mut payload)? as i32;
    let y = number(&mut payload)? as i32;
    let z = number(&mut payload)? as i32;
    check_column(x.div_euclid(16), z.div_euclid(16))?;
    if number(&mut payload)? < 0.0 {
        return Err(Error::Packet);
    }

    let (count, rest) = payload.split_first_chunk().ok_or(Error::FrameSize)?;
    let count = usize::try_from(i32::from_be_bytes(*count)).map_err(|_| Error::FrameSize)?;
    if count > MAX_CHANGES || rest.len() != 3 * count + 12 {
        return Err(Error::FrameSize);
    }
    let (records, mut tail) = rest.split_at(3 * count);
    let motion = [number(&mut tail)?, number(&mut tail)?, number(&mut tail)?];
    let mut changes = Vec::with_capacity(count);
    for record in records.as_chunks::<3>().0 {
        let [dx, dy, dz] = record.map(|v| i32::from(v as i8));
        let position = [x + dx, y + dy, z + dz];
        check_column(position[0].div_euclid(16), position[2].div_euclid(16))?;
        // The effect can straddle the build limits. Never wrap or clamp
        // offsets onto real blocks at the floor or ceiling.
        if (0..=255).contains(&position[1]) {
            changes.push(Change { position, state: 0 });
        }
    }
    Ok(Explosion { changes, motion })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn body(center: [f32; 3], offsets: &[[u8; 3]]) -> Vec<u8> {
        let mut data = Vec::new();
        for value in center.into_iter().chain([4.0]) {
            data.extend(value.to_be_bytes());
        }
        data.extend((offsets.len() as i32).to_be_bytes());
        data.extend(offsets.as_flattened());
        for value in [0.25_f32, 0., -0.5] {
            data.extend(value.to_be_bytes());
        }
        data
    }

    #[test]
    fn explosion_offsets_use_signed_bytes_and_truncated_center() {
        let data = body([-2.75, 128.5, -0.75], &[[0xff, 128, 127], [1, 127, 128]]);
        let hit = explosion(&data).unwrap();
        let air = |position| Change { position, state: 0 };
        assert_eq!(hit.changes, [air([-3, 0, 127]), air([-1, 255, -128])]);
        assert_eq!(hit.motion, [0.25, 0., -0.5]);
        for (height, offset) in [(0., 255), (255., 1)] {
            let data = body([0., height, 0.], &[[0, offset, 0]]);
            assert!(explosion(&data).unwrap().changes.is_empty());
        }
        assert_eq!(explosion(&body([0.; 3], &[])).unwrap().motion, hit.motion);
    }

    #[test]
    fn explosion_requires_exact_bounded_record_count_and_motion() {
        let mut data = body([0.; 3], &[[0; 3]]);
        for end in 0..data.len() {
            assert!(explosion(&data[..end]).is_err());
        }
        data.push(0);
        assert!(explosion(&data).is_err());
        data.pop();
        for count in [-1_i32, 0, 2, i32::MAX] {
            data[16..20].copy_from_slice(&count.to_be_bytes());
            assert_eq!(explosion(&data), Err(Error::FrameSize));
        }
        let oversized = body([0.; 3], &vec![[0; 3]; MAX_CHANGES + 1]);
        assert_eq!(explosion(&oversized), Err(Error::FrameSize));
    }

    #[test]
    fn explosion_rejects_bad_floats_and_offsets_outside_admitted_columns() {
        for index in [0, 4, 8, 12, 20, 24, 28] {
            for value in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, f32::MAX] {
                let mut data = body([0.; 3], &[]);
                data[index..index + 4].copy_from_slice(&value.to_be_bytes());
                assert_eq!(explosion(&data), Err(Error::Packet));
            }
        }
        let mut data = body([0.; 3], &[]);
        data[12..16].copy_from_slice(&(-1_f32).to_be_bytes());
        assert_eq!(explosion(&data), Err(Error::Packet));
        let edge = body([-30_000_000., 5., 0.], &[[0; 3], [255, 0, 0]]);
        assert_eq!(explosion(&edge), Err(Error::Packet));
    }
}
