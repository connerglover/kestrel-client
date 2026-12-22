use kestrel_protocol::{Error, check_status};
use std::io::{self, Read, Write};

const HELLO: &[u8] = b"\x0f\x00\x2f\x09127.0.0.1\x63\xdd\x01\x01\x00";
const PING: &[u8] = b"\x09\x01\xff\xfe\xfd\xfc\xfb\xfa\xf9\xf8";
const NONCE: i64 = -283686952306184;
const VERSION: &str = r#"{"version":{"name":"1.8.9","protocol":47}}"#;

// An independent byte transcript, no live endpoints or user data.
struct Duplex<'a> {
    input: &'a [u8],
    out: Vec<u8>,
    flushes: Vec<usize>,
    step: usize,
}
impl<'a> Duplex<'a> {
    fn new(input: &'a [u8]) -> Self {
        Self {
            input,
            out: vec![],
            flushes: vec![],
            step: usize::MAX,
        }
    }
}
impl Read for Duplex<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = self.step.min(buf.len());
        self.input.read(&mut buf[..n])
    }
}
impl Write for Duplex<'_> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.out.write(&buf[..buf.len().min(self.step)])
    }
    fn flush(&mut self) -> io::Result<()> {
        self.flushes.push(self.out.len());
        Ok(())
    }
}

fn packet(text: &str) -> Vec<u8> {
    assert!(text.len() < 125);
    let mut bytes = vec![text.len() as u8 + 2, 0, text.len() as u8];
    bytes.extend(text.as_bytes());
    bytes
}

#[test]
fn exact_loopback_transcript_across_every_fragment_size() {
    let input = [packet(VERSION).as_slice(), PING, b"extra"].concat();
    for step in 1..=input.len() {
        let mut stream = Duplex::new(&input);
        stream.step = step;
        check_status(&mut stream, NONCE).unwrap();
        assert_eq!(stream.out, [HELLO, PING].concat());
        assert_eq!(stream.flushes, [HELLO.len(), HELLO.len() + PING.len()]);
        assert_eq!(stream.input, b"extra");
    }
}

#[test]
fn every_truncation_fails() {
    let input = [packet(VERSION).as_slice(), PING].concat();
    for end in 0..input.len() {
        assert!(check_status(&mut Duplex::new(&input[..end]), NONCE).is_err());
    }
}

#[test]
fn reject_lengths_state_and_malformed_strings_before_ping() {
    for (bytes, error) in [
        (&b"\0"[..], Error::FrameSize),
        (b"\xff\xff\x7f", Error::FrameSize),
        (b"\x80\x80\x80\x00", Error::VarInt),
        (b"\x05\x80\x80\x80\x80\x10", Error::VarInt),
        (PING, Error::Packet),
        (b"\x03\0\x02a", Error::StringSize),
        (b"\x04\0\x01ab", Error::StringSize),
        (b"\x03\0\x01\xff", Error::Json),
        (b"\x06\0\xff\xff\xff\xff\x0f", Error::StringSize),
    ] {
        let mut io = Duplex::new(bytes);
        assert_eq!(check_status(&mut io, NONCE), Err(error));
        assert_eq!(io.out, HELLO);
    }
}

#[test]
fn shared_protocol_does_not_establish_release() {
    for text in [
        VERSION.replace("1.8.9", "1.8.8"),
        VERSION.replace("47", "48"),
    ] {
        let input = packet(&text);
        let mut io = Duplex::new(&input);
        assert_eq!(check_status(&mut io, NONCE), Err(Error::Version));
        assert_eq!(io.out, HELLO);
    }
    for text in [
        r#"{"version":{"name":"1.8.9","protocol":47,"protocol":48}}"#,
        "{}",
        "[]",
    ] {
        assert_eq!(
            check_status(&mut Duplex::new(&packet(text)), NONCE),
            Err(Error::Json)
        );
    }
}

#[test]
fn pong_must_be_the_expected_eight_bytes() {
    for pong in [
        &b"\x01\x01"[..],
        b"\x0a\x01xxxxxxxxx",
        b"\x09\x00xxxxxxxx",
        b"\x09\x01xxxxxxxx",
    ] {
        let input = [packet(VERSION).as_slice(), pong].concat();
        let err = check_status(&mut Duplex::new(&input), NONCE).unwrap_err();
        assert_eq!(
            err,
            if pong == b"\x09\x01xxxxxxxx" {
                Error::Echo
            } else {
                Error::Packet
            }
        );
    }
}

#[test]
fn discarded_status_data_and_utf16_limits() {
    for count in [200, 32767, 32768] {
        let prefix = format!(
            r#"{{"players":{{"sample":[{{"name":"Private"}}]}},"version":{{"name":"1.8.9","protocol":47}},"description":"{}"#,
            "🔸".repeat(20)
        );
        let text = format!(
            "{prefix}{}\"}}",
            "x".repeat(count - prefix.encode_utf16().count() - 2)
        );
        let mut len = text.len();
        let mut prefix = vec![0];
        while len >= 128 {
            prefix.push(128 | (len % 128) as u8);
            len /= 128;
        }
        prefix.push(len as u8);
        let n = prefix.len() + text.len();
        let mut input = vec![(n as u8) | 128, ((n >> 7) as u8) | 128, (n >> 14) as u8];
        input.extend(prefix);
        input.extend(text.as_bytes());
        input.extend(PING);
        let mut io = Duplex::new(&input);
        assert_eq!(
            check_status(&mut io, NONCE),
            if count > 32767 {
                Err(Error::StringSize)
            } else {
                Ok(())
            }
        );
        assert!(!io.out.windows(7).any(|p| p == b"Private"));
    }
}
