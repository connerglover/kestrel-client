//! Trusted identities for the removable display guests shipped with this build.
//! The distribution manifest is only an inventory. It cannot add a filename,
//! change a digest or confer a capability.

use crate::{Capability, MAX_MODULE_BYTES, package};
use kestrel_store::{Error, read_selected_file, write_new_file};
use serde::Serialize;
use std::{io::ErrorKind, path::Path};

#[derive(Serialize)]
pub struct Guest {
    pub id: &'static str,
    version: &'static str,
    file: &'static str,
    sha256: &'static str,
    #[serde(skip)]
    pub capability: Capability,
}

/// Studio's display order. Changing a pin requires reviewing the new binary.
pub static GUESTS: [Guest; 2] = [
    Guest {
        id: "fps",
        version: env!("CARGO_PKG_VERSION"),
        file: "fps.wasm",
        sha256: "7f045fce07b6d1f87050f75f3ee40a7910fa6d1b0e859ada095543222f20f7ea",
        capability: Capability::Fps,
    },
    Guest {
        id: "keystrokes",
        version: env!("CARGO_PKG_VERSION"),
        file: "keystrokes.wasm",
        sha256: "efac56f8de7cd35d63f5f7fd8324bae9ccf7689fc8eba3380dd76a39f33fba69",
        capability: Capability::Keys,
    },
];

/// Canonical offline inventory, generated without touching the filesystem.
pub fn manifest() -> String {
    serde_json::json!({"format": 1, "guests": GUESTS}).to_string()
}

pub(crate) fn matches(bytes: &[u8]) -> bool {
    bytes
        .strip_suffix(b"\r\n")
        .or_else(|| bytes.strip_suffix(b"\n"))
        .unwrap_or(bytes)
        == manifest().as_bytes()
}

impl Guest {
    /// Return the same bytes we verified. No Wasm instantiation or execution.
    pub fn read_verified(&self, plugins: &Path) -> Result<Vec<u8>, Error> {
        let bytes = read_selected_file(&plugins.join(self.file), MAX_MODULE_BYTES)?;
        if package::sha256_hex(&bytes) != self.sha256 {
            return Err(Error::Invalid("Guest SHA-256 does not match this build."));
        }
        Ok(bytes)
    }

    /// Restore only the requested file between explicit, stable local directories.
    /// No discovery, persistent source registration, profile edits or activation.
    pub fn restore(&self, distribution: &Path, plugins: &Path) -> Result<(), Error> {
        if distribution.as_os_str().is_empty() || plugins.as_os_str().is_empty() {
            return Err(Error::Invalid(
                "Select both the original distribution and the destination.",
            ));
        }
        let source =
            read_selected_file(&distribution.join("official.json"), 4096).map_err(|error| {
                match error {
                    Error::Io(e) if e.kind() == ErrorKind::NotFound => {
                        Error::Invalid("The selected distribution is missing official.json.")
                    }
                    other => other,
                }
            })?;
        // Compare the exact inventory exported by this CLI, allowing a final
        // line ending. Never interpret paths or declarations from the source.
        if !matches(&source) {
            return Err(Error::Invalid(
                "Distribution manifest does not match this build.",
            ));
        }
        let bytes =
            self.read_verified(&distribution.join("plugins"))
                .map_err(|error| match error {
                    Error::Io(e) if e.kind() == ErrorKind::NotFound => {
                        Error::Invalid("The selected guest is missing from the distribution.")
                    }
                    other => other,
                })?;
        write_new_file(&plugins.join(self.file), &bytes).map_err(|error| match error {
            Error::Io(e) if e.kind() == ErrorKind::AlreadyExists => {
                Error::Invalid("The destination file already exists. Nothing was replaced.")
            }
            Error::Io(e) if e.kind() == ErrorKind::NotFound => {
                Error::Invalid("Select an existing plugins directory.")
            }
            other => other,
        })
    }
}
