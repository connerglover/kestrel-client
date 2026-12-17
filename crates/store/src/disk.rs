use crate::{Data, Error, Result};
use serde::Serialize;
use std::{
    fs::{self, OpenOptions},
    io::{self, Read, Write},
    path::Path,
};

const MAX_BYTES: usize = 4 * 1024 * 1024;

struct Buffer {
    limit: usize,
    bytes: Vec<u8>,
}
impl Write for Buffer {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if bytes.len() > self.limit - self.bytes.len() {
            return Err(io::ErrorKind::FileTooLarge.into());
        }
        self.bytes.extend_from_slice(bytes);
        Ok(bytes.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}
pub(crate) fn encode(data: &impl Serialize, limit: usize) -> Result<Vec<u8>> {
    let mut out = Buffer {
        limit,
        bytes: Vec::new(),
    };
    serde_json::to_writer(&mut out, data).map_err(|e| match e.io_error_kind() {
        Some(io::ErrorKind::FileTooLarge) => Error::TooLarge,
        _ => Error::Invalid("Failed to serialize profiles."),
    })?;
    Ok(out.bytes)
}

/// Accept paths selected by the supervisor only. Reject network/device prefixes
/// before opening files. The caller must choose a local, trusted parent directory.
pub(crate) fn local_path(path: &Path) -> Result<std::path::PathBuf> {
    use std::path::{Component, Prefix};
    let absolute = std::path::absolute(path)?;
    for component in absolute.components() {
        if let Component::Prefix(prefix) = component
            && !matches!(prefix.kind(), Prefix::Disk(_) | Prefix::VerbatimDisk(_))
        {
            return Err(Error::Invalid("Select a local directory or file."));
        }
        #[cfg(windows)]
        if let Component::Normal(name) = component {
            use std::os::windows::ffi::OsStrExt;
            if name.encode_wide().any(|unit| unit == u16::from(b':')) {
                return Err(Error::Invalid(
                    "Select an ordinary local directory or file.",
                ));
            }
        }
    }
    Ok(absolute)
}

fn check_file(meta: &fs::Metadata) -> Result<()> {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if meta.file_attributes() & 0x400 != 0 {
            return Err(Error::Invalid("Unsupported file link."));
        }
    }
    if !meta.is_file() {
        return Err(Error::Invalid("A regular file is required."));
    }
    Ok(())
}
pub(crate) fn read(path: &Path, limit: usize) -> Result<Vec<u8>> {
    let meta = fs::symlink_metadata(path)?;
    check_file(&meta)?;
    if meta.len() > limit as u64 {
        return Err(Error::TooLarge);
    }
    let mut open = OpenOptions::new();
    open.read(true);
    #[cfg(windows)]
    {
        // Open the reparse point itself so the handle check also rejects a swapped link.
        use std::os::windows::fs::OpenOptionsExt;
        open.custom_flags(0x0020_0000);
    }
    let file = open.open(path)?;
    check_file(&file.metadata()?)?;
    let mut bytes = Vec::new();
    file.take((limit + 1) as u64).read_to_end(&mut bytes)?;
    if bytes.len() > limit {
        return Err(Error::TooLarge);
    }
    Ok(bytes)
}
pub(crate) fn snapshot(root: &Path) -> Result<Option<Vec<u8>>> {
    match read(&root.join("profiles.json"), MAX_BYTES) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(Error::Io(e)) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

pub(super) fn publish(root: &Path, data: &Data, expected: Option<&[u8]>) -> Result<Vec<u8>> {
    let bytes = encode(data, MAX_BYTES)?;
    fs::create_dir_all(root)?;
    let lock_path = root.join("profiles.lock");
    if let Ok(meta) = fs::symlink_metadata(&lock_path) {
        check_file(&meta)?;
    }
    let lock = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(lock_path)?;
    check_file(&lock.metadata()?)?;
    lock.try_lock().map_err(|e| match e {
        fs::TryLockError::WouldBlock => Error::Conflict,
        fs::TryLockError::Error(e) => Error::Io(e),
    })?;
    if snapshot(root)?.as_deref() != expected {
        return Err(Error::Conflict);
    }
    // Interrupted writes can leave an unreferenced temp file. Only the atomic
    // destination is authoritative. Never guess that a partial temp should be loaded.
    let mut stage = tempfile::NamedTempFile::new_in(root)?;
    stage.write_all(&bytes)?;
    stage.as_file().sync_all()?;
    stage
        .persist(root.join("profiles.json"))
        .map_err(|e| Error::Io(e.error))?;
    // The rename is already committed. Directory flush support varies by filesystem.
    #[cfg(unix)]
    if let Ok(dir) = fs::File::open(root) {
        let _ = dir.sync_all();
    }
    Ok(bytes)
}
