//! Protocol 47, first unencrypted login exchange with the stock reference.
//! Wire layout: <https://raw.githubusercontent.com/PrismarineJS/minecraft-data/master/data/pc/1.8/proto.yml>
//! Stock challenge constraints: <https://c4k3.github.io/wiki.vg/Protocol_Encryption.html>
//! and <https://c4k3.github.io/wiki.vg/Protocol.html#Encryption_Request>.

use crate::{Error, MAX_STRING, Result, frame, handshake, integer, put, send};
use std::{fmt, io::Read};

// Bound opaque SPKI bytes independently of the larger disconnect text limit.
// Key format, algorithm and strength require validation by the session service.
const MAX_KEY_BYTES: usize = 512;
const MAX_REPLY: usize = 5 + 5 + MAX_STRING * 4;

/// A fresh handshake followed by Login Start. Only the trusted supervisor can
/// authorize writing these bytes to a new connection for the selected profile.
pub struct LoginStart(Vec<u8>);

impl fmt::Debug for LoginStart {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("LoginStart([redacted])")
    }
}

impl LoginStart {
    /// Validate the wire representation only. The supervisor must obtain the
    /// in-game name from a verified profile before any real login attempt.
    pub fn new(player_name: &str) -> Result<Self> {
        if !(1..=16).contains(&player_name.len())
            || !player_name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_')
        {
            return Err(Error::Packet);
        }
        let mut bytes = Vec::with_capacity(35);
        handshake(&mut bytes, 2)?;
        let mut start = vec![0];
        put(&mut start, player_name.len() as i32);
        start.extend_from_slice(player_name.as_bytes());
        send(&mut bytes, &start)?;
        Ok(Self(bytes))
    }

    pub fn bytes(&self) -> &[u8] {
        &self.0
    }

    /// Consume the initial state on every outcome, reading at most one frame.
    /// Close the transport on any error or disconnect. There is no transition
    /// to authenticated state from this parser.
    pub fn read_response(self, input: &mut impl Read) -> Result<Reply> {
        let bytes = frame(input, MAX_REPLY)?;
        let mut rest = bytes.as_slice();
        match integer(&mut rest, 5)? {
            0 => {
                // Never interpret, retain or echo a server-provided reason.
                disconnect(rest)?;
                Ok(Reply::Disconnected)
            }
            1 => {
                // For this stock 1.8.9 target, require an empty server ID.
                field(&mut rest, 0..=0)?;
                let public_key = field(&mut rest, 1..=MAX_KEY_BYTES)?;
                let verify_token = field(&mut rest, 4..=4)?
                    .try_into()
                    .map_err(|_| Error::Packet)?;
                if !rest.is_empty() {
                    return Err(Error::Packet);
                }
                Ok(Reply::Challenge(Challenge {
                    public_key: public_key.into(),
                    verify_token,
                }))
            }
            // Includes premature success and compression negotiation.
            _ => Err(Error::Packet),
        }
    }
}

/// Both login and play use a bounded string. Never act on links or retain chat.
pub fn disconnect(mut rest: &[u8]) -> Result<()> {
    let reason = field(&mut rest, 1..=MAX_STRING * 4)?;
    let text = std::str::from_utf8(reason).map_err(|_| Error::Packet)?;
    if !rest.is_empty() || text.encode_utf16().count() > MAX_STRING {
        return Err(Error::Packet);
    }
    Ok(())
}

fn field<'a>(input: &mut &'a [u8], allowed: std::ops::RangeInclusive<usize>) -> Result<&'a [u8]> {
    let n = usize::try_from(integer(input, 5)?).map_err(|_| Error::Packet)?;
    if !allowed.contains(&n) {
        return Err(Error::Packet);
    }
    input.split_off(..n).ok_or(Error::Packet)
}

#[derive(Debug)]
pub enum Reply {
    Disconnected,
    Challenge(Challenge),
}

/// Untrusted fields from the first response. No session has been established.
pub struct Challenge {
    public_key: Box<[u8]>,
    verify_token: [u8; 4],
}

impl Challenge {
    pub fn public_key_bytes(&self) -> &[u8] {
        &self.public_key
    }

    pub fn verify_token(&self) -> &[u8; 4] {
        &self.verify_token
    }
}

impl fmt::Debug for Challenge {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Challenge([redacted])")
    }
}
