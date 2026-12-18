//! Read-only inventory of the owner-prepared development reference.
//! No terms, accounts, processes or sockets. This is never an authority
//! to connect. The owner must separately verify the running instance.
mod properties;

use kestrel_store::{read_selected_file, selected_directory};
use sha2::{Digest, Sha256};
use std::{fmt::Write, path::Path};
use zeroize::Zeroizing;

/// Report only the affected check. Never include contents of a properties
/// file, which may contain private server settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Issue {
    Directory,
    Server,
    Logging,
    Properties,
    Configuration,
}

struct Pin {
    filename: &'static str,
    bytes: usize,
    sha256: &'static str,
    issue: Issue,
}

// See docs/research.md and the stock download measurements in docs/matrix.md.
const SERVER: Pin = Pin {
    filename: "server.jar",
    bytes: 8_320_755,
    sha256: "c18e4245073aaff580eb7359902f0251436568b1647a9e443a924cdb73fa8312",
    issue: Issue::Server,
};
const LOGGING: Pin = Pin {
    filename: "log4j2_17-111.xml",
    bytes: 1_219,
    sha256: "c04eb15a3b6b0cc5642a439793c295172491a86da34c176403752fac61bafd72",
    issue: Issue::Logging,
};

impl Pin {
    fn verify(&self, dir: &Path) -> Result<(), Issue> {
        let data =
            read_selected_file(&dir.join(self.filename), self.bytes).map_err(|_| self.issue)?;
        let mut hash = String::with_capacity(64);
        for byte in Sha256::digest(&data) {
            write!(&mut hash, "{byte:02x}").expect("formatting into a String");
        }
        if data.len() != self.bytes || hash != self.sha256 {
            return Err(self.issue);
        }
        Ok(())
    }
}

/// Run from the repository root, with the reference tree stable and under
/// the owner's control. This snapshot cannot attest to a later process.
pub fn inspect() -> Result<(), Issue> {
    inspect_files(Path::new("out/local-189/server"), &SERVER, &LOGGING)
}

fn inspect_files(root: &Path, server: &Pin, logging: &Pin) -> Result<(), Issue> {
    let dir = selected_directory(root).map_err(|_| Issue::Directory)?;
    server.verify(&dir)?;
    logging.verify(&dir)?;
    let settings = Zeroizing::new(
        read_selected_file(&dir.join("server.properties"), properties::MAX_BYTES)
            .map_err(|_| Issue::Properties)?,
    );
    properties::validate(&settings)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn fixture(pin: &Pin) -> Pin {
        Pin {
            bytes: 3,
            sha256: "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
            ..*pin
        }
    }

    #[test]
    fn reject_missing_truncated_changed_or_oversize_reference() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("server");
        let check = || inspect_files(&root, &fixture(&SERVER), &fixture(&LOGGING));
        assert_eq!(check(), Err(Issue::Directory));
        assert!(!root.exists());
        fs::create_dir(&root).unwrap();
        for pin in [&SERVER, &LOGGING] {
            assert_eq!(check(), Err(pin.issue));
            let path = root.join(pin.filename);
            for bad in ["ab", "abcd", "abd"] {
                fs::write(&path, bad).unwrap();
                assert_eq!(check(), Err(pin.issue));
            }
            fs::write(path, "abc").unwrap();
        }
        assert_eq!(check(), Err(Issue::Properties));
        let config = root.join("server.properties");
        fs::write(&config, vec![b' '; 65537]).unwrap();
        assert_eq!(check(), Err(Issue::Properties));
        fs::write(&config, "online-mode=false").unwrap();
        assert_eq!(check(), Err(Issue::Configuration));
        let expected = "server-ip=127.0.0.1\nserver-port=25565\nonline-mode=true\nenable-rcon=false\nenable-query=false\nsnooper-enabled=false\nlevel-name=kestrel-reference\nresource-pack=\n";
        fs::write(&config, expected).unwrap();
        assert_eq!(check(), Ok(()));
        assert_eq!(fs::read_to_string(config).unwrap(), expected);
        assert_eq!(fs::read_dir(&root).unwrap().count(), 3);
    }
}
