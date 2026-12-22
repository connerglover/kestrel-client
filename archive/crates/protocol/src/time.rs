//! Protocol 47 clientbound Time Update (0x03), excluding ID and framing.

use crate::{Error, Result};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Time {
    pub age: i64,
    pub day: i64,
}

/// Preserve both signed readings, including negative time of day.
pub fn decode(payload: &[u8]) -> Result<Time> {
    let (age, day) = payload.split_first_chunk().ok_or(Error::FrameSize)?;
    Ok(Time {
        age: i64::from_be_bytes(*age),
        day: i64::from_be_bytes(day.try_into().map_err(|_| Error::FrameSize)?),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preserves_signed_big_endian_age_and_day() {
        for (age, day) in [
            (0x0102_0304_0506_0708, -24_001),
            (i64::MIN, i64::MAX),
            (i64::MAX, i64::MIN),
        ] {
            let payload = [age.to_be_bytes(), day.to_be_bytes()].concat();
            assert_eq!(decode(&payload), Ok(Time { age, day }));
        }
    }

    #[test]
    fn requires_exactly_sixteen_bytes() {
        let bytes = [0; 17];
        for len in 0..16 {
            assert_eq!(decode(&bytes[..len]), Err(Error::FrameSize));
        }
        assert_eq!(decode(&bytes[..16]), Ok(Time { age: 0, day: 0 }));
        assert_eq!(decode(&bytes), Err(Error::FrameSize));
    }
}
