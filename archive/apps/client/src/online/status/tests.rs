use super::exchange;
use crate::{
    Error,
    online::{LOCAL, LocalStream},
};
use std::{
    io::{self, Cursor, Read, Write},
    net::SocketAddr,
    time::{Duration, Instant},
};

const NONCE: i64 = 0x0102_0304_0506_0708;
const BUDGET: Duration = Duration::from_secs(5);
const REQUEST: &[u8] = b"\x0f\x00\x2f\x09127.0.0.1\x63\xdd\x01\x01\x00";

#[derive(Default)]
struct Trace {
    sent: Vec<u8>,
    dropped: bool,
}

struct Peer<'a> {
    address: SocketAddr,
    trace: &'a mut Trace,
    replies: Result<Cursor<Vec<u8>>, io::ErrorKind>,
    limit: Duration,
    armed: bool,
}

impl Peer<'_> {
    fn transfer(&mut self) {
        assert!(
            std::mem::take(&mut self.armed),
            "missing per-transfer limit"
        );
    }
}

impl Read for Peer<'_> {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        self.transfer();
        let n = out.len().min(3);
        match &mut self.replies {
            Ok(bytes) => bytes.read(&mut out[..n]),
            Err(kind) => Err((*kind).into()),
        }
    }
}

impl Write for Peer<'_> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.transfer();
        self.trace.sent.write(&bytes[..bytes.len().min(3)])
    }
    fn flush(&mut self) -> io::Result<()> {
        self.transfer();
        Ok(())
    }
}

impl LocalStream for Peer<'_> {
    fn peer(&self) -> io::Result<SocketAddr> {
        Ok(self.address)
    }
    fn set_limit(&mut self, remaining: Duration) -> io::Result<()> {
        assert!(!remaining.is_zero() && remaining <= self.limit);
        self.limit = remaining;
        self.armed = true;
        Ok(())
    }
    fn start_play(&mut self) -> io::Result<()> {
        panic!("status connection entered play")
    }
}

impl Drop for Peer<'_> {
    fn drop(&mut self) {
        self.trace.dropped = true;
    }
}

fn run(
    address: SocketAddr,
    echo: Result<i64, io::ErrorKind>,
    budget: Duration,
) -> (Result<(), Error>, Vec<u8>) {
    let version = br#"{"version":{"name":"1.8.9","protocol":47}}"#;
    let mut reply = vec![version.len() as u8 + 2, 0, version.len() as u8];
    reply.extend(version);
    reply.extend([9, 1]);
    let replies = echo.map(|nonce| {
        reply.extend(nonce.to_be_bytes());
        Cursor::new(reply)
    });
    let mut trace = Trace::default();
    let peer = Peer {
        address,
        trace: &mut trace,
        replies,
        limit: budget,
        armed: false,
    };
    let result = exchange(peer, NONCE, Instant::now() + budget);
    assert!(trace.dropped);
    (result, trace.sent)
}

#[test]
fn status_only_reapplies_limits_through_fragmented_io() {
    let (result, sent) = run(LOCAL, Ok(NONCE), BUDGET);
    assert_eq!(result, Ok(()));
    assert_eq!(
        sent,
        [REQUEST, b"\x09\x01\x01\x02\x03\x04\x05\x06\x07\x08"].concat()
    );
}

#[test]
fn wrong_echo_closes_the_status_stream() {
    let (result, _) = run(LOCAL, Ok(NONCE + 1), BUDGET);
    assert_eq!(result, Err(Error::Wire(kestrel_protocol::Error::Echo)));
}

#[test]
fn wrong_peer_or_expired_deadline_writes_nothing() {
    let mut other = LOCAL;
    other.set_port(25566);
    assert_eq!(
        run(other, Ok(NONCE), BUDGET),
        (Err(Error::Authorization), vec![])
    );
    assert_eq!(
        run(LOCAL, Ok(NONCE), Duration::ZERO),
        (Err(Error::Timeout), vec![])
    );
}

#[test]
fn blocking_read_timeout_stops_before_ping() {
    for kind in [io::ErrorKind::TimedOut, io::ErrorKind::WouldBlock] {
        let (result, sent) = run(LOCAL, Err(kind), BUDGET);
        assert_eq!(result, Err(Error::Timeout));
        assert_eq!(sent, REQUEST);
    }
}
