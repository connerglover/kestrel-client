//! One bounded recording of uncompressed Protocol 47 clientbound Play bodies.
//! Each entry stores elapsed milliseconds and byte length as big-endian u32s.

use crate::Error;
use kestrel_protocol::{login, pose};

const MAGIC: &[u8; 8] = b"KSTRPL01";
pub(super) const MAX_BYTES: usize = 32 * 1024 * 1024;
const MAX_ENTRIES: usize = 65_536;
const MAX_MS: u32 = 600_000;
const MAX_BODY: usize = (1 << 21) - 1;

fn word(input: &mut &[u8]) -> Result<u32, Error> {
    let (bytes, rest) = input.split_first_chunk().ok_or(Error::Recording)?;
    *input = rest;
    Ok(u32::from_be_bytes(*bytes))
}

// The ordinary session expects a VarInt length before each packet body.
fn frame(body: &[u8]) -> Vec<u8> {
    let mut size = body.len();
    let mut bytes = Vec::with_capacity(size + 3);
    while size >= 128 {
        bytes.push(size as u8 | 0x80);
        size >>= 7;
    }
    bytes.push(size as u8);
    bytes.extend_from_slice(body);
    bytes
}

pub(super) fn decode(input: Vec<u8>) -> Result<Vec<(u32, Vec<u8>)>, Error> {
    if input.len() > MAX_BYTES {
        return Err(Error::Capacity);
    }
    let mut rest = input.strip_prefix(MAGIC).ok_or(Error::Recording)?;
    let mut packets = Vec::new();
    let mut previous = 0;
    while !rest.is_empty() {
        if packets.len() == MAX_ENTRIES {
            return Err(Error::Capacity);
        }
        let elapsed = word(&mut rest)?;
        if elapsed > MAX_MS || elapsed < previous || (packets.is_empty() && elapsed != 0) {
            return Err(Error::Recording);
        }
        let len = word(&mut rest)? as usize;
        if !(1..=MAX_BODY).contains(&len) {
            return Err(Error::Recording);
        }
        let body = rest.split_off(..len).ok_or(Error::Recording)?;
        // All known IDs fit one byte. Reject noncanonical encodings so a
        // disguised Join or compression change cannot reach the session.
        let (&id, payload) = body.split_first().ok_or(Error::Recording)?;
        match id {
            1 if packets.is_empty() => {
                pose::join(payload)?;
            }
            _ if packets.is_empty() => return Err(Error::Recording),
            1 | 0x46 | 0x4a..=u8::MAX => return Err(Error::Recording),
            0x40 => {
                login::disconnect(payload)?;
                if !rest.is_empty() {
                    return Err(Error::Recording);
                }
            }
            _ => {}
        }
        packets.push((elapsed, frame(body)));
        previous = elapsed;
    }
    if packets.is_empty() {
        return Err(Error::Recording);
    }
    Ok(packets)
}

#[cfg(test)]
mod tests {
    use super::*;

    const JOIN: &[u8] = b"\x01\0\0\0\x42\0\0\x01\x02\x04flat\0";
    const END: &[u8] = b"\x40\x02{}";

    fn append(tape: &mut Vec<u8>, elapsed: u32, body: &[u8]) {
        tape.extend_from_slice(&elapsed.to_be_bytes());
        tape.extend_from_slice(&(body.len() as u32).to_be_bytes());
        tape.extend_from_slice(body);
    }

    fn joined() -> Vec<u8> {
        let mut tape = b"KSTRPL01".to_vec();
        append(&mut tape, 0, JOIN);
        tape
    }

    #[test]
    fn preserves_equal_times_and_frames_each_body_in_order() {
        let mut tape = joined();
        append(&mut tape, 0, &[0, 47]);
        append(&mut tape, 600_000, END);
        assert_eq!(
            decode(tape).unwrap(),
            [
                (0, [&[15][..], JOIN].concat()),
                (0, vec![2, 0, 47]),
                (600_000, vec![4, 0x40, 2, b'{', b'}']),
            ]
        );
    }

    #[test]
    fn rejects_partial_entries_empty_recordings_and_wrong_versions() {
        let valid = joined();
        for end in 0..valid.len() {
            assert!(decode(valid[..end].to_vec()).is_err());
        }
        let mut wrong = valid.clone();
        wrong[7] = b'2';
        assert!(decode(wrong).is_err());
        let mut extra = valid.clone();
        append(&mut extra, 1, &[0, 47]);
        for end in valid.len() + 1..extra.len() {
            assert!(decode(extra[..end].to_vec()).is_err());
        }
    }

    #[test]
    fn requires_one_valid_join_and_a_single_uncompressed_play_phase() {
        for first in [&[0, 47][..], END, &[1], &[0x46, 0]] {
            let mut tape = MAGIC.to_vec();
            append(&mut tape, 0, first);
            assert!(decode(tape).is_err());
        }
        for body in [JOIN, &[0x46, 0], &[0xc6, 0, 0], &[0x4a], &[0xff], &[0x40]] {
            let mut tape = joined();
            append(&mut tape, 1, body);
            assert!(decode(tape).is_err());
        }
        let mut tape = joined();
        append(&mut tape, 1, END);
        append(&mut tape, 1, &[0, 47]);
        assert_eq!(decode(tape), Err(Error::Recording));
    }

    #[test]
    fn timestamps_start_at_zero_and_never_rewind_or_exceed_ten_minutes() {
        let mut tape = MAGIC.to_vec();
        append(&mut tape, 1, JOIN);
        assert_eq!(decode(tape), Err(Error::Recording));
        for elapsed in [9, 600_001, u32::MAX] {
            let mut tape = joined();
            append(&mut tape, 10, &[0, 47]);
            append(&mut tape, elapsed, &[0, 48]);
            assert_eq!(decode(tape), Err(Error::Recording));
        }
    }

    #[test]
    fn bounds_body_lengths_and_encodes_all_three_varint_widths() {
        for (size, prefix) in [
            (1, &[1][..]),
            (127, &[127]),
            (128, &[0x80, 1]),
            (16_383, &[0xff, 0x7f]),
            (16_384, &[0x80, 0x80, 1]),
            (2_097_151, &[0xff, 0xff, 0x7f]),
        ] {
            let mut tape = joined();
            let body = vec![0x49; size];
            append(&mut tape, 1, &body);
            let packets = decode(tape).unwrap();
            assert_eq!(packets[1].1.strip_prefix(prefix), Some(body.as_slice()));
        }
        let mut empty = joined();
        append(&mut empty, 0, &[]);
        assert_eq!(decode(empty), Err(Error::Recording));
        let mut oversized = joined();
        append(&mut oversized, 0, &vec![0x49; 2_097_152]);
        assert!(matches!(decode(oversized), Err(Error::Recording)));
        let mut truncated = joined();
        truncated.extend_from_slice(&0u32.to_be_bytes());
        truncated.extend_from_slice(&u32::MAX.to_be_bytes());
        assert_eq!(decode(truncated), Err(Error::Recording));
    }

    #[test]
    fn caps_entry_count_and_total_bytes() {
        let mut tape = joined();
        for _ in 1..65_536 {
            append(&mut tape, 0, &[0, 47]);
        }
        assert_eq!(decode(tape.clone()).unwrap().len(), 65_536);
        append(&mut tape, 0, &[0, 47]);
        assert_eq!(decode(tape), Err(Error::Capacity));
        assert_eq!(decode(vec![0; 32 * 1024 * 1024 + 1]), Err(Error::Capacity));
    }
}
