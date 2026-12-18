//! Protocol 47 framing on an already decrypted stream. Reading one packet at a
//! time keeps a threshold change from affecting the frame which carried it.
//! <https://c4k3.github.io/wiki.vg/Protocol.html#With_compression>
use crate::{Error, Result, frame, integer, outbound::Outbound, put, send};
use flate2::{Compression, Decompress, FlushDecompress, Status, write::ZlibEncoder};
use std::io::{Read, Write};

pub const MAX_DECODED: usize = 2 * 1024 * 1024;
const MAX_WIRE: usize = (1 << 21) - 1;

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub struct Framing {
    threshold: Option<usize>,
}

/// Does not implement Debug. A payload may contain names, chat or other private data.
pub struct Packet {
    bytes: Vec<u8>,
    offset: usize,
    id: u8,
}

impl Packet {
    pub fn id(&self) -> u8 {
        self.id
    }
    pub fn payload(&self) -> &[u8] {
        &self.bytes[self.offset..]
    }

    /// Decode a payload consisting of exactly one VarInt, e.g. a keepalive.
    pub fn number(&self) -> Result<i32> {
        let mut rest = self.payload();
        let number = integer(&mut rest, 5)?;
        if !rest.is_empty() {
            return Err(Error::Packet);
        }
        Ok(number)
    }
}

impl Framing {
    /// Call only for a validated Set Compression event in the correct protocol state.
    pub fn negotiated(mut payload: &[u8]) -> Result<Self> {
        let threshold = integer(&mut payload, 5)?;
        if !payload.is_empty() {
            return Err(Error::Packet);
        }
        Ok(Self {
            threshold: usize::try_from(threshold).ok(),
        })
    }

    /// Encode one validated serverbound play packet for the current framing mode.
    pub fn encode(self, packet: &Outbound) -> Result<Vec<u8>> {
        self.encode_body(&packet.body()?)
    }

    pub(crate) fn encode_body(self, body: &[u8]) -> Result<Vec<u8>> {
        let mut wire = Vec::new();
        if let Some(threshold) = self.threshold {
            let mut envelope = Vec::new();
            if body.len() < threshold {
                put(&mut envelope, 0);
                envelope.extend_from_slice(body);
            } else {
                if body.len() > MAX_DECODED {
                    return Err(Error::Compression);
                }
                put(&mut envelope, body.len() as i32);
                let mut encoder = ZlibEncoder::new(envelope, Compression::fast());
                encoder.write_all(body).map_err(|_| Error::Compression)?;
                envelope = encoder.finish().map_err(|_| Error::Compression)?;
            }
            send(&mut wire, &envelope)?;
        } else {
            send(&mut wire, body)?;
        }
        Ok(wire)
    }

    /// Read one whole packet. A read error may have consumed part of the
    /// stream. For nonblocking input use [`crate::stream::Assembler::packet`].
    pub fn read(self, stream: &mut impl Read) -> Result<Packet> {
        self.decode(frame(stream, MAX_WIRE)?, 0)
    }

    // Both callers have already validated the wire length. Incremental
    // assembly retains its prefix, while a blocking read strips it.
    pub(super) fn decode(self, mut bytes: Vec<u8>, start: usize) -> Result<Packet> {
        let mut data = &bytes[start..];
        if let Some(threshold) = self.threshold {
            let length = usize::try_from(integer(&mut data, 5)?).map_err(|_| Error::Compression)?;
            if length == 0 {
                if data.len() >= threshold {
                    return Err(Error::Compression);
                }
            } else {
                if length > MAX_DECODED || length < threshold || data.is_empty() {
                    return Err(Error::Compression);
                }
                // One byte of headroom exposes an overstated compression ratio
                // and lets the decoder finish checking the zlib trailer.
                let mut decoded = vec![0; length + 1];
                let mut zlib = Decompress::new(true);
                let status = zlib
                    .decompress(data, &mut decoded, FlushDecompress::Finish)
                    .map_err(|_| Error::Compression)?;
                if status != Status::StreamEnd
                    || zlib.total_in() != data.len() as u64
                    || zlib.total_out() != length as u64
                {
                    return Err(Error::Compression);
                }
                decoded.truncate(length);
                bytes = decoded;
                data = bytes.as_slice();
            }
        }
        let id = u8::try_from(integer(&mut data, 5)?).map_err(|_| Error::Packet)?;
        Ok(Packet {
            id,
            offset: bytes.len() - data.len(),
            bytes,
        })
    }
}
