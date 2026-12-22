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

/// A point on the selected block in protocol 47 coordinates.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BlockHit {
    pub position: [i32; 3],
    /// Down, up, north, south, west or east, numbered from zero.
    pub face: u8,
    /// Block-local X, Y and Z in sixteenths, including both endpoints.
    pub cursor: [u8; 3],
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
        self.placement(-1, 255, slot.bytes(), [0; 3])
    }

    /// Request use on a block face. Pass None only for a known empty hand.
    /// The server decides whether this activates the block or places an item.
    pub fn use_block(
        self,
        hit: BlockHit,
        slot: Option<&crate::inventory::WireStack<'_>>,
    ) -> Result<Vec<u8>> {
        let [x, y, z] = hit.position;
        let horizontal = -30_000_000..30_000_000;
        if !horizontal.contains(&x)
            || !horizontal.contains(&z)
            || !(0..=255).contains(&y)
            || hit.face > 5
            || hit.cursor.iter().any(|&v| v > 16)
        {
            return Err(Error::Packet);
        }
        // Inverse of pose::spawn. Mask Z so a negative value cannot overwrite Y or X.
        let packed = (i64::from(x) << 38) | (i64::from(y) << 26) | (i64::from(z) & 0x03ff_ffff);
        let item = slot.map_or(&[0xff; 2][..], |stack| stack.bytes());
        self.placement(packed, hit.face, item, hit.cursor)
    }

    fn placement(self, position: i64, face: u8, item: &[u8], cursor: [u8; 3]) -> Result<Vec<u8>> {
        const OVERHEAD: usize = 1 + 8 + 1 + 3; // ID, position, face, cursor.
        if item.len() > MAX_DECODED - OVERHEAD {
            return Err(Error::FrameSize);
        }
        let mut body = Vec::with_capacity(OVERHEAD + item.len());
        body.push(0x08);
        body.extend_from_slice(&position.to_be_bytes());
        body.push(face);
        body.extend_from_slice(item);
        body.extend_from_slice(&cursor);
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

#[cfg(test)]
const HIT: BlockHit = BlockHit {
    position: [-3, 65, -11],
    face: 5,
    cursor: [16, 3, 1],
};

#[test]
fn use_block_packs_negative_coordinates_and_an_empty_hand() {
    let wire = Framing::default().use_block(HIT, None).unwrap();
    assert_eq!(
        wire,
        [
            15, 8, 0xff, 0xff, 0xff, 0x41, 7, 0xff, 0xff, 0xf5, 5, 0xff, 0xff, 16, 3, 1
        ]
    );
}

#[test]
fn use_block_retains_the_tagged_slot_and_all_six_faces_under_compression() {
    let set = [0, 0, 36, 0, 1, 8, 0, 2, 10, 0, 0, 1, 0, 1, b'x', 42, 0];
    let (_, held) = crate::inventory::set_wire(&set).unwrap().unwrap();
    let held = held.unwrap();
    let framing = Framing::negotiated(&[1]).unwrap();
    for position in [[-30_000_000, 255, 29_999_999], [29_999_999, 0, -30_000_000]] {
        for (face, cursor) in [
            (0, [1, 0, 15]),
            (1, [1, 16, 15]),
            (2, [1, 8, 0]),
            (3, [1, 8, 16]),
            (4, [0, 8, 15]),
            (5, [16, 8, 15]),
        ] {
            let hit = BlockHit {
                position,
                face,
                cursor,
            };
            let wire = framing.use_block(hit, Some(&held)).unwrap();
            let mut input = wire.as_slice();
            let packet = framing.read(&mut input).unwrap();
            assert!(input.is_empty());
            assert_eq!(packet.id(), 0x08);
            let payload = packet.payload();
            assert_eq!(crate::pose::spawn(&payload[..8]), Ok(position));
            assert_eq!(payload[8], face);
            assert_eq!(&payload[9..payload.len() - 3], &set[3..]);
            assert!(payload.ends_with(&cursor));
        }
    }
}

#[test]
fn use_block_rejects_invalid_positions_faces_and_cursor_offsets() {
    let framing = Framing::default();
    for position in [
        [-30_000_001, 1, 0],
        [30_000_000, 1, 0],
        [0, -1, 0],
        [0, 256, 0],
        [0, 1, -30_000_001],
        [0, 1, 30_000_000],
    ] {
        assert_eq!(
            framing.use_block(BlockHit { position, ..HIT }, None),
            Err(Error::Packet)
        );
    }
    for face in [6, 255] {
        assert_eq!(
            framing.use_block(BlockHit { face, ..HIT }, None),
            Err(Error::Packet)
        );
    }
    for cursor in [[17, 0, 0], [16, 17, 0], [16, 0, 255]] {
        assert_eq!(
            framing.use_block(BlockHit { cursor, ..HIT }, None),
            Err(Error::Packet)
        );
    }
}

#[test]
fn placement_checks_the_larger_wrapper_before_compressing() {
    // A valid Set Slot containing a byte-array tag can fit while the use request cannot.
    let mut set = vec![0, 0, 36, 1, 11, 1, 0, 9, 10, 0, 0, 7, 0, 1, b'x'];
    let count = MAX_DECODED - set.len() - 4 - 1;
    set.extend_from_slice(&(count as i32).to_be_bytes());
    set.resize(MAX_DECODED, 0); // Array bytes and the final compound terminator.
    let (_, held) = crate::inventory::set_wire(&set).unwrap().unwrap();
    let held = held.unwrap();
    for framing in [Framing::default(), Framing::negotiated(&[1]).unwrap()] {
        assert_eq!(framing.use_item(&held), Err(Error::FrameSize));
        assert_eq!(framing.use_block(HIT, Some(&held)), Err(Error::FrameSize));
    }
}
