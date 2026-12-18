//! Protocol 47 clientbound Update Health (0x06), without the ID or framing.
//! Packet ID, field order and types come from the 1.8 schema at
//! <https://raw.githubusercontent.com/PrismarineJS/minecraft-data/master/data/pc/1.8/proto.yml>.
//! For food range and death semantics only, see the later protocol snapshot
//! <https://c4k3.github.io/wiki.vg/Protocol.html#Update_Health>.

use crate::{Error, Result, integer};

#[derive(Debug, Copy, Clone, PartialEq)]
pub struct Vitals {
    /// A server may signal death with zero or a negative value.
    pub health: f32,
    pub food: i32,
    pub saturation: f32,
}

/// Decode one local player's readings. Preserve fractional and boosted health.
pub fn decode(payload: &[u8]) -> Result<Vitals> {
    let (first, rest) = payload.split_first_chunk().ok_or(Error::FrameSize)?;
    let (mut middle, last) = rest.split_last_chunk().ok_or(Error::FrameSize)?;
    if !(1..=5).contains(&middle.len()) {
        return Err(Error::FrameSize);
    }
    let health = f32::from_be_bytes(*first);
    let food = integer(&mut middle, 5)?;
    let saturation = f32::from_be_bytes(*last);
    if !middle.is_empty() {
        return Err(Error::FrameSize);
    }
    if !health.is_finite()
        || !(0..=20).contains(&food)
        || !saturation.is_finite()
        || saturation < 0.
    {
        return Err(Error::Packet);
    }
    Ok(Vitals {
        health,
        food,
        saturation,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    // 18.5 health, full food, 3.25 saturation.
    const SAMPLE: [u8; 9] = [0x41, 0x94, 0, 0, 20, 0x40, 0x50, 0, 0];

    #[test]
    fn decodes_exact_fields_and_preserves_health_beyond_normal_range() {
        assert_eq!(
            decode(&SAMPLE),
            Ok(Vitals {
                health: 18.5,
                food: 20,
                saturation: 3.25,
            })
        );
        for health in [-2.5_f32, 0., 36.] {
            let mut payload = [0; 9];
            payload[..4].copy_from_slice(&health.to_be_bytes());
            assert_eq!(
                decode(&payload),
                Ok(Vitals {
                    health,
                    food: 0,
                    saturation: 0.
                })
            );
        }
    }

    #[test]
    fn rejects_truncation_extra_data_and_malformed_food() {
        for end in 0..SAMPLE.len() {
            assert!(decode(&SAMPLE[..end]).is_err());
        }
        let mut extra = SAMPLE.to_vec();
        extra.push(0);
        assert_eq!(decode(&extra), Err(Error::FrameSize));
        for food in [
            &[21][..],
            &[0xff, 0xff, 0xff, 0xff, 0x0f], // -1
            &[0x80],                         // Missing terminator
            &[0x80, 0x80, 0x80, 0x80, 0x10], // Overflow
            &[0x80, 0x80, 0x80, 0x80, 0x80, 0],
        ] {
            let payload = [&SAMPLE[..4], food, &SAMPLE[5..]].concat();
            assert!(decode(&payload).is_err());
        }
    }

    #[test]
    fn rejects_nonfinite_readings_and_negative_saturation() {
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -0.25] {
            let mut payload = SAMPLE;
            payload[5..].copy_from_slice(&bad.to_be_bytes());
            assert_eq!(decode(&payload), Err(Error::Packet));
            if !bad.is_finite() {
                let mut payload = SAMPLE;
                payload[..4].copy_from_slice(&bad.to_be_bytes());
                assert_eq!(decode(&payload), Err(Error::Packet));
            }
        }
    }
}
