//! Fabricated byte strings only. No server, identity, credentials or real keys.
use kestrel_protocol::{
    Error,
    login::{LoginStart, Reply},
};
use std::io::{self, Read};

const REQUEST: &[u8] = b"\x0c\x01\x00\x04fake\x04abcd";
const PLAYER: &str = "Player_9";

fn first(mut input: &[u8]) -> Result<Reply, Error> {
    LoginStart::new(PLAYER)?.read_response(&mut input)
}

#[test]
fn fixed_local_login_handshake_and_start() {
    let start = LoginStart::new(PLAYER).unwrap();
    assert_eq!(
        start.bytes(),
        b"\x0f\x00\x2f\x09127.0.0.1\x63\xdd\x02\x0a\x00\x08Player_9"
    );
    assert_eq!(format!("{start:?}"), "LoginStart([redacted])");
    assert!(LoginStart::new("0123456789ABCDef").is_ok());
    for name in [
        "",
        "0123456789abcdefg",
        "a@b.example",
        " abc",
        "ab-c",
        "ab\0cd",
        "李",
        "A\nB",
    ] {
        assert_eq!(LoginStart::new(name).unwrap_err(), Error::Packet);
    }
}

struct OneByte<'a>(&'a [u8]);
impl Read for OneByte<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = buf.len().min(1);
        self.0.read(&mut buf[..n])
    }
}

#[test]
fn challenge_is_opaque_and_stops_before_the_next_frame() {
    let bytes = [REQUEST, b"\x02\x03\x00"].concat();
    let mut stream = OneByte(&bytes);
    let reply = LoginStart::new(PLAYER)
        .unwrap()
        .read_response(&mut stream)
        .unwrap();
    assert_eq!(stream.0, b"\x02\x03\x00");
    let Reply::Challenge(challenge) = reply else {
        panic!("challenge expected")
    };
    assert_eq!(challenge.public_key_bytes(), b"fake");
    assert_eq!(challenge.verify_token(), b"abcd");
    assert_eq!(format!("{challenge:?}"), "Challenge([redacted])");
}

#[test]
fn bounds_apply_before_field_allocation() {
    // Full frame length is 521. Challenge contains a synthetic 512-byte blob.
    let mut bytes = vec![0x89, 4, 1, 0, 0x80, 4];
    bytes.extend([7; 512]);
    bytes.extend(b"\x04abcd");
    let Reply::Challenge(request) = first(&bytes).unwrap() else {
        panic!("challenge expected")
    };
    assert_eq!(request.public_key_bytes().len(), 512);
    bytes[0] += 1;
    bytes[4] += 1;
    bytes.insert(6, 0);
    assert_eq!(first(&bytes).unwrap_err(), Error::Packet);
    assert_eq!(first(b"\xff\xff\x7f").unwrap_err(), Error::FrameSize);
    assert_eq!(first(b"\x80\x80\x80").unwrap_err(), Error::VarInt);
}

#[test]
fn incomplete_and_malformed_challenges_fail() {
    for end in 0..REQUEST.len() {
        assert!(first(&REQUEST[..end]).is_err());
    }
    for malformed in [
        b"\x0d\x01\x01x\x04fake\x04abcd".as_slice(),
        b"\x08\x01\x00\x00\x04abcd",
        b"\x07\x01\x00\xff\xff\xff\xff\x0f",
        b"\x0b\x01\x00\x04fake\x03abc",
        b"\x0d\x01\x00\x04fake\x05abcde",
        b"\x0d\x01\x00\x04fake\x04abcdX",
        b"\x0b\x01\x00\x04fake\x04abc",
    ] {
        assert_eq!(first(malformed).unwrap_err(), Error::Packet);
    }
}

#[test]
fn disconnect_discards_user_visible_content() {
    let reply = first(b"\x0b\x00\x09\"private\"").unwrap();
    assert!(matches!(reply, Reply::Disconnected));
    assert_eq!(format!("{reply:?}"), "Disconnected");
    for malformed in [
        b"\x03\0\x01\xff".as_slice(),
        b"\x03\0\x02a",
        b"\x04\0\x01ab",
    ] {
        assert_eq!(first(malformed).unwrap_err(), Error::Packet);
    }
}

#[test]
fn disconnect_respects_utf16_length_before_discarding() {
    // Both frames fit the byte budget. The final code point adds two
    // UTF-16 units despite occupying four bytes in the UTF-8 payload.
    for (ascii, accepted) in [(32_763, true), (32_764, false)] {
        let reason = format!("\"{}🔸\"", "x".repeat(ascii));
        let mut bytes = vec![
            if accepted { 0x85 } else { 0x86 },
            0x80,
            2,
            0,
            if accepted { 0x81 } else { 0x82 },
            0x80,
            2,
        ];
        bytes.extend_from_slice(reason.as_bytes());
        if accepted {
            assert!(matches!(first(&bytes), Ok(Reply::Disconnected)));
        } else {
            assert_eq!(first(&bytes).unwrap_err(), Error::Packet);
        }
    }
}

#[test]
fn no_unauthenticated_transition_even_if_a_challenge_follows() {
    for unexpected in [b"\x03\x03\x80\x02".as_slice(), b"\x01\x02", b"\x01\x04"] {
        let bytes = [unexpected, REQUEST].concat();
        let mut stream = bytes.as_slice();
        let err = LoginStart::new(PLAYER)
            .unwrap()
            .read_response(&mut stream)
            .unwrap_err();
        assert_eq!(err, Error::Packet);
        assert_eq!(stream, REQUEST);
    }
}
