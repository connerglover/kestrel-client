//! Synthetic decrypted login transcripts. No transport or account.
use flate2::{Compression, write::ZlibEncoder};
use kestrel_protocol::{
    Error,
    admission::{ExpectedProfile, Reply},
    framing::Framing,
};
use std::io::Write;

const UUID: [u8; 16] = 0x00112233_4455_4677_8899_aabbccddeeff_u128.to_be_bytes();
const NAME: &str = "Test_123";
const SUCCESS: &[u8] = b"\x02\x2400112233-4455-4677-8899-aabbccddeeff\x08Test_123";
const AFTER: &[u8] = &[3, 0, 42, 17];

fn frame(body: &[u8]) -> Vec<u8> {
    assert!(body.len() < 128);
    [&[body.len() as u8][..], body].concat()
}

fn read(input: &mut &[u8]) -> Result<Reply, Error> {
    ExpectedProfile::new(UUID, NAME).unwrap().read_reply(input)
}

#[test]
fn exact_match_consumes_only_login() {
    let data = [frame(SUCCESS).as_slice(), &[2, 42, 17]].concat();
    let mut input = data.as_slice();
    assert_eq!(
        read(&mut input),
        Ok(Reply::ProfileMatched(Framing::default()))
    );
    assert_eq!(input, [2, 42, 17]);
}

#[test]
fn threshold_switch_applies_before_success_and_survives_it() {
    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::fast());
    encoder.write_all(SUCCESS).unwrap();
    let compressed = encoder.finish().unwrap();
    for (threshold, body) in [
        (
            SUCCESS.len() as u8,
            [&[SUCCESS.len() as u8][..], &compressed].concat(),
        ),
        (SUCCESS.len() as u8 + 1, [&[0][..], SUCCESS].concat()),
    ] {
        let data = [&[2, 3, threshold][..], &frame(&body), AFTER].concat();
        for end in 0..data.len() - AFTER.len() {
            assert!(read(&mut &data[..end]).is_err());
        }
        let mut input = data.as_slice();
        let Reply::ProfileMatched(framing) = read(&mut input).unwrap() else {
            panic!()
        };
        assert_eq!(framing, Framing::negotiated(&[threshold]).unwrap());
        assert_eq!(input, AFTER);
        let packet = framing.read(&mut input).unwrap();
        assert_eq!((packet.id(), packet.number()), (42, Ok(17)));
        assert!(input.is_empty());
    }
}

#[test]
fn expected_profile_rejects_invalid_identity_before_reading() {
    assert!(ExpectedProfile::new([0; 16], NAME).is_err());
    for invalid in ["", "a-b", "é", "a b", "12345678901234567"] {
        assert!(ExpectedProfile::new(UUID, invalid).is_err());
    }
    assert!(ExpectedProfile::new(UUID, "1234567890123456").is_ok());
}

#[test]
fn wrong_identity_lengths_encoding_and_suffix_are_terminal() {
    let mut invalid = vec![[SUCCESS, &[0]].concat()];
    for (index, replacement) in [
        (1, 35),
        (2, b'1'),
        (10, b'_'),
        (26, b'A'),
        (38, 9),
        (39, b't'),
        (40, 255),
    ] {
        let mut body = SUCCESS.to_vec();
        body[index] = replacement;
        invalid.push(body);
    }
    for end in 1..SUCCESS.len() {
        invalid.push(SUCCESS[..end].to_vec());
    }
    for body in invalid {
        let data = [frame(&body), frame(SUCCESS)].concat();
        let mut input = data.as_slice();
        assert!(read(&mut input).is_err());
        assert_eq!(input, frame(SUCCESS));
    }
}

#[test]
fn disconnect_discards_reason_and_stops_even_after_compression() {
    for wire in [
        &[4, 0, 2, b'{', b'}'][..],
        &[2, 3, 16, 5, 0, 0, 2, b'{', b'}'],
    ] {
        let data = [wire, AFTER].concat();
        let mut input = data.as_slice();
        assert_eq!(read(&mut input), Ok(Reply::Disconnected));
        assert_eq!(input, AFTER);
    }
}

#[test]
fn reject_unexpected_or_malformed_replies_without_fallthrough() {
    for wire in [
        &[1, 1][..],
        &[1, 99],
        &[3, 0, 1, 255],
        &[4, 0, 1, b'x', 1],
        &[3, 3, 8, 9],
        &[2, 3, 16, 3, 0, 3, 8],
        &[2, 3, 0, 2, 0, 2],
        &[2, 3, 1, 3, 1, 2, 3],
    ] {
        let data = [wire, AFTER].concat();
        let mut input = data.as_slice();
        assert!(read(&mut input).is_err());
        assert_eq!(input, AFTER);
    }
}

#[test]
fn disabling_compression_still_consumes_the_single_transition() {
    let disable = &[6, 3, 255, 255, 255, 255, 15][..];
    let success = frame(SUCCESS);
    let data = [disable, &success].concat();
    assert_eq!(
        read(&mut data.as_slice()),
        Ok(Reply::ProfileMatched(Framing::default()))
    );

    let data = [disable, disable, &success].concat();
    let mut input = data.as_slice();
    assert_eq!(read(&mut input), Err(Error::Packet));
    assert_eq!(input, success);
}
