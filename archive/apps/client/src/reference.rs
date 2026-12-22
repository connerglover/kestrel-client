//! Read-only inventory of the owner-prepared development reference.
//! No terms, accounts, processes or sockets. This is never an authority
//! to connect. The owner must separately verify the running instance.
mod properties;

use crate::account::Failure;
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

impl From<Issue> for Failure {
    fn from(_: Issue) -> Self {
        Self::Denied
    }
}

const ROOT: &str = "out/local-189/server";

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
    inspect_files(Path::new(ROOT), &SERVER, &LOGGING, || Ok(()))
}

pub(crate) fn inspect_while(check: impl FnMut() -> Result<(), Failure>) -> Result<(), Failure> {
    inspect_files(Path::new(ROOT), &SERVER, &LOGGING, check)
}

fn inspect_files<E: From<Issue>>(
    root: &Path,
    server: &Pin,
    logging: &Pin,
    mut check: impl FnMut() -> Result<(), E>,
) -> Result<(), E> {
    // A cancellation or timeout during a bounded step supersedes its result.
    check()?;
    let dir = selected_directory(root);
    check()?;
    let dir = dir.map_err(|_| Issue::Directory)?;
    let mut after = |result: Result<(), Issue>| {
        check()?;
        result.map_err(E::from)
    };
    after(server.verify(&dir))?;
    after(logging.verify(&dir))?;
    after(verify_settings(&dir))
}

fn verify_settings(dir: &Path) -> Result<(), Issue> {
    let settings = Zeroizing::new(
        read_selected_file(&dir.join("server.properties"), properties::MAX_BYTES)
            .map_err(|_| Issue::Properties)?,
    );
    properties::validate(&settings)
}

#[cfg(test)]
mod tests {
    use super::*;
    use Failure::{Cancelled, Denied, Timeout};
    use std::fs;

    const EXPECTED: &str = "server-ip=127.0.0.1\nserver-port=25565\nonline-mode=true\n\
        enable-rcon=false\nenable-query=false\nsnooper-enabled=false\n\
        level-name=kestrel-reference\nresource-pack=\n";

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
        let check =
            || inspect_files::<Issue>(&root, &fixture(&SERVER), &fixture(&LOGGING), || Ok(()));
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
        fs::write(&config, EXPECTED).unwrap();
        assert_eq!(check(), Ok(()));
        assert_eq!(fs::read_to_string(config).unwrap(), EXPECTED);
        assert_eq!(fs::read_dir(&root).unwrap().count(), 3);
    }

    #[test]
    fn launch_checks_before_and_after_each_bounded_step() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("server");
        let run = |stop, failure| {
            let mut calls = 0;
            let result = inspect_files(&root, &fixture(&SERVER), &fixture(&LOGGING), || {
                calls += 1;
                if calls == stop { Err(failure) } else { Ok(()) }
            });
            (result, calls)
        };
        assert_eq!(run(1, Cancelled), (Err(Cancelled), 1));
        assert_eq!(run(2, Timeout), (Err(Timeout), 2));
        fs::create_dir(&root).unwrap();
        for (step, pin) in [(3, &SERVER), (4, &LOGGING)] {
            assert_eq!(run(0, Cancelled), (Err(Denied), step));
            assert_eq!(run(step, Cancelled), (Err(Cancelled), step));
            fs::write(root.join(pin.filename), "abc").unwrap();
        }
        assert_eq!(run(0, Cancelled), (Err(Denied), 5));
        fs::write(root.join("server.properties"), EXPECTED).unwrap();
        assert_eq!(run(5, Timeout), (Err(Timeout), 5));
        assert_eq!(run(0, Cancelled), (Ok(()), 5));
    }
}
