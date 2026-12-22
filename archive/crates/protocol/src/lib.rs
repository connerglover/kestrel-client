//! Trusted Java Edition 1.8.9 wire boundary. No sockets, accounts or plugin API.
//! Sources and session prerequisites are in docs/design.md#first-local-session.
#![forbid(unsafe_code)]

use serde::Deserialize;
use std::io::{Read, Write};

pub mod abilities;
pub mod actor;
pub mod admission;
pub mod changes;
pub mod column;
pub mod entity;
pub mod framing;
pub mod inventory;
pub mod login;
pub mod metadata;
pub mod outbound;
mod pack;
pub mod pose;
pub mod stream;
pub mod time;
pub mod vitals;
pub mod weather;

pub const PROTOCOL: i32 = 47;
const SERVER: &[u8] = b"127.0.0.1";
const PORT: u16 = 25565;
const MAX_STRING: usize = 32_767;
const MAX_STATUS: usize = 5 + 5 + 4 * MAX_STRING;

#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    Io(std::io::ErrorKind),
    VarInt,
    FrameSize,
    Compression,
    Packet,
    StringSize,
    Json,
    Version,
    Echo,
}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Self::Io(e.kind())
    }
}

type Result<T> = std::result::Result<T, Error>;

// The third length byte has no continuation bit. The fifth byte of an
// ordinary 32-bit VarInt carries only four payload bits, including the sign.
fn integer(input: &mut impl Read, width: usize) -> Result<i32> {
    let mut value = 0u32;
    for i in 0..width {
        let mut b = [0];
        input.read_exact(&mut b)?;
        if i == 4 && b[0] > 15 {
            return Err(Error::VarInt);
        }
        value |= u32::from(b[0] & 127) << (7 * i);
        if b[0] < 128 {
            return Ok(value as i32);
        }
    }
    Err(Error::VarInt)
}

fn put(out: &mut Vec<u8>, value: i32) {
    let mut n = value as u32;
    while n >= 128 {
        out.push((n as u8) | 128);
        n >>= 7;
    }
    out.push(n as u8);
}

// Read exactly one frame even if a transport hands us multiple packets at
// once. The next packet may have different compression or encryption rules.
fn frame(input: &mut impl Read, limit: usize) -> Result<Vec<u8>> {
    let n = integer(input, 3)? as usize;
    if n == 0 || n > limit {
        return Err(Error::FrameSize);
    }
    let mut bytes = vec![0; n];
    input.read_exact(&mut bytes)?;
    Ok(bytes)
}

fn send(out: &mut impl Write, payload: &[u8]) -> Result<()> {
    if payload.is_empty() || payload.len() > 0x1f_ffff {
        return Err(Error::FrameSize);
    }
    let mut header = Vec::with_capacity(3);
    put(&mut header, payload.len() as i32);
    out.write_all(&header)?;
    out.write_all(payload)?;
    Ok(())
}

// Derived structs accept positional arrays as well as maps. Require objects
// while still letting Serde reject duplicate fields and skip unrelated data.
fn object<'de, T: Deserialize<'de>, D: serde::Deserializer<'de>>(
    input: D,
) -> std::result::Result<T, D::Error> {
    use serde::de::{MapAccess, Visitor, value::MapAccessDeserializer};
    use std::marker::PhantomData;

    struct Object<T>(PhantomData<T>);
    impl<'de, T: Deserialize<'de>> Visitor<'de> for Object<T> {
        type Value = T;

        fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str("a JSON object")
        }

        fn visit_map<M: MapAccess<'de>>(self, map: M) -> std::result::Result<T, M::Error> {
            T::deserialize(MapAccessDeserializer::new(map))
        }
    }
    input.deserialize_map(Object(PhantomData))
}

// Discard server text, favicon, player samples and identifiers during parsing.
#[derive(Deserialize)]
struct Response {
    #[serde(deserialize_with = "object")]
    version: Version,
}
#[derive(Deserialize)]
struct Version {
    name: String,
    protocol: i32,
}

fn status(mut body: &[u8]) -> Result<()> {
    if integer(&mut body, 5)? != 0 {
        return Err(Error::Packet);
    }
    let n = integer(&mut body, 5)?;
    if n <= 0 || n as usize != body.len() || body.len() > 4 * MAX_STRING {
        return Err(Error::StringSize);
    }
    let text = std::str::from_utf8(body).map_err(|_| Error::Json)?;
    if text.encode_utf16().count() > MAX_STRING {
        return Err(Error::StringSize);
    }
    let mut json = serde_json::Deserializer::from_str(text);
    let reply: Response = object(&mut json).map_err(|_| Error::Json)?;
    json.end().map_err(|_| Error::Json)?;
    if reply.version.protocol != PROTOCOL || reply.version.name != "1.8.9" {
        return Err(Error::Version);
    }
    Ok(())
}

fn handshake(stream: &mut impl Write, next: i32) -> Result<()> {
    let mut handshake = vec![0];
    put(&mut handshake, PROTOCOL);
    put(&mut handshake, SERVER.len() as i32);
    handshake.extend_from_slice(SERVER);
    handshake.extend_from_slice(&PORT.to_be_bytes());
    put(&mut handshake, next);
    send(stream, &handshake)
}

/// Perform only the local reference status exchange on a fresh, authorized
/// stream. The supervisor must impose a whole-exchange deadline and close on
/// return. A matching advertisement and nonce do not establish identity,
/// entitlement, login or play. Never reuse this stream for a login.
pub fn check_status(stream: &mut (impl Read + Write), nonce: i64) -> Result<()> {
    handshake(stream, 1)?;
    send(stream, &[0])?;
    stream.flush()?;
    status(&frame(stream, MAX_STATUS)?)?;

    let mut ping = vec![1];
    ping.extend_from_slice(&nonce.to_be_bytes());
    send(stream, &ping)?;
    stream.flush()?;
    let bytes = frame(stream, 5 + 8)?;
    let mut pong = bytes.as_slice();
    if integer(&mut pong, 5)? != 1 || pong.len() != 8 {
        return Err(Error::Packet);
    }
    if pong != nonce.to_be_bytes() {
        return Err(Error::Echo);
    }
    Ok(())
}

#[test]
fn status_requires_named_fields_at_both_levels() {
    for text in [
        r#"[{"name":"1.8.9","protocol":47}]"#,
        r#"{"version":["1.8.9",47]}"#,
        r#"[["1.8.9",47]]"#,
        r#"{"version":{"name":"1.8.9","protocol":47}} []"#,
    ] {
        let mut body = vec![0];
        put(&mut body, text.len() as i32);
        body.extend_from_slice(text.as_bytes());
        assert_eq!(status(&body), Err(Error::Json), "{text}");
    }
}
