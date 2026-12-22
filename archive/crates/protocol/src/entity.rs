//! Protocol 47 clientbound object presentation. The session owns identity and lifetime.
//! Packet layouts: <https://raw.githubusercontent.com/PrismarineJS/minecraft-data/master/data/pc/1.8/proto.yml>
//! Fixed-point units and optional velocity: <https://protocol.griefergames.dev/version/1.8.X#spawn-object>
use crate::{Error, Result, integer};

// Local admission limits. Match the camera's coordinate envelope in wire units.
const LIMIT: u32 = 32_000_000 * 32;
const MAX_REMOVALS: usize = 4096;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Object {
    pub id: i32,
    /// Raw object type. The renderer must handle unsupported types explicitly.
    pub kind: u8,
    /// Signed 1/32-block coordinates. Keep these exact across relative updates.
    pub position: [i32; 3],
    /// Raw angles, one full turn per 256 units.
    pub yaw: u8,
    pub pitch: u8,
    pub data: i32,
    /// Latest reported velocity, never integrated into local motion.
    pub velocity: Option<[i16; 3]>,
    pub on_ground: Option<bool>,
}

fn take<const N: usize>(bytes: &mut &[u8]) -> Result<[u8; N]> {
    let (head, rest) = bytes.split_first_chunk().ok_or(Error::FrameSize)?;
    *bytes = rest;
    Ok(*head)
}

fn trailing_bool(bytes: &[u8]) -> Result<bool> {
    match bytes {
        [0] => Ok(false),
        [1] => Ok(true),
        [_] => Err(Error::Packet),
        _ => Err(Error::FrameSize),
    }
}

fn checked(xyz: [i32; 3]) -> Result<[i32; 3]> {
    if xyz.iter().any(|v| v.unsigned_abs() > LIMIT) {
        return Err(Error::Packet);
    }
    Ok(xyz)
}

pub(crate) fn position(bytes: &mut &[u8]) -> Result<[i32; 3]> {
    let mut xyz = [0; 3];
    for value in &mut xyz {
        *value = i32::from_be_bytes(take(bytes)?);
    }
    checked(xyz)
}

fn velocity_axes(bytes: &mut &[u8]) -> Result<[i16; 3]> {
    let mut xyz = [0; 3];
    for value in &mut xyz {
        *value = i16::from_be_bytes(take(bytes)?);
    }
    Ok(xyz)
}

/// Spawn Object (0x0e). The angle order is reversed from motion packets.
pub fn spawn(mut payload: &[u8]) -> Result<Object> {
    let id = integer(&mut payload, 5)?;
    let [kind] = take(&mut payload)?;
    let position = position(&mut payload)?;
    let [pitch, yaw] = take(&mut payload)?;
    let data = i32::from_be_bytes(take(&mut payload)?);
    let velocity = if data == 0 {
        None
    } else {
        Some(velocity_axes(&mut payload)?)
    };
    if !payload.is_empty() {
        return Err(Error::FrameSize);
    }
    Ok(Object {
        id,
        kind,
        position,
        yaw,
        pitch,
        data,
        velocity,
        on_ground: None,
    })
}

/// Entity Velocity (0x12). Preserve signed X, Y and Z in wire units.
pub fn velocity(mut payload: &[u8]) -> Result<(i32, [i16; 3])> {
    let id = integer(&mut payload, 5)?;
    let xyz = velocity_axes(&mut payload)?;
    if !payload.is_empty() {
        return Err(Error::FrameSize);
    }
    Ok((id, xyz))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Translation {
    Relative([i8; 3]),
    Absolute([i32; 3]),
    Stationary,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Motion {
    pub id: i32,
    translation: Translation,
    angles: Option<[u8; 2]>,
    on_ground: bool,
}

/// Relative move (0x15), look (0x16), both (0x17) or teleport (0x18).
pub fn motion(packet_id: u8, mut payload: &[u8]) -> Result<Motion> {
    let id = integer(&mut payload, 5)?;
    let translation = match packet_id {
        0x15 | 0x17 => Translation::Relative(take(&mut payload)?.map(|v| v as i8)),
        0x16 => Translation::Stationary,
        0x18 => Translation::Absolute(position(&mut payload)?),
        _ => return Err(Error::Packet),
    };
    let angles = if packet_id == 0x15 {
        None
    } else {
        Some(take(&mut payload)?)
    };
    Ok(Motion {
        id,
        translation,
        angles,
        on_ground: trailing_bool(payload)?,
    })
}

impl Motion {
    /// Validate all axes before changing any state, including the orientation.
    pub fn apply(&self, object: &mut Object) -> Result<()> {
        if self.id != object.id {
            return Err(Error::Packet);
        }
        object.position = match self.translation {
            Translation::Absolute(position) => position,
            Translation::Stationary => object.position,
            Translation::Relative(delta) => {
                let mut target = object.position;
                for (axis, change) in target.iter_mut().zip(delta) {
                    *axis = axis.checked_add(i32::from(change)).ok_or(Error::Packet)?;
                }
                checked(target)?
            }
        };
        if let Some([yaw, pitch]) = self.angles {
            object.yaw = yaw;
            object.pitch = pitch;
        }
        object.on_ground = Some(self.on_ground);
        Ok(())
    }
}

/// Destroy Entities (0x13). Validate the complete list before exposing any IDs.
pub fn remove(mut payload: &[u8]) -> Result<Vec<i32>> {
    let n = usize::try_from(integer(&mut payload, 5)?).map_err(|_| Error::FrameSize)?;
    if n > MAX_REMOVALS || !(n..=5 * n).contains(&payload.len()) {
        return Err(Error::FrameSize);
    }
    let mut ids = Vec::with_capacity(n);
    for _ in 0..n {
        ids.push(integer(&mut payload, 5)?);
    }
    if !payload.is_empty() {
        return Err(Error::FrameSize);
    }
    Ok(ids)
}

/// Attach Entity (0x1b). Returns the entity, optional vehicle or holder, and leash flag.
pub fn attach(mut payload: &[u8]) -> Result<(i32, Option<i32>, bool)> {
    let entity = i32::from_be_bytes(take(&mut payload)?);
    let vehicle = i32::from_be_bytes(take(&mut payload)?);
    Ok((
        entity,
        (vehicle != -1).then_some(vehicle),
        trailing_bool(payload)?,
    ))
}

/// Camera (0x43). The session resolves the target entity in its own epoch.
pub fn camera(mut payload: &[u8]) -> Result<i32> {
    let id = integer(&mut payload, 5)?;
    if !payload.is_empty() {
        return Err(Error::FrameSize);
    }
    Ok(id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn attach_preserves_fixed_width_ids_except_the_detach_sentinel() {
        let mut bytes = [0, 0, 1, 44, 0xff, 0xff, 0xff, 0xfe, 0];
        assert_eq!(attach(&bytes), Ok((300, Some(-2), false)));
        bytes[7] = 0xff;
        assert_eq!(attach(&bytes), Ok((300, None, false)));
        bytes[8] = 1;
        assert_eq!(attach(&bytes), Ok((300, None, true)));
        bytes[0..4].copy_from_slice(&(-1_i32).to_be_bytes());
        bytes[4..8].copy_from_slice(&i32::MIN.to_be_bytes());
        assert_eq!(attach(&bytes), Ok((-1, Some(i32::MIN), true)));
        assert_eq!(attach(&[0; 9]), Ok((0, Some(0), false)));
    }

    #[test]
    fn attach_requires_exact_length_and_a_boolean_leash_flag() {
        let mut bytes = [0; 9];
        for end in 0..bytes.len() {
            assert_eq!(attach(&bytes[..end]), Err(Error::FrameSize));
        }
        assert_eq!(attach(&[0; 10]), Err(Error::FrameSize));
        for flag in 2..=u8::MAX {
            bytes[8] = flag;
            assert_eq!(attach(&bytes), Err(Error::Packet));
        }
    }

    #[test]
    fn camera_requires_exactly_one_signed_entity_id() {
        assert_eq!(camera(&[0]), Ok(0));
        assert_eq!(camera(&[0xac, 0x02]), Ok(300));
        assert_eq!(camera(&[0xff, 0xff, 0xff, 0xff, 7]), Ok(i32::MAX));
        let min = [0x80, 0x80, 0x80, 0x80, 8];
        assert_eq!(camera(&min), Ok(i32::MIN));
        for end in 0..min.len() {
            assert!(camera(&min[..end]).is_err());
        }
        assert_eq!(camera(&[0xac, 0x02, 0]), Err(Error::FrameSize));
        assert_eq!(camera(&[0x80, 0x80, 0x80, 0x80, 0x10]), Err(Error::VarInt));
        assert_eq!(
            camera(&[0x80, 0x80, 0x80, 0x80, 0x80, 0]),
            Err(Error::VarInt)
        );
    }

    #[test]
    fn velocity_preserves_signed_components_and_requires_exact_length() {
        let bytes = [0xac, 0x02, 0x80, 0, 0xff, 0xfe, 0x7f, 0xff];
        assert_eq!(velocity(&bytes).unwrap(), (300, [i16::MIN, -2, i16::MAX]));
        for end in 0..bytes.len() {
            assert!(velocity(&bytes[..end]).is_err());
        }
        let mut trailing = bytes.to_vec();
        trailing.push(0);
        assert!(matches!(velocity(&trailing), Err(Error::FrameSize)));
    }

    #[test]
    fn velocity_accepts_signed_ids_but_rejects_malformed_varints() {
        let mut bytes = [0xff, 0xff, 0xff, 0xff, 0x0f, 0, 0, 0, 0, 0, 0];
        assert_eq!(velocity(&bytes).unwrap(), (-1, [0; 3]));
        for invalid in [0x10, 0x80] {
            bytes[4] = invalid;
            assert!(matches!(velocity(&bytes), Err(Error::VarInt)));
        }
    }
}
