//! Protocol 47 clientbound Change Game State (0x2B), without ID or framing.
//! The 1.8 schema supplies reason names and field types:
//! <https://github.com/PrismarineJS/minecraft-data/blob/master/data/pc/1.8/proto.yml#L453-L466>.
//! Keep the rain toggles separate from the explicit intensity updates.
//! Level ranges: <https://minecraft.wiki/w/Java_Edition_protocol/Packets#Game_Event>.

use crate::{Error, Result};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Weather {
    BeginRain,
    EndRain,
    Rain(f32),
    Thunder(f32),
}

/// Only reasons 7 and 8 carry intensities. Leave the other game events
/// (including game mode) to their own handlers.
pub fn decode(payload: &[u8]) -> Result<Option<Weather>> {
    let &[reason, a, b, c, d] = payload else {
        return Err(Error::FrameSize);
    };
    let level = f32::from_be_bytes([a, b, c, d]);
    match reason {
        1 => Ok(Some(Weather::BeginRain)),
        2 => Ok(Some(Weather::EndRain)),
        7 | 8 if !(0.0..=1.0).contains(&level) => Err(Error::Packet),
        7 => Ok(Some(Weather::Rain(level))),
        8 => Ok(Some(Weather::Thunder(level))),
        _ => Ok(None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn separates_toggles_from_big_endian_levels() {
        assert_eq!(decode(&[1, 0, 0, 0, 0]), Ok(Some(Weather::BeginRain)));
        assert_eq!(decode(&[2, 0, 0, 0, 0]), Ok(Some(Weather::EndRain)));
        assert_eq!(
            decode(&[7, 0x3e, 0x80, 0, 0]),
            Ok(Some(Weather::Rain(0.25)))
        );
        assert_eq!(decode(&[8, 0x3f, 0, 0, 0]), Ok(Some(Weather::Thunder(0.5))));
    }

    #[test]
    fn accepts_endpoints_and_rejects_invalid_levels() {
        for reason in [7, 8] {
            let sample = |level: f32| {
                let [a, b, c, d] = level.to_be_bytes();
                decode(&[reason, a, b, c, d])
            };
            for level in [0.0, 1.0] {
                let event = if reason == 7 {
                    Weather::Rain(level)
                } else {
                    Weather::Thunder(level)
                };
                assert_eq!(sample(level), Ok(Some(event)));
            }
            for level in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -0.01, 1.01] {
                assert_eq!(sample(level), Err(Error::Packet));
            }
        }
    }

    #[test]
    fn requires_exact_framing_even_for_unhandled_reasons() {
        for reason in [1, 2, 3, 7, 8, 255] {
            let bytes = [reason, 0, 0, 0, 0, 0];
            for length in [0, 1, 2, 3, 4, 6] {
                assert_eq!(decode(&bytes[..length]), Err(Error::FrameSize));
            }
        }
        for reason in [0, 3, 4, 5, 6, 9, 10, 255] {
            assert_eq!(decode(&[reason, 0x40, 0, 0, 0]), Ok(None));
        }
    }
}
