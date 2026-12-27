use crate::{Data, Error, Result};
use serde::Serialize;
use std::{
    fs::{self, OpenOptions},
    io::{self, Read, Write},
    path::Path,
};

pub(super) const MAX_BYTES: usize = 4 * 1024 * 1024;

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

// The operator selects a stable local directory. Never interpret a pathname
// received in a package. This is not a sandbox for concurrently swapped trees.
pub(super) fn selected(path: &Path) -> Result<std::path::PathBuf> {
    checked_path(path, false)
}

/// Validate an explicitly selected, existing local directory, including its
/// final component. The caller must keep the directory tree stable during use.
pub fn selected_directory(path: &Path) -> Result<std::path::PathBuf> {
    checked_path(path, true)
}

fn checked_path(path: &Path, directory: bool) -> Result<std::path::PathBuf> {
    use std::path::Component;
    let invalid =
        || Error::Invalid("Select an existing local directory or a regular file inside one.");
    if path.as_os_str().is_empty()
        || (!directory && path.file_name().is_none())
        || path.components().any(|c| c == Component::ParentDir)
    {
        return Err(invalid());
    }
    #[cfg(windows)]
    for part in path.components() {
        match part {
            Component::Prefix(prefix)
                if !path.has_root()
                    || !matches!(
                        prefix.kind(),
                        std::path::Prefix::Disk(_) | std::path::Prefix::VerbatimDisk(_)
                    ) =>
            {
                return Err(invalid());
            }
            Component::Normal(name) => {
                let name = name.to_string_lossy();
                let stem = name
                    .split('.')
                    .next()
                    .unwrap_or_default()
                    .trim_end()
                    .to_ascii_uppercase();
                let device_port = ["COM", "LPT"].into_iter().any(|p| {
                    stem.strip_prefix(p)
                        .is_some_and(|n| n.chars().count() == 1 && "0123456789¹²³".contains(n))
                });
                if device_port
                    || name.contains(':')
                    || name.ends_with([' ', '.'])
                    || matches!(
                        stem.as_str(),
                        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
                    )
                {
                    return Err(invalid());
                }
            }
            _ => {}
        }
    }
    let absolute = local_path(path)?;
    let mut parent = std::path::PathBuf::new();
    for component in absolute.components() {
        parent.push(component);
        if !matches!(component, Component::Normal(_)) || (!directory && parent == absolute) {
            continue;
        }
        let meta = fs::symlink_metadata(&parent)?;
        if !meta.is_dir() {
            return Err(invalid());
        }
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            if meta.file_attributes() & 0x400 != 0 {
                return Err(invalid());
            }
        }
    }
    if directory && absolute.parent().is_none() {
        return Err(invalid());
    }
    Ok(absolute)
}

/// Read one explicitly selected file in a trusted, stable local tree. The
/// caller sets a format-specific byte limit, capped at 32 MiB.
pub fn read_selected_file(path: &Path, limit: usize) -> Result<Vec<u8>> {
    read(&selected(path)?, limit.min(32 << 20))
}

/// Check a selected destination without creating or reserving it. The parent
/// must exist. Always publish with `write_new_file` to check again at commit.
pub fn check_new_file(path: &Path) -> Result<()> {
    match fs::symlink_metadata(selected(path)?) {
        Ok(_) => Err(Error::Invalid(
            "Choose a new file. The destination already exists.",
        )),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e.into()),
    }
}

/// Publish a complete new file alongside its temporary file, never replacing
/// an existing path. The caller supplies an operator-selected destination.
pub fn write_new_file(path: &Path, bytes: &[u8]) -> Result<()> {
    if bytes.len() > 32 << 20 {
        return Err(Error::TooLarge);
    }
    let dest = selected(path)?;
    let mut staged = tempfile::NamedTempFile::new_in(
        dest.parent()
            .ok_or(Error::Invalid("Missing destination directory."))?,
    )?;
    staged.write_all(bytes)?;
    staged.as_file().sync_all()?;
    staged
        .persist_noclobber(dest)
        .map_err(|e| Error::Io(e.error))?;
    Ok(())
}

/// Replace a file in one step, so a crash can't leave half of it.
pub fn write_whole(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let folder = path.parent().unwrap_or(Path::new("."));
    let mut file = tempfile::NamedTempFile::new_in(folder)?;
    file.write_all(bytes)?;
    file.as_file().sync_all()?;
    file.persist(path).map_err(|e| e.error)?;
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
    snapshot_bytes(&root.join("profiles.json"), MAX_BYTES)
}

pub(super) fn snapshot_bytes(path: &Path, limit: usize) -> Result<Option<Vec<u8>>> {
    match read(path, limit) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(Error::Io(e)) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

pub(super) fn publish(root: &Path, data: &Data, expected: Option<&[u8]>) -> Result<Vec<u8>> {
    let bytes = encode(data, MAX_BYTES)?;
    fs::create_dir_all(root)?;
    publish_bytes(
        root,
        "profiles.json",
        "profiles.lock",
        &bytes,
        expected,
        MAX_BYTES,
    )?;
    Ok(bytes)
}

pub(super) fn publish_bytes(
    root: &Path,
    file: &str,
    lock_file: &str,
    bytes: &[u8],
    expected: Option<&[u8]>,
    limit: usize,
) -> Result<()> {
    if bytes.len() > limit {
        return Err(Error::TooLarge);
    }
    let path = root.join(file);
    let lock_path = root.join(lock_file);
    match fs::symlink_metadata(&lock_path) {
        Ok(meta) => check_file(&meta)?,
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => return Err(e.into()),
    }
    let mut options = OpenOptions::new();
    options.read(true).write(true).create(true).truncate(false);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        options.custom_flags(0x0020_0000);
    }
    let lock = options.open(lock_path)?;
    check_file(&lock.metadata()?)?;
    lock.try_lock().map_err(|e| match e {
        fs::TryLockError::WouldBlock => Error::Conflict,
        fs::TryLockError::Error(e) => Error::Io(e),
    })?;
    // Interrupted writes can leave an unreferenced temp file. Only the atomic
    // destination is authoritative. Never guess that a partial temp should be loaded.
    let mut stage = tempfile::NamedTempFile::new_in(root)?;
    stage.write_all(bytes)?;
    stage.as_file().sync_all()?;
    // Check after staging and flushing. This also catches external edits made
    // while encoding a large preview to disk. Concurrent Kestrel writes are
    // serialized by the lock above. Initial publication never replaces a file.
    if snapshot_bytes(&path, limit)?.as_deref() != expected {
        return Err(Error::Conflict);
    }
    if expected.is_none() {
        stage.persist_noclobber(path).map_err(|e| {
            if e.error.kind() == io::ErrorKind::AlreadyExists {
                Error::Conflict
            } else {
                Error::Io(e.error)
            }
        })?;
    } else {
        stage.persist(path).map_err(|e| Error::Io(e.error))?;
    }
    // The rename is already committed. Directory flush support varies by filesystem.
    #[cfg(unix)]
    if let Ok(dir) = fs::File::open(root) {
        let _ = dir.sync_all();
    }
    Ok(())
}

/// Move a file or folder to the Recycle Bin.
#[cfg(windows)]
pub fn recycle(path: &Path) -> std::result::Result<(), String> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::UI::Shell::{
        FO_DELETE, FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_NOERRORUI, FOF_WANTNUKEWARNING,
        SHFILEOPSTRUCTW, SHFileOperationW,
    };
    if !path.is_absolute() || !path.exists() {
        return Err("It is no longer there.".into());
    }
    // The list of files ends with an empty one.
    let mut from: Vec<u16> = path.as_os_str().encode_wide().collect();
    from.extend([0, 0]);
    // Windows still asks when something is too large for the bin.
    let flags = FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_NOERRORUI | FOF_WANTNUKEWARNING;
    let mut what = SHFILEOPSTRUCTW {
        hwnd: std::ptr::null_mut(),
        wFunc: FO_DELETE,
        pFrom: from.as_ptr(),
        pTo: std::ptr::null(),
        fFlags: flags as u16,
        fAnyOperationsAborted: 0,
        hNameMappings: std::ptr::null_mut(),
        lpszProgressTitle: std::ptr::null(),
    };
    // SAFETY: the names stay alive during the call and end the way it expects.
    let failed = unsafe { SHFileOperationW(&mut what) };
    if what.fAnyOperationsAborted != 0 {
        return Err("You chose to keep it.".into());
    }
    if failed != 0 || path.exists() {
        return Err("Another program may be using it.".into());
    }
    Ok(())
}
/// Other systems have no bin that every desktop shares.
#[cfg(not(windows))]
pub fn recycle(path: &Path) -> std::result::Result<(), String> {
    put_away(path)
}
/// Move one of Kestrel's files into its own folder for deleted ones.
pub fn put_away(path: &Path) -> std::result::Result<(), String> {
    // Kestrel's data is the folder with the launcher's own settings in it.
    let root = path
        .ancestors()
        .find(|p| p.join("launcher.json").is_file())
        .ok_or("It isn't one of Kestrel's files.")?;
    let bin = root.join("deleted files");
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let gone = fs::create_dir_all(&bin)
        .and_then(|()| fs::rename(path, crate::import::free_name(&bin, &name)));
    gone.map_err(|e| e.to_string())
}

/// Open a file or folder with the program that the system has for it.
pub fn open_path(path: &Path) -> io::Result<()> {
    let program = if cfg!(windows) {
        "explorer"
    } else if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    std::process::Command::new(program).arg(path).spawn()?;
    Ok(())
}

/// Open the folder that a file is in, with the file selected where that works.
pub fn show_path(path: &Path) -> io::Result<()> {
    if !path.exists() {
        return Err(io::ErrorKind::NotFound.into());
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // Explorer reads its own line, in which the quotes go around the path.
        let line = format!("/select,\"{}\"", path.display());
        let mut explorer = std::process::Command::new("explorer");
        explorer.raw_arg(line).spawn().map(drop)
    }
    #[cfg(target_os = "macos")]
    return std::process::Command::new("open")
        .arg("-R")
        .arg(path)
        .spawn()
        .map(drop);
    #[cfg(not(any(windows, target_os = "macos")))]
    open_path(path.parent().unwrap_or(path))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deleted_files_wait_in_kestrels_own_folder() {
        let dir = tempfile::tempdir().unwrap();
        let shots = dir.path().join("minecraft/game/screenshots");
        fs::create_dir_all(&shots).unwrap();
        let one = shots.join("a.png");
        fs::write(&one, "1").unwrap();
        assert!(put_away(&one).is_err() && one.exists());
        fs::write(dir.path().join("launcher.json"), "{}").unwrap();
        put_away(&one).unwrap();
        fs::write(&one, "2").unwrap();
        put_away(&one).unwrap();
        let read = |name: &str| fs::read(dir.path().join("deleted files").join(name)).unwrap();
        assert!(!one.exists() && read("a.png") == b"1" && read("a 2.png") == b"2");
    }
}
