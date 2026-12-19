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

    /// [Protocol 47 block placement](https://github.com/PrismarineJS/minecraft-data/blob/master/data/pc/1.8/proto.yml#L906-L912)
    /// with the [use-in-air sentinel](https://github.com/bangbang93/minecraft-protocol/blob/master/protocol.md#玩家放置方块).
    /// Keep the exact validated slot, including any tags, out of the Debug-printable Outbound enum.
    pub fn use_item(self, slot: &crate::inventory::WireStack<'_>) -> Result<Vec<u8>> {
        let item = slot.bytes();
        const OVERHEAD: usize = 1 + 8 + 1 + 3; // ID, position, face, cursor.
        if item.len() > MAX_DECODED - OVERHEAD {
            return Err(Error::FrameSize);
        }
        let mut body = Vec::with_capacity(OVERHEAD + item.len());
        body.push(0x08);
        body.extend_from_slice(&[0xff; 9]); // Packed (-1, -1, -1), then face 255.
        body.extend_from_slice(item);
        body.extend_from_slice(&[0; 3]);
        self.encode_body(&body)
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

#[test]
fn use_item_preserves_the_exact_held_slot_and_air_sentinel() {
    for slot in [
        &[1, 11, 1, 0, 9, 0][..],
        &[1, 11, 1, 0, 9, 10, 0, 0, 1, 0, 1, b'x', 42, 0],
    ] {
        let mut set = vec![0, 0, 36];
        set.extend_from_slice(slot);
        let (_, held) = crate::inventory::set_wire(&set).unwrap().unwrap();
        let held = held.unwrap();
        let mut body = vec![0x08];
        body.extend_from_slice(&(-1_i64).to_be_bytes());
        body.push(255);
        body.extend_from_slice(slot);
        body.extend_from_slice(&[0, 0, 0]);

        let size = body.len() as u8;
        let plain = Framing::default().use_item(&held).unwrap();
        assert_eq!(plain[0], size);
        assert_eq!(plain[1..], body);
        for threshold in [size, size + 1] {
            let framing = Framing::negotiated(&[threshold]).unwrap();
            let wire = framing.use_item(&held).unwrap();
            assert_eq!(wire[1], if threshold == size { size } else { 0 });
            let mut input = wire.as_slice();
            let packet = framing.read(&mut input).unwrap();
            assert_eq!(packet.id(), 0x08);
            assert_eq!(packet.payload(), &body[1..]);
            assert!(input.is_empty());
        }
    }
}

#[test]
fn use_item_checks_the_larger_wrapper_before_compressing() {
    // A valid Set Slot containing a byte-array tag can fit while the use request cannot.
    let mut set = vec![0, 0, 36, 1, 11, 1, 0, 9, 10, 0, 0, 7, 0, 1, b'x'];
    let count = MAX_DECODED - set.len() - 4 - 1;
    set.extend_from_slice(&(count as i32).to_be_bytes());
    set.resize(MAX_DECODED, 0); // Array bytes and the final compound terminator.
    let (_, held) = crate::inventory::set_wire(&set).unwrap().unwrap();
    let held = held.unwrap();
    for framing in [Framing::default(), Framing::negotiated(&[1]).unwrap()] {
        assert_eq!(framing.use_item(&held), Err(Error::FrameSize));
    }
}
