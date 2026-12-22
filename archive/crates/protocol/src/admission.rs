//! Protocol 47 clientbound login replies on an already decrypted stream.
//! Layout: <https://raw.githubusercontent.com/PrismarineJS/minecraft-data/master/data/pc/1.8/proto.yml>
//! The trusted session service must independently establish entitlement, complete
//! the authenticated session join and handle encryption before live use.

use crate::{Error, Result, framing::Framing, integer, login};
use std::io::Read;

/// Only a wire comparison target. Keep identity out of diagnostics.
pub struct ExpectedProfile<'a> {
    uuid: [u8; 16],
    name: &'a str,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Reply {
    Disconnected,
    /// A matching Login Success packet and the framing for subsequent packets.
    /// This grants no authority and does not establish a successful game join.
    ProfileMatched(Framing),
}

impl<'a> ExpectedProfile<'a> {
    /// UUID bytes in network order, paired with the selected name in its original case.
    pub fn new(uuid: [u8; 16], name: &'a str) -> Result<Self> {
        login::LoginStart::new(name)?;
        if uuid == [0; 16] {
            return Err(Error::Packet);
        }
        Ok(Self { uuid, name })
    }

    /// Consume the comparison on every outcome. The session owner must impose
    /// a deadline and close the stream on any error or disconnect.
    pub fn read_reply(self, input: &mut impl Read) -> Result<Reply> {
        let mut framing = Framing::default();
        let mut packet = framing.read(input)?;
        if packet.id() == 3 {
            framing = Framing::negotiated(packet.payload())?;
            packet = framing.read(input)?;
        }
        match packet.id() {
            0 => {
                login::disconnect(packet.payload())?;
                Ok(Reply::Disconnected)
            }
            2 => {
                let mut payload = packet.payload();
                // Require the stock lowercase, hyphenated UUID representation.
                let hex = format!("{:032x}", u128::from_be_bytes(self.uuid));
                let uuid = format!(
                    "{}-{}-{}-{}-{}",
                    &hex[..8],
                    &hex[8..12],
                    &hex[12..16],
                    &hex[16..20],
                    &hex[20..]
                );
                check_field(&mut payload, &uuid)?;
                check_field(&mut payload, self.name)?;
                if !payload.is_empty() {
                    return Err(Error::Packet);
                }
                Ok(Reply::ProfileMatched(framing))
            }
            // Includes a repeated challenge or a second compression change.
            _ => Err(Error::Packet),
        }
    }
}

// Compare against trusted fixed bounds without allocating from wire lengths.
fn check_field(input: &mut &[u8], expected: &str) -> Result<()> {
    if integer(input, 5)? != expected.len() as i32 {
        return Err(Error::Packet);
    }
    *input = input
        .strip_prefix(expected.as_bytes())
        .ok_or(Error::Packet)?;
    Ok(())
}
