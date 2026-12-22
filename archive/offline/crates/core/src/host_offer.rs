// SPDX-License-Identifier: GPL-3.0-only
//! Decode a local, untrusted v1 declaration for a compatibility check only.
//! No provider discovery, authentication or session authority lives here.

use std::fmt;

use serde::de::{IgnoredAny, SeqAccess, Visitor};
use serde::{Deserialize, Deserializer};

use crate::host::{
    Capability, Display, DryRun, Edition, Offer, Runtime, V1, Version, validate_offer,
};
use crate::named::Named;

/// Complete UTF-8 document, including whitespace and escape sequences.
pub const MAX_BYTES: usize = 64 * 1024;
const INVALID: &str = "invalid host offer";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Document {
    schema: u16,
    edition: String,
    game_version: String,
    runtime: String,
    abi: Named<Revision>,
    capabilities: Declarations,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Revision {
    major: u16,
    minor: u16,
}

impl From<Revision> for Version {
    fn from(Revision { major, minor }: Revision) -> Self {
        Self { major, minor }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Declaration {
    name: String,
    version: Named<Revision>,
}

fn capability(name: &str) -> Capability {
    match name {
        "OfflineRights" => Capability::OfflineRights,
        "NativeSession" => Capability::NativeSession,
        "WorldPersistence" => Capability::WorldPersistence,
        "ResourcePacks" => Capability::ResourcePacks,
        "TrustedActions" => Capability::TrustedActions,
        "FrameSnapshots" => Capability::FrameSnapshots,
        "SharedHud" => Capability::SharedHud,
        "Disconnect" => Capability::Disconnect,
        "WorldGraph" => Capability::WorldGraph,
        _ => Capability::Unknown,
    }
}

// Nine possible hooks plus one overflow slot so the validator can report
// TooManyCapabilities. Keep duplicates in order and ignore input size hints.
const MAX_DECLARATIONS: usize = 10;

struct Declarations {
    entries: [(Capability, Version); MAX_DECLARATIONS],
    len: usize,
}

impl<'de> Deserialize<'de> for Declarations {
    fn deserialize<D: Deserializer<'de>>(de: D) -> Result<Self, D::Error> {
        struct Hooks;
        impl<'de> Visitor<'de> for Hooks {
            type Value = Declarations;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a bounded list of capability declarations")
            }

            fn visit_seq<S: SeqAccess<'de>>(self, mut seq: S) -> Result<Declarations, S::Error> {
                let mut entries = [(Capability::Unknown, V1); MAX_DECLARATIONS];
                for (len, slot) in entries.iter_mut().enumerate() {
                    let Some(Named(declaration)) = seq.next_element::<Named<Declaration>>()? else {
                        return Ok(Declarations { entries, len });
                    };
                    *slot = (capability(&declaration.name), declaration.version.0.into());
                }
                if seq.next_element::<IgnoredAny>()?.is_some() {
                    return Err(serde::de::Error::custom(INVALID));
                }
                Ok(Declarations {
                    len: entries.len(),
                    entries,
                })
            }
        }
        de.deserialize_seq(Hooks)
    }
}

/// Malformed documents receive a fixed error without echoing the input.
/// Well-formed claims still require independent verification, even on a match.
pub fn inspect(bytes: &[u8], requested: Display) -> Result<DryRun, &'static str> {
    if bytes.len() > MAX_BYTES {
        return Err(INVALID);
    }
    let Named(doc): Named<Document> = serde_json::from_slice(bytes).map_err(|_| INVALID)?;
    if doc.schema != 1 {
        return Err(INVALID);
    }
    let offer = Offer {
        edition: match doc.edition.as_str() {
            "Java" => Edition::Java,
            _ => Edition::Other,
        },
        game_version: &doc.game_version,
        abi: doc.abi.0.into(),
        runtime: match doc.runtime.as_str() {
            "NativeRust" => Runtime::NativeRust,
            _ => Runtime::Other,
        },
        capabilities: &doc.capabilities.entries[..doc.capabilities.len],
    };
    Ok(validate_offer(&offer, requested))
}
