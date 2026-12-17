//! Incremental assembly of protocol 47 frames from already decrypted bytes.

use crate::{Error, Result, integer};

#[derive(Default)]
enum State {
    #[default]
    Prefix,
    Payload(usize),
    OversizedPrefix,
    EmptyPayload,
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
        self.bytes.is_empty()
    }

    /// Consumes only the bytes needed for one frame. A malformed length
    /// permanently fails this assembler. Start a fresh assembler on reconnect.
    pub fn push(&mut self, input: &mut &[u8]) -> Result<Option<Vec<u8>>> {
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
                            State::Payload(length)
                        };
                    } else if self.bytes.len() == 3 {
                        self.state = State::OversizedPrefix;
                    }
                }
                State::Payload(remaining) => {
                    let take = remaining.min(input.len());
                    let (body, rest) = input.split_at(take);
                    self.bytes.extend_from_slice(body);
                    *input = rest;
                    if take == remaining {
                        self.state = State::Prefix;
                        return Ok(Some(std::mem::take(&mut self.bytes)));
                    }
                    self.state = State::Payload(remaining - take);
                    return Ok(None);
                }
                State::OversizedPrefix => return Err(Error::VarInt),
                State::EmptyPayload => return Err(Error::FrameSize),
            }
        }
    }
}
