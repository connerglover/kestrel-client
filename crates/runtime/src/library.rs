//! Local, user-selected storage for inert FPS plugin packages. The directory
//! is a trusted, stable location. The only managed names are derived from
//! full package hashes. No profile, grant, active worker or publisher trust
//! is created here. Multiple versions can coexist for manual rollback.
use crate::{
    Capability, admission,
    package::{self, MAX_PACKAGE_BYTES, Metadata},
};
use kestrel_store::{read_selected_file, selected_directory, write_new_file};
use std::{
    error::Error,
    fs,
    path::{Path, PathBuf},
};

const MAX_ENTRIES: usize = 4096;
const MAX_PACKAGES: usize = 256;
// Allow recovery of damaged files larger than a valid package.
const RECOVERY_LIMIT: usize = 2 * 1024 * 1024;
type Result<T> = std::result::Result<T, Box<dyn Error>>;

pub struct Library(PathBuf);

pub enum State {
    /// Self-declared metadata. No Wasm compilation or execution during listing.
    Inspected(Metadata),
    Damaged {
        current: String,
    },
    Unsupported,
    Unreadable,
}

pub struct Entry {
    pub digest: String,
    pub state: State,
}

fn normalized(pin: &str) -> Result<String> {
    if pin.len() != 64 || !pin.bytes().all(|c| c.is_ascii_hexdigit()) {
        return Err("Expected 64 hexadecimal digits for a package SHA-256.".into());
    }
    Ok(pin.to_ascii_lowercase())
}

fn filename(digest: &str) -> String {
    format!("kestrel-{digest}.kplugin")
}

impl Library {
    pub fn open(directory: &Path) -> Result<Self> {
        Ok(Self(selected_directory(directory)?))
    }

    // Enumerate names only in the directory explicitly selected by the user.
    // Do not walk subdirectories or follow a package-supplied path.
    fn digests(&self, reserve: usize) -> Result<Vec<String>> {
        let mut pins = Vec::new();
        let entries =
            fs::read_dir(selected_directory(&self.0)?).map_err(kestrel_store::Error::from)?;
        for (i, item) in entries.enumerate() {
            if i >= MAX_ENTRIES - reserve {
                return Err("Choose a library with at most 4096 entries.".into());
            }
            let name = item.map_err(kestrel_store::Error::from)?.file_name();
            if let Some(pin) = name
                .to_str()
                .and_then(|n| n.strip_prefix("kestrel-"))
                .and_then(|n| n.strip_suffix(".kplugin"))
                && let Ok(canonical) = normalized(pin)
                && canonical == pin
            {
                if pins.len() == MAX_PACKAGES - reserve {
                    return Err("Choose a library with at most 256 managed packages.".into());
                }
                pins.push(canonical);
            }
        }
        pins.sort_unstable();
        Ok(pins)
    }

    /// Check one precompiled package and publish the exact reviewed bytes
    /// under a new name. No start function or update can run on this path.
    pub fn install(&self, file: &Path, approved: &str) -> Result<String> {
        if !file
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("kplugin"))
        {
            return Err("Select a .kplugin file.".into());
        }
        let bytes = read_selected_file(file, MAX_PACKAGE_BYTES)?;
        self.install_bytes(&bytes, approved)
    }

    pub(crate) fn install_bytes(&self, bytes: &[u8], approved: &str) -> Result<String> {
        let digest = normalized(approved)?;
        self.digests(1)?;
        if package::sha256_hex(bytes) != digest {
            return Err("The selected file differs from the reviewed SHA-256.".into());
        }
        let checked = package::inspect(bytes)?;
        admission::compile(checked.module(), Capability::Fps)?;
        let name = filename(&digest);
        write_new_file(&self.0.join(&name), bytes)?;
        Ok(name)
    }

    /// Locate a single selected version. The caller must verify the digest
    /// of the bytes it actually loads before granting any session permission.
    pub fn package_path(&self, installed: &str) -> Result<PathBuf> {
        let digest = normalized(installed)?;
        if !self.digests(0)?.contains(&digest) {
            return Err("That package is absent from this library.".into());
        }
        Ok(self.0.join(filename(&digest)))
    }

    /// Unreadable and damaged entries never suppress other recovery choices.
    pub fn list(&self) -> Result<Vec<Entry>> {
        Ok(self
            .digests(0)?
            .into_iter()
            .map(|digest| {
                let state =
                    match read_selected_file(&self.0.join(filename(&digest)), RECOVERY_LIMIT) {
                        Err(_) => State::Unreadable,
                        Ok(bytes) => {
                            let current = package::sha256_hex(&bytes);
                            if current != digest {
                                State::Damaged { current }
                            } else if let Ok(data) = package::inspect(&bytes) {
                                State::Inspected(data.metadata().clone())
                            } else {
                                State::Unsupported
                            }
                        }
                    };
                Entry { digest, state }
            })
            .collect())
    }

    /// Remove just one exact managed file. No decoding or Wasm admission
    /// is necessary, even when the package is no longer usable.
    pub fn remove(&self, installed: &str, current: Option<&str>) -> Result<()> {
        let expected = normalized(current.unwrap_or(installed))?;
        let path = self.package_path(installed)?;
        let bytes = read_selected_file(&path, RECOVERY_LIMIT)?;
        if package::sha256_hex(&bytes) != expected {
            return Err("Content changed. Review plugin list and confirm the current SHA-256 before removal.".into());
        }
        fs::remove_file(path).map_err(kestrel_store::Error::from)?;
        Ok(())
    }
}
