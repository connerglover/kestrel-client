//! Offline envelopes. Compression layout only:
//! <https://c4k3.github.io/wiki.vg/Protocol.html#With_compression>.
//! Payloads use synthetic markers only.
use flate2::{Compression, write::ZlibEncoder};
use kestrel_protocol::{
    Error,
    framing::{Framing, MAX_DECODED},
    outbound::Outbound,
};
use std::io::{self, Read, Write};

// Independently produced with Python zlib.compress(bytes([8, 255, 0, 22])).
const ZLIB: &[u8] = &[120, 156, 227, 248, 207, 32, 6, 0, 3, 55, 1, 30];
const OFF: &[u8] = &[255, 255, 255, 255, 15]; // -1

fn sized(n: usize, bytes: &[u8]) -> Vec<u8> {
    let mut remaining = n;
    let mut result = Vec::new();
    while remaining >= 128 {
        result.push((remaining % 128) as u8 + 128);
        remaining /= 128;
    }
    result.push(remaining as u8);
    result.extend_from_slice(bytes);
    result
}

fn compressed(decoded_len: usize, zlib: &[u8]) -> Vec<u8> {
    let body = sized(decoded_len, zlib);
    sized(body.len(), &body)
}

struct Chunks<'a> {
    step: usize,
    rest: &'a [u8],
}

impl Read for Chunks<'_> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let n = self.step.min(buffer.len());
        self.rest.read(&mut buffer[..n])
    }
}

#[test]
fn coalesced_switches_apply_only_to_the_next_frame_even_with_short_reads() {
    // Start uncompressed. Set threshold to 8, lower it to 4 for the compressed
    // marker, then raise it back to 8 before the raw 6-byte disabling packet.
    let stream = [
        &[2, 0x46, 8, 3, 0, 0x46, 4][..],
        &compressed(4, ZLIB),
        &[3, 0, 0x46, 8, 7, 0, 0x46],
        OFF,
        &[2, 5, 99],
    ]
    .concat();
    for step in 1..=stream.len() {
        let mut source = Chunks {
            step,
            rest: &stream,
        };
        let mut mode = Framing::default();
        for (id, n) in [(0x46, 3), (0x46, 4), (8, 14), (0x46, 4), (0x46, 8), (5, 3)] {
            let before = source.rest.len();
            let packet = mode.read(&mut source).unwrap();
            assert_eq!(before - source.rest.len(), n);
            assert_eq!(packet.id(), id);
            match id {
                0x46 => mode = Framing::negotiated(packet.payload()).unwrap(),
                8 => assert_eq!(packet.payload(), [255, 0, 22]),
                5 => assert_eq!(packet.payload(), [99]),
                _ => unreachable!(),
            }
        }
        assert_eq!(mode, Framing::default());
        assert!(source.rest.is_empty());
    }
}

#[test]
fn reject_broken_deflate_checksum_suffix_and_concatenated_streams() {
    let mode = Framing::negotiated(&[1]).unwrap();
    let reject = |zlib: &[u8]| {
        let frame = compressed(4, zlib);
        let bytes = [frame.as_slice(), &[2, 0, 1]].concat();
        let mut source = bytes.as_slice();
        assert_eq!(mode.read(&mut source).err(), Some(Error::Compression));
        assert_eq!(source, [2, 0, 1]);
    };
    for end in 0..ZLIB.len() {
        reject(&ZLIB[..end]);
    }
    for i in [0, 1, 3, 8, 9, 10, 11] {
        let mut bytes = ZLIB.to_vec();
        bytes[i] ^= 1;
        reject(&bytes);
    }
    reject(&[ZLIB, &[0]].concat());
    reject(&[ZLIB, ZLIB].concat());
    reject(&ZLIB[2..8]); // raw DEFLATE lacks the zlib header and checksum
}

#[test]
fn threshold_counts_id_and_payload_without_length_prefixes() {
    let raw = [5, 0, 8, 255, 0, 22];
    for limit in [0, 1, 3, 4, 5, 127] {
        let mode = Framing::negotiated(&[limit]).unwrap();
        assert_eq!(mode.read(&mut raw.as_slice()).is_ok(), limit > 4);
        assert_eq!(
            mode.read(&mut compressed(4, ZLIB).as_slice()).is_ok(),
            limit <= 4
        );
    }
    let mode = Framing::negotiated(&[0]).unwrap();
    for length in [1, 2, 3, 5, 6, MAX_DECODED + 1] {
        assert_eq!(
            mode.read(&mut compressed(length, ZLIB).as_slice()).err(),
            Some(Error::Compression)
        );
    }
}

#[test]
fn malformed_varints_and_empty_frames_stop_at_their_own_boundary() {
    for threshold in [
        &[][..],
        &[128],
        &[1, 0],
        &[128, 128, 128, 128, 16],
        &[255; 6],
    ] {
        assert!(Framing::negotiated(threshold).is_err());
    }
    for (input, expected, remaining) in [
        (&[0, 1, 42][..], Error::FrameSize, 2),
        (&[128, 128, 128, 1, 42], Error::VarInt, 2),
        (&[1, 128, 1, 42], Error::Io(io::ErrorKind::UnexpectedEof), 2),
        (&[2, 128, 2, 1, 42], Error::Packet, 2),
        (&[5, 255, 255, 255, 255, 15, 1, 42], Error::Packet, 2),
        (&[5, 255, 255, 255, 255, 16, 1, 42], Error::VarInt, 2),
    ] {
        let mut stream = input;
        assert_eq!(Framing::default().read(&mut stream).err(), Some(expected));
        assert_eq!(stream.len(), remaining);
    }
    let mode = Framing::negotiated(&[16]).unwrap();
    for mut bad in [
        &[1, 0][..],
        &[1, 128],
        &[5, 255, 255, 255, 255, 15],
        &[5, 255, 255, 255, 255, 16],
    ] {
        assert!(mode.read(&mut bad).is_err());
    }
    let frame = compressed(4, ZLIB);
    let mode = Framing::negotiated(&[4]).unwrap();
    for end in 0..frame.len() {
        assert_eq!(
            mode.read(&mut &frame[..end]).err(),
            Some(Error::Io(io::ErrorKind::UnexpectedEof))
        );
    }
}

#[test]
fn exact_wire_and_decoded_limits_are_distinct() {
    assert_eq!(MAX_DECODED, 2_097_152);
    let mut body = vec![42; MAX_DECODED - 1];
    let wire = sized(body.len(), &body);
    assert_eq!(&wire[..3], [255, 255, 127]);
    let mut stream = Chunks {
        step: 257,
        rest: &wire,
    };
    let packet = Framing::default().read(&mut stream).unwrap();
    assert_eq!(packet.id(), 42);
    assert_eq!(packet.payload(), &body[1..]);
    assert!(stream.rest.is_empty());
    assert_eq!(
        Framing::default().read(&mut &[128, 128, 128, 1][..]).err(),
        Some(Error::VarInt)
    );

    body.push(23);
    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::fast());
    encoder.write_all(&body).unwrap();
    let zlib = encoder.finish().unwrap();
    let mode = Framing::negotiated(&[128, 2]).unwrap();
    let wire = compressed(body.len(), &zlib);
    let mut stream = Chunks {
        step: 1,
        rest: &wire,
    };
    let packet = mode.read(&mut stream).unwrap();
    assert_eq!(packet.id(), 42);
    assert_eq!(packet.payload(), &body[1..]);
    assert!(stream.rest.is_empty());
    for n in [256, MAX_DECODED - 1, MAX_DECODED + 1] {
        assert_eq!(
            mode.read(&mut compressed(n, &zlib).as_slice()).err(),
            Some(Error::Compression)
        );
    }
}

#[test]
fn encode_keepalive_at_the_compression_boundary() {
    let packet = Outbound::KeepAlive(-1);
    let raw = [6, 0, 255, 255, 255, 255, 15];
    for mode in [Framing::default(), Framing::negotiated(OFF).unwrap()] {
        assert_eq!(mode.encode(&packet).unwrap(), raw);
    }
    let mode = Framing::negotiated(&[7]).unwrap();
    assert_eq!(
        mode.encode(&packet).unwrap(),
        [7, 0, 0, 255, 255, 255, 255, 15]
    );

    for threshold in [0, 5, 6] {
        let mode = Framing::negotiated(&[threshold]).unwrap();
        let wire = mode.encode(&packet).unwrap();
        assert_eq!(usize::from(wire[0]), wire.len() - 1);
        assert_eq!(wire[1], 6);
        let mut decoded = Vec::new();
        flate2::read::ZlibDecoder::new(&wire[2..])
            .read_to_end(&mut decoded)
            .unwrap();
        assert_eq!(decoded, raw[1..]);
        let mut stream = wire.as_slice();
        let received = mode.read(&mut stream).unwrap();
        assert_eq!(received.id(), 0);
        assert_eq!(received.number().unwrap(), -1);
        assert!(stream.is_empty());
    }
}

#[test]
fn encode_movement_preserves_body_validation_in_all_modes() {
    let valid = Outbound::Look {
        yaw: 90.0,
        pitch: -45.0,
        on_ground: true,
    };
    let invalid = Outbound::Look {
        yaw: f32::NAN,
        pitch: 0.0,
        on_ground: false,
    };
    let raw = [10, 5, 0x42, 0xb4, 0, 0, 0xc2, 0x34, 0, 0, 1];
    assert_eq!(Framing::default().encode(&valid).unwrap(), raw);
    for mode in [
        Framing::default(),
        Framing::negotiated(&[0]).unwrap(),
        Framing::negotiated(&[10]).unwrap(),
        Framing::negotiated(&[11]).unwrap(),
    ] {
        assert_eq!(mode.encode(&invalid), Err(Error::Packet));
        let wire = mode.encode(&valid).unwrap();
        let received = mode.read(&mut wire.as_slice()).unwrap();
        assert_eq!(received.id(), 5);
        assert_eq!(received.payload(), &raw[2..]);
    }
}
