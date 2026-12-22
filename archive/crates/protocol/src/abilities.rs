//! Protocol 47 clientbound Player Abilities (0x39), excluding ID and framing.
//! Wire fields follow the [1.8 schema](https://raw.githubusercontent.com/PrismarineJS/minecraft-data/master/data/pc/1.8/proto.yml).
//! For flag meanings only, see the later [protocol snapshot](https://c4k3.github.io/wiki.vg/Protocol.html#Player_Abilities_.28clientbound.29).

use crate::{Error, Result};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Abilities {
    pub flags: u8,
    pub flying_speed: f32,
    pub walking_speed: f32,
}

impl Abilities {
    /// The server reports active flight separately from permission to fly (0x04).
    pub fn flying(self) -> bool {
        self.flags & 0x02 != 0
    }
}

/// Preserve the server's readings without applying them as movement input.
pub fn decode(payload: &[u8]) -> Result<Abilities> {
    let (&flags, speeds) = payload.split_first().ok_or(Error::FrameSize)?;
    let (first, last) = speeds.split_first_chunk().ok_or(Error::FrameSize)?;
    let flying_speed = f32::from_be_bytes(*first);
    let walking_speed = f32::from_be_bytes(last.try_into().map_err(|_| Error::FrameSize)?);
    if flags & !0x0f != 0 || !flying_speed.is_finite() || !walking_speed.is_finite() {
        return Err(Error::Packet);
    }
    Ok(Abilities {
        flags,
        flying_speed,
        walking_speed,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    // Flight allowed, currently grounded, with speeds 0.05 and 0.1.
    const SAMPLE: [u8; 9] = [4, 0x3d, 0x4c, 0xcc, 0xcd, 0x3d, 0xcc, 0xcc, 0xcd];

    #[test]
    fn checks_every_flag_byte_and_distinguishes_flight_from_permission() {
        let mut payload = SAMPLE;
        for flags in 0..=u8::MAX {
            payload[0] = flags;
            if flags > 15 {
                assert_eq!(decode(&payload), Err(Error::Packet));
                continue;
            }
            let value = decode(&payload).unwrap();
            assert_eq!(value.flags, flags);
            assert_eq!(value.flying_speed, 0.05);
            assert_eq!(value.walking_speed, 0.1);
            assert_eq!(
                value.flying(),
                matches!(flags, 2 | 3 | 6 | 7 | 10 | 11 | 14 | 15)
            );
        }
    }

    #[test]
    fn requires_exactly_one_flag_byte_and_two_floats() {
        for end in 0..SAMPLE.len() {
            assert_eq!(decode(&SAMPLE[..end]), Err(Error::FrameSize));
        }
        let mut extra = SAMPLE.to_vec();
        extra.push(0);
        assert_eq!(decode(&extra), Err(Error::FrameSize));
    }

    #[test]
    fn rejects_nonfinite_values_in_either_field() {
        for start in [1, 5] {
            for bad in [f32::NAN, f32::NEG_INFINITY, f32::INFINITY] {
                let mut payload = SAMPLE;
                payload[start..start + 4].copy_from_slice(&bad.to_be_bytes());
                assert_eq!(decode(&payload), Err(Error::Packet));
            }
        }
    }
}
