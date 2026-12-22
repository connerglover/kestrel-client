//! Protocol 47 clientbound player and mob presentation packets.
//! Layouts: <https://prismarinejs.github.io/minecraft-data/protocol/pc/1.8/>

use crate::entity::{Object, position};
use crate::{Error, Result, integer, metadata, pose};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Spawn {
    pub object: Object,
    pub flags: u8,
    pub head_yaw: u8,
}

fn take<const N: usize>(payload: &mut &[u8]) -> Result<[u8; N]> {
    let (head, tail) = payload.split_first_chunk().ok_or(Error::FrameSize)?;
    *payload = tail;
    Ok(*head)
}

fn id_and_byte(mut payload: &[u8]) -> Result<(i32, u8)> {
    let id = integer(&mut payload, 5)?;
    let [value] = payload else {
        return Err(Error::FrameSize);
    };
    Ok((id, *value))
}

/// Use Bed (0x0a). The position identifies the bed block.
pub fn bed(mut payload: &[u8]) -> Result<(i32, [i32; 3])> {
    let id = integer(&mut payload, 5)?;
    Ok((id, pose::spawn(payload)?))
}

/// Animation (0x0b). Preserve unknown codes for the caller.
pub fn animation(payload: &[u8]) -> Result<(i32, u8)> {
    id_and_byte(payload)
}

/// Spawn Player (0x0c) or Spawn Mob (0x0f).
pub fn spawn(packet_id: u8, mut payload: &[u8]) -> Result<Spawn> {
    let id = integer(&mut payload, 5)?;
    let kind = match packet_id {
        0x0c => {
            let _: [u8; 16] = take(&mut payload)?; // UUID
            0
        }
        0x0f => {
            let [kind] = take(&mut payload)?;
            kind
        }
        _ => return Err(Error::Packet),
    };
    let position = position(&mut payload)?;
    let [yaw, pitch] = take(&mut payload)?;
    let (head_yaw, velocity) = if packet_id == 0x0f {
        let [head_yaw] = take(&mut payload)?;
        let mut xyz = [0; 3];
        for axis in &mut xyz {
            *axis = i16::from_be_bytes(take(&mut payload)?);
        }
        (head_yaw, Some(xyz))
    } else {
        let _: [u8; 2] = take(&mut payload)?; // Current item
        (yaw, None)
    };
    let flags = metadata::flags(payload)?.unwrap_or_default();
    Ok(Spawn {
        object: Object {
            id,
            kind,
            position,
            yaw,
            pitch,
            data: 0,
            velocity,
            on_ground: None,
        },
        flags,
        head_yaw,
    })
}

/// Entity Metadata (0x1c). An absent flags entry leaves existing flags intact.
pub fn update(mut payload: &[u8]) -> Result<(i32, Option<u8>)> {
    let id = integer(&mut payload, 5)?;
    Ok((id, metadata::flags(payload)?))
}

/// Entity Head Look (0x19). The raw angle represents 1/256 of a turn.
pub fn head(payload: &[u8]) -> Result<(i32, u8)> {
    id_and_byte(payload)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bed_requires_one_packed_position_after_the_id() {
        let payload = [0xac, 2, 0xff, 0xff, 0xff, 0xc1, 0x03, 0xff, 0xff, 0xfd, 0];
        for len in 0..10 {
            assert!(bed(&payload[..len]).is_err());
        }
        assert_eq!(bed(&payload[..10]), Ok((300, [-1, 64, -3])));
        assert_eq!(bed(&payload), Err(Error::FrameSize));
    }

    #[test]
    fn animation_requires_one_byte_and_preserves_every_code() {
        for code in 0..=u8::MAX {
            assert_eq!(animation(&[0xac, 2, code]), Ok((300, code)));
        }
        assert!(animation(&[0xac]).is_err());
        assert_eq!(animation(&[0xac, 2]), Err(Error::FrameSize));
        assert_eq!(animation(&[0xac, 2, 2, 0]), Err(Error::FrameSize));
    }
}
