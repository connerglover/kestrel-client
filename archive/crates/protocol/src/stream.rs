//! Incremental assembly of protocol 47 frames from already decrypted bytes.

use crate::{
    Error, Result,
    framing::{Framing, Packet},
    integer,
};

#[derive(Default)]
enum State {
    #[default]
    Prefix,
    Payload {
        start: usize,
        remaining: usize,
    },
    OversizedPrefix,
    EmptyPayload,
    InvalidPacket,
}

/// Buffers at most one frame, including its three-byte maximum length prefix.
#[derive(Default)]
pub struct Assembler {
    state: State,
    bytes: Vec<u8>,
}

impl Assembler {
    /// Returns whether EOF would fall between frames. A failed assembler is
    /// never empty.
    pub fn is_empty(&self) -> bool {
        matches!(self.state, State::Prefix) && self.bytes.is_empty()
    }

    /// Limit the next read to the current frame. While its length prefix is
    /// incomplete, read one byte at a time. Between frames or after a fatal
    /// error there is no partial frame to complete.
    pub fn remaining_in_frame(&self) -> Option<usize> {
        match self.state {
            State::Prefix => (!self.bytes.is_empty()).then_some(1),
            State::Payload { remaining, .. } => Some(remaining),
            State::OversizedPrefix | State::EmptyPayload | State::InvalidPacket => None,
        }
    }

    /// Decode one packet without copying the completed wire frame. Use the
    /// same framing until completion. Retire this assembler on any error.
    pub fn packet(&mut self, input: &mut &[u8], framing: Framing) -> Result<Option<Packet>> {
        let Some((start, bytes)) = self.assemble(input)? else {
            return Ok(None);
        };
        framing.decode(bytes, start).map(Some).inspect_err(|_| {
            self.state = State::InvalidPacket;
        })
    }

    /// Consumes only the bytes needed for one frame. A malformed length
    /// permanently fails this assembler. Start a fresh assembler on reconnect.
    pub fn push(&mut self, input: &mut &[u8]) -> Result<Option<Vec<u8>>> {
        Ok(self.assemble(input)?.map(|(_, bytes)| bytes))
    }

    fn assemble(&mut self, input: &mut &[u8]) -> Result<Option<(usize, Vec<u8>)>> {
        loop {
            match self.state {
                State::Prefix => {
                    let Some((&byte, rest)) = input.split_first() else {
                        return Ok(None);
                    };
                    *input = rest;
                    self.bytes.push(byte);
                    if byte < 128 {
                        let mut prefix = self.bytes.as_slice();
                        let length = integer(&mut prefix, 3)? as usize;
                        self.state = if length == 0 {
                            State::EmptyPayload
                        } else {
                            State::Payload {
                                start: self.bytes.len(),
                                remaining: length,
                            }
                        };
                    } else if self.bytes.len() == 3 {
                        self.state = State::OversizedPrefix;
                    }
                }
                State::Payload { start, remaining } => {
                    let take = remaining.min(input.len());
                    let (body, rest) = input.split_at(take);
                    // Grow with received bytes. Ordinary Vec growth can double
                    // capacity for just the last byte of a large frame.
                    let capacity = self.bytes.capacity();
                    if take > capacity - self.bytes.len() {
                        self.bytes.reserve_exact(take.max(capacity).min(remaining));
                    }
                    self.bytes.extend_from_slice(body);
                    *input = rest;
                    if take == remaining {
                        self.state = State::Prefix;
                        return Ok(Some((start, std::mem::take(&mut self.bytes))));
                    }
                    self.state = State::Payload {
                        start,
                        remaining: remaining - take,
                    };
                    return Ok(None);
                }
                State::OversizedPrefix => return Err(Error::VarInt),
                State::EmptyPayload => return Err(Error::FrameSize),
                State::InvalidPacket => return Err(Error::Packet),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Independently framed Python zlib.compress(bytes([0, 47])).
    const COMPRESSED: &[u8] = &[11, 2, 120, 156, 99, 208, 7, 0, 0, 49, 0, 48];

    #[test]
    fn read_limit_tracks_a_split_prefix_and_stops_before_the_next_frame() {
        let mut stream = Assembler::default();
        assert_eq!(stream.remaining_in_frame(), None);
        for (byte, limit) in [(0x80, 1), (0x80, 1), (1, 16_384)] {
            assert!(stream.push(&mut &[byte][..]).unwrap().is_none());
            assert_eq!(stream.remaining_in_frame(), Some(limit));
        }
        let mut wire = vec![42; 16_384];
        wire.extend([2, 0, 19]);
        assert!(stream.push(&mut &wire[..16_380]).unwrap().is_none());
        let remaining = stream.remaining_in_frame().unwrap();
        assert_eq!(remaining, 4);
        let (mut end, next) = wire[16_380..].split_at(remaining);
        assert!(stream.push(&mut end).unwrap().is_some());
        assert!(end.is_empty());
        assert_eq!(stream.remaining_in_frame(), None);
        assert_eq!(next, [2, 0, 19]);
    }

    #[test]
    fn malformed_lengths_leave_no_valid_read_limit() {
        for mut input in [&[0][..], &[0x80, 0x80, 0x80][..]] {
            let mut stream = Assembler::default();
            assert!(stream.push(&mut input).is_err());
            assert_eq!(stream.remaining_in_frame(), None);
            assert!(!stream.is_empty());
        }
    }

    #[test]
    fn every_compressed_split_can_resume_or_retire_before_reconnect() {
        let mode = Framing::negotiated(&[2]).unwrap();
        let raw = [2, 0, 19];
        for split in 1..COMPRESSED.len() {
            for resume in [true, false] {
                let mut stream = Assembler::default();
                let (mut first, rest) = COMPRESSED.split_at(split);
                assert!(stream.packet(&mut first, mode).unwrap().is_none());
                assert!(first.is_empty());
                assert!(stream.packet(&mut &[][..], mode).unwrap().is_none());
                assert!(!stream.is_empty());
                assert_eq!(stream.remaining_in_frame(), Some(rest.len()));
                if resume {
                    let bytes = [rest, COMPRESSED].concat();
                    let mut input = bytes.as_slice();
                    let packet = stream.packet(&mut input, mode).unwrap().unwrap();
                    assert_eq!((packet.id(), packet.number()), (0, Ok(47)));
                    assert_eq!(input, COMPRESSED);
                    assert!(stream.is_empty());
                    assert_eq!(stream.remaining_in_frame(), None);
                }
                // A new transport starts with no partial frame or threshold.
                stream = Assembler::default();
                let mut input = raw.as_slice();
                let packet = stream
                    .packet(&mut input, Framing::default())
                    .unwrap()
                    .unwrap();
                assert_eq!((packet.id(), packet.number()), (0, Ok(19)));
                assert!(input.is_empty());
            }
        }
    }

    #[test]
    fn missing_checksum_byte_retires_stream_without_consuming_next_frame() {
        let mode = Framing::negotiated(&[2]).unwrap();
        let mut bad = COMPRESSED[..COMPRESSED.len() - 1].to_vec();
        bad[0] -= 1;
        let mut stream = Assembler::default();
        assert!(stream.packet(&mut &bad[..5], mode).unwrap().is_none());
        let bytes = [&bad[5..], COMPRESSED].concat();
        let mut input = bytes.as_slice();
        assert_eq!(
            stream.packet(&mut input, mode).err(),
            Some(Error::Compression)
        );
        assert!(!stream.is_empty());
        assert_eq!(stream.remaining_in_frame(), None);
        assert!(stream.packet(&mut input, mode).is_err());
        assert!(stream.push(&mut input).is_err());
        assert_eq!(input, COMPRESSED);
    }

    #[test]
    fn fragmented_maximum_frame_bounds_capacity() {
        let mut stream = Assembler::default();
        let mut wire = vec![255, 255, 127];
        wire.resize(3 + 0x1f_ffff, 42);
        // Hold back the last byte so geometric growth would overshoot.
        let mut first = &wire[..wire.len() - 1];
        assert!(stream.push(&mut first).unwrap().is_none());
        let frame = stream.push(&mut &wire[wire.len() - 1..]).unwrap().unwrap();
        assert_eq!(frame.capacity(), wire.len());
        assert_eq!(frame, wire);
    }

    #[test]
    fn packet_reuses_the_assembled_buffer_below_threshold() {
        // Below the threshold the wire contains a zero data length before the ID.
        let mut stream = Assembler::default();
        stream.bytes.reserve_exact(5);
        let mode = Framing::negotiated(&[8]).unwrap();
        let mut first = &[4, 0, 5, 11][..];
        assert!(stream.packet(&mut first, mode).unwrap().is_none());
        let payload = stream.bytes[3..].as_ptr();
        let packet = stream.packet(&mut &[12][..], mode).unwrap().unwrap();
        assert_eq!(packet.id(), 5);
        assert_eq!(packet.payload(), [11, 12]);
        assert_eq!(packet.payload().as_ptr(), payload);
    }
}
