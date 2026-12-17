//! Clientbound play payloads, excluding the packet ID and transport envelope.
//! Field widths and packing follow the protocol 47 schema:
//! <https://raw.githubusercontent.com/PrismarineJS/minecraft-data/master/data/pc/1.8/proto.yml>.
//! Flag semantics only: <https://c4k3.github.io/wiki.vg/Protocol.html#Join_Game>,
//! <https://c4k3.github.io/wiki.vg/Protocol.html#Player_Position_And_Look_.28clientbound.29>.
//! The latter snapshot uses different IDs, a wider Join dimension and a
//! teleport ID that is absent from the 1.8.9 correction.
use crate::{Error, Result, integer};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Join {
    pub entity_id: i32,
    pub dimension: i32,
    pub game_mode: u8,
    pub hardcore: bool,
    pub difficulty: u8,
    pub max_players: u8,
    pub reduced_debug: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    pub feet: [f64; 3],
    /// Degrees, measured from +Z toward -X. Multiple turns are valid.
    pub yaw: f32,
    /// Degrees, positive looking down.
    pub pitch: f32,
}

fn take<const N: usize>(input: &mut &[u8]) -> Result<[u8; N]> {
    let (bytes, rest) = input.split_first_chunk().ok_or(Error::FrameSize)?;
    *input = rest;
    Ok(*bytes)
}

fn world(input: &mut &[u8], dimension: i32, difficulty: u8, mode: u8) -> Result<()> {
    if !(-1..=1).contains(&dimension) || difficulty > 3 || mode > 3 {
        return Err(Error::Packet);
    }

    // The label is descriptive metadata. Never infer terrain or rendering
    // behavior from it. Limit both wire bytes and Java UTF-16 code units.
    let len = usize::try_from(integer(input, 5)?).map_err(|_| Error::StringSize)?;
    if !(1..=64).contains(&len) {
        return Err(Error::StringSize);
    }
    let label = input.split_off(..len).ok_or(Error::FrameSize)?;
    let text = std::str::from_utf8(label).map_err(|_| Error::Packet)?;
    if text.encode_utf16().count() > 16 {
        return Err(Error::StringSize);
    }
    Ok(())
}

/// Join Game (0x01) uses a signed byte for the dimension and a separate
/// hardcore bit within the mode. Decode only after an authenticated login.
pub fn join(mut payload: &[u8]) -> Result<Join> {
    let entity_id = i32::from_be_bytes(take(&mut payload)?);
    let [mode, raw_dimension, difficulty, max_players] = take(&mut payload)?;
    let dimension = i32::from(raw_dimension as i8);
    let game_mode = mode & !0x08;
    world(&mut payload, dimension, difficulty, game_mode)?;
    let reduced_debug = match payload {
        [0] => false,
        [1] => true,
        [_] => return Err(Error::Packet),
        _ => return Err(Error::FrameSize),
    };
    Ok(Join {
        entity_id,
        dimension,
        game_mode,
        hardcore: mode & 0x08 != 0,
        difficulty,
        max_players,
        reduced_debug,
    })
}

/// Respawn (0x07) uses a signed int for the dimension and no hardcore bit.
pub fn respawn(mut payload: &[u8]) -> Result<i32> {
    let dimension = i32::from_be_bytes(take(&mut payload)?);
    let [difficulty, mode] = take(&mut payload)?;
    world(&mut payload, dimension, difficulty, mode)?;
    if !payload.is_empty() {
        return Err(Error::FrameSize);
    }
    Ok(dimension)
}

/// Spawn Position (0x05) identifies a world marker, never the player's pose.
/// The signed fields are X, Y, Z in descending bit order. Terrain consumers
/// must separately check which coordinates their current world can contain.
pub fn spawn(payload: &[u8]) -> Result<[i32; 3]> {
    let word = i64::from_be_bytes(payload.try_into().map_err(|_| Error::FrameSize)?);
    Ok([
        (word >> 38) as i32,
        (word << 26 >> 52) as i32,
        (word << 38 >> 38) as i32,
    ])
}

/// Player Position and Look (0x08). Relative fields require a current pose
/// from the same session and dimension. An absolute update ignores the base.
pub fn correct(mut payload: &[u8], previous: Option<Pose>) -> Result<Pose> {
    if payload.len() != 33 {
        return Err(Error::FrameSize);
    }
    let mut feet = [0.; 3];
    for coordinate in &mut feet {
        *coordinate = f64::from_be_bytes(take(&mut payload)?);
    }
    let mut yaw = f32::from_be_bytes(take(&mut payload)?);
    let mut pitch = f32::from_be_bytes(take(&mut payload)?);
    let [flags] = take(&mut payload)?;
    if flags & !0x1f != 0 {
        return Err(Error::Packet);
    }
    if flags != 0 {
        let base = previous.ok_or(Error::Packet)?;
        for (i, coordinate) in feet.iter_mut().enumerate() {
            if flags & (1 << i) != 0 {
                *coordinate += base.feet[i];
            }
        }
        if flags & 8 != 0 {
            yaw += base.yaw;
        }
        if flags & 16 != 0 {
            pitch += base.pitch;
        }
    }
    // Apply the local presentation bound on all axes after addition, not
    // to a delta. Vertical travel isn't limited to the terrain's height.
    if feet.iter().any(|v| !v.is_finite() || v.abs() > 32_000_000.)
        || !yaw.is_finite()
        || !(-90.0..=90.0).contains(&pitch)
    {
        return Err(Error::Packet);
    }
    Ok(Pose { feet, yaw, pitch })
}
