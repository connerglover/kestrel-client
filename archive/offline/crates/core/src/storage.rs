//! Local storage for the offline profile manifest. The caller supplies a trusted,
//! private local parent. Standard Rust cannot verify Windows ACLs or hard-link
//! counts, or defend against a concurrent replacement of an ancestor directory.
//! Do not use this path-based store to process untrusted package directories.

use std::fs::{self, File, Metadata, OpenOptions};
use std::io::{self, ErrorKind, Read, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

#[cfg(unix)]
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt};
#[cfg(windows)]
use std::os::windows::fs::{MetadataExt, OpenOptionsExt};

const LIMIT: usize = 4 * 1024 * 1024;
const MANIFEST: &str = "manifest.json";
const LOCK: &str = "writer.lock";
const SAFETY: &str = "safety";
// Both records deny authority. Only CLOSED admits a fresh local probe.
const CLOSED: &[u8] = b"Kestrel offline v1\nworkers=off\nsources=off\ngrants=none\n";
const DIRTY: &[u8] =
    b"Kestrel offline v1\nworkers=off\nsources=off\ngrants=none\ndisplay=unclean\n";

fn invalid() -> io::Error {
    io::Error::new(ErrorKind::InvalidData, "invalid profile storage")
}

fn check_type(meta: &Metadata, directory: bool, private: bool) -> io::Result<()> {
    if (directory && !meta.is_dir()) || (!directory && !meta.is_file()) {
        return Err(invalid());
    }
    #[cfg(windows)]
    {
        let _ = private; // ACLs are inherited from the private parent.
        const REPARSE_POINT: u32 = 0x400;
        if meta.file_attributes() & REPARSE_POINT != 0 {
            return Err(invalid());
        }
    }
    #[cfg(unix)]
    if (private && meta.mode() & 0o077 != 0) || (!directory && meta.nlink() != 1) {
        return Err(invalid());
    }
    Ok(())
}

#[cfg(windows)]
fn check_name(name: &std::ffi::OsStr) -> io::Result<()> {
    let name = name.to_str().ok_or_else(invalid)?;
    let stem = name
        .split('.')
        .next()
        .unwrap_or_default()
        .trim_end()
        .to_ascii_uppercase();
    let port = stem
        .strip_prefix("COM")
        .or_else(|| stem.strip_prefix("LPT"));
    if name.contains([':', '~'])
        || name.ends_with([' ', '.'])
        || matches!(
            stem.as_str(),
            "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
        )
        || matches!(
            port,
            Some("0" | "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³")
        )
    {
        return Err(invalid());
    }
    Ok(())
}

#[cfg(windows)]
fn check_local_path(path: &Path) -> io::Result<()> {
    if path.has_root() && !path.is_absolute() {
        return Err(invalid());
    }
    for part in path.components() {
        match part {
            Component::Prefix(p)
                if !path.is_absolute() || !matches!(p.kind(), std::path::Prefix::Disk(_)) =>
            {
                return Err(invalid());
            }
            Component::Normal(name) => check_name(name)?,
            _ => {}
        }
    }
    Ok(())
}

fn root_path(path: &Path) -> io::Result<PathBuf> {
    if path.file_name().is_none() || path.components().any(|c| c == Component::ParentDir) {
        return Err(invalid());
    }
    // Windows absolute path resolution can silently strip trailing dots.
    #[cfg(windows)]
    check_local_path(path)?;
    let root = std::path::absolute(path)?;
    #[cfg(windows)]
    check_local_path(&root)?;
    let parent = root.parent().ok_or_else(invalid)?;
    let mut prefix = PathBuf::new();
    for part in parent.components() {
        prefix.push(part);
        if !matches!(part, Component::Prefix(_)) {
            check_type(&fs::symlink_metadata(&prefix)?, true, false)?;
        }
    }
    Ok(root)
}

fn create(path: &Path) -> io::Result<File> {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    options.mode(0o600);
    options.open(path)
}

fn existing(path: &Path, writer: bool) -> io::Result<File> {
    check_type(&fs::symlink_metadata(path)?, false, true)?;
    let mut options = OpenOptions::new();
    options.read(true).write(writer);
    #[cfg(windows)]
    options.custom_flags(0x0020_0000); // FILE_FLAG_OPEN_REPARSE_POINT
    #[cfg(windows)]
    if writer {
        options.share_mode(3); // Allow competing opens but no lock-file replacement.
    }
    #[cfg(all(
        target_os = "linux",
        any(target_arch = "x86_64", target_arch = "aarch64")
    ))]
    options.custom_flags(0o400000 | 0o4000); // O_NOFOLLOW | O_NONBLOCK
    #[cfg(target_os = "macos")]
    options.custom_flags(0x100 | 0x4); // O_NOFOLLOW | O_NONBLOCK
    let file = options.open(path)?;
    check_type(&file.metadata()?, false, true)?;
    Ok(file)
}

fn read(path: &Path, limit: usize) -> io::Result<Vec<u8>> {
    let file = existing(path, false)?;
    let length = file.metadata()?.len();
    if length > limit as u64 {
        return Err(invalid());
    }
    let mut bytes = Vec::with_capacity(length as usize);
    file.take(limit as u64 + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 != length {
        return Err(invalid());
    }
    Ok(bytes)
}

fn check_safety(root: &Path, expected: &[u8]) -> io::Result<()> {
    check_type(&fs::symlink_metadata(root)?, true, true)?;
    if read(&root.join(SAFETY), expected.len())? != expected {
        return Err(invalid());
    }
    Ok(())
}

fn check_root(root: &Path) -> io::Result<()> {
    check_safety(root, CLOSED)
}

pub(crate) fn load(root: &Path) -> io::Result<Vec<u8>> {
    load_checked(root, |path| read(path, LIMIT))
}

fn load_checked(
    root: &Path,
    snapshot: impl FnOnce(&Path) -> io::Result<Vec<u8>>,
) -> io::Result<Vec<u8>> {
    let root = root_path(root)?;
    check_root(&root)?;
    check_type(&fs::symlink_metadata(root.join(LOCK))?, false, true)?;
    let bytes = snapshot(&root.join(MANIFEST))?;
    // Reads may overlap ordinary atomic commits. A recovery commit, however,
    // remains unavailable until the second rename clears the dirty marker.
    check_root(&root)?;
    Ok(bytes)
}

fn initialize(root: &Path) -> io::Result<File> {
    let mut builder = fs::DirBuilder::new();
    builder.recursive(false);
    #[cfg(unix)]
    builder.mode(0o700);
    builder.create(root)?;
    check_type(&fs::symlink_metadata(root)?, true, true)?;
    let mut marker = create(&root.join(SAFETY))?;
    marker.write_all(CLOSED)?;
    marker.sync_all()?;
    let lock = create(&root.join(LOCK))?;
    lock.sync_all()?;
    #[cfg(unix)]
    {
        File::open(root)?.sync_all()?;
        File::open(root.parent().ok_or_else(invalid)?)?.sync_all()?;
    }
    Ok(lock)
}

fn stage(root: &Path, bytes: &[u8]) -> io::Result<PathBuf> {
    static SERIAL: AtomicU64 = AtomicU64::new(0);
    for _ in 0..32 {
        let id = SERIAL.fetch_add(1, Ordering::Relaxed);
        let path = root.join(format!(".pending-{}-{id}", std::process::id()));
        let mut file = match create(&path) {
            Err(e) if e.kind() == ErrorKind::AlreadyExists => continue,
            result => result?,
        };
        file.write_all(bytes)?;
        file.sync_all()?;
        return Ok(path);
    }
    Err(io::Error::new(
        ErrorKind::AlreadyExists,
        "staging unavailable",
    ))
}

/// A short exclusive probe. Dropping the handle releases only the OS lock.
pub(crate) struct DisplayLock {
    root: PathBuf,
    writer: File,
}

impl DisplayLock {
    fn acquire(root: &Path, expected: &[u8]) -> io::Result<Self> {
        let root = root_path(root)?;
        check_safety(&root, expected)?;
        let writer = existing(&root.join(LOCK), true)?;
        writer.try_lock()?;
        let guard = Self { root, writer };
        guard.verify(expected)?;
        Ok(guard)
    }

    fn verify(&self, expected: &[u8]) -> io::Result<()> {
        root_path(&self.root)?;
        check_safety(&self.root, expected)?;
        let held = self.writer.metadata()?;
        let current = fs::symlink_metadata(self.root.join(LOCK))?;
        check_type(&held, false, true)?;
        check_type(&current, false, true)?;
        #[cfg(unix)]
        if (held.dev(), held.ino()) != (current.dev(), current.ino()) {
            return Err(invalid());
        }
        Ok(())
    }

    fn transition(&self, from: &[u8], to: &[u8]) -> io::Result<()> {
        self.transition_checked(from, to, || Ok(()))
    }

    fn transition_checked(
        &self,
        from: &[u8],
        to: &[u8],
        check: impl FnOnce() -> io::Result<()>,
    ) -> io::Result<()> {
        self.verify(from)?;
        // A writable directory can allow replacement of a read-only file.
        // Require write access to the safety record itself as well.
        let marker = self.root.join(SAFETY);
        if existing(&marker, true)?
            .metadata()?
            .permissions()
            .readonly()
        {
            return Err(invalid());
        }
        let pending = stage(&self.root, to)?;
        if read(&pending, to.len())? != to {
            return Err(invalid());
        }
        self.verify(from)?;
        check()?;
        fs::rename(pending, marker)?;
        #[cfg(unix)]
        File::open(&self.root)?.sync_all()?;
        self.verify(to)
    }

    pub(crate) fn begin<T>(
        root: &Path,
        validate: impl FnOnce(&[u8]) -> io::Result<T>,
    ) -> io::Result<(Self, T)> {
        let guard = Self::acquire(root, CLOSED)?;
        let path = guard.root.join(MANIFEST);
        let bytes = read(&path, LIMIT)?;
        let snapshot = validate(&bytes)?;
        guard.transition_checked(CLOSED, DIRTY, || {
            if read(&path, LIMIT)? != bytes {
                return Err(invalid());
            }
            Ok(())
        })?;
        Ok((guard, snapshot))
    }

    pub(crate) fn finish(self) -> io::Result<()> {
        self.transition(DIRTY, CLOSED)
    }

    pub(crate) fn recover(root: &Path) -> io::Result<()> {
        Self::acquire(root, DIRTY)?.finish()
    }

    /// Commit recovery preferences under the interrupted lease before allowing
    /// any other worker to start. A crash between renames leaves the marker
    /// dirty. The same recovery can be retried against the committed manifest.
    pub(crate) fn recover_with(
        root: &Path,
        prepare: impl FnOnce(&[u8]) -> io::Result<Vec<u8>>,
    ) -> io::Result<()> {
        let guard = Self::acquire(root, DIRTY)?;
        let original = read(&guard.root.join(MANIFEST), LIMIT)?;
        let next = prepare(&original)?;
        if next.len() > LIMIT {
            return Err(invalid());
        }
        publish_locked(
            &guard.root,
            Some(&original),
            &next,
            || guard.verify(DIRTY),
            || Ok(()),
        )?;
        guard.transition_checked(DIRTY, CLOSED, || {
            if read(&guard.root.join(MANIFEST), LIMIT)? != next {
                return Err(invalid());
            }
            Ok(())
        })
    }
}

/// An error can occur after rename (for example, directory sync failure).
/// Reopen the store before retrying. Never adopt or delete abandoned staging.
pub(crate) fn save(root: &Path, expected: Option<&[u8]>, bytes: &[u8]) -> io::Result<()> {
    save_checked(root, expected, bytes, || Ok(()))
}

pub(crate) fn exchange(path: &Path) -> io::Result<Vec<u8>> {
    read(&root_path(path)?, crate::share::MAX_BYTES)
}

pub(crate) fn save_checked(
    root: &Path,
    expected: Option<&[u8]>,
    bytes: &[u8],
    check: impl FnOnce() -> io::Result<()>,
) -> io::Result<()> {
    if bytes.len() > LIMIT || expected.is_some_and(|old| old.len() > LIMIT) {
        return Err(invalid());
    }
    let root = root_path(root)?;
    let lock = if expected.is_none() {
        initialize(&root)?
    } else {
        check_root(&root)?;
        existing(&root.join(LOCK), true)?
    };
    lock.try_lock()?;
    publish_locked(&root, expected, bytes, || check_root(&root), check)
}

/// The caller holds the writer lock and chooses the one acceptable marker
/// state for the entire operation. Only recovery may publish while dirty.
fn publish_locked(
    root: &Path,
    expected: Option<&[u8]>,
    bytes: &[u8],
    verify: impl Fn() -> io::Result<()>,
    check: impl FnOnce() -> io::Result<()>,
) -> io::Result<()> {
    let destination = root.join(MANIFEST);
    if let Some(old) = expected {
        // A probe could have acquired the lock and been interrupted since
        // our initial check. Even a no-op must not succeed in recovery mode.
        verify()?;
        if read(&destination, LIMIT)? != old {
            return Err(io::Error::new(
                ErrorKind::InvalidData,
                "profile changed on disk",
            ));
        }
        if old == bytes {
            return Ok(());
        }
    }
    // Compare the file selected for import under the same profile lock.
    // Only bytes prepared from the previously reviewed snapshot are saved.
    check()?;
    let pending = stage(root, bytes)?;
    verify()?;
    if read(&pending, LIMIT)? != bytes {
        return Err(invalid());
    }
    if let Some(old) = expected {
        // External editors need not participate in our lock.
        if read(&destination, LIMIT)? != old {
            return Err(invalid());
        }
    } else {
        match fs::symlink_metadata(&destination) {
            Err(e) if e.kind() == ErrorKind::NotFound => {}
            _ => return Err(invalid()),
        }
    }
    fs::rename(pending, &destination)?;
    #[cfg(unix)]
    File::open(root)?.sync_all()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> PathBuf {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let target = Path::new(env!("CARGO_MANIFEST_DIR"))
            .ancestors()
            .nth(2)
            .unwrap()
            .join("target");
        fs::create_dir_all(&target).unwrap();
        let parent = target.join(format!(
            "storage-{}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&parent).unwrap();
        parent.join("store")
    }

    #[test]
    fn an_overlapping_read_cannot_return_a_partial_recovery() -> io::Result<()> {
        let root = fixture();
        save(&root, None, b"enabled")?;
        let read_during_recovery = load_checked(&root, |path| {
            let (guard, ()) = DisplayLock::begin(&root, |_| Ok(()))?;
            publish_locked(
                &root,
                Some(b"enabled"),
                b"disabled",
                || guard.verify(DIRTY),
                || Ok(()),
            )?;
            drop(guard);
            read(path, LIMIT)
        });
        assert!(read_during_recovery.is_err());
        DisplayLock::recover(&root)?;
        assert_eq!(load(&root)?, b"disabled");
        Ok(())
    }

    #[test]
    fn recovery_retries_after_manifest_commit_and_before_marker_clear() -> io::Result<()> {
        let root = fixture();
        save(&root, None, b"enabled")?;
        drop(DisplayLock::begin(&root, |_| Ok(()))?);
        let path = root.join(SAFETY);
        let original = fs::metadata(&path)?.permissions();
        let mut locked = original.clone();
        locked.set_readonly(true);
        fs::set_permissions(&path, locked)?;
        let result = DisplayLock::recover_with(&root, |old| {
            assert_eq!(old, b"enabled");
            assert!(DisplayLock::recover(&root).is_err());
            Ok(b"disabled".to_vec())
        });
        fs::set_permissions(&path, original)?;
        assert!(result.is_err());
        assert_eq!(fs::read(&path)?, DIRTY);
        assert!(load(&root).is_err());
        assert!(DisplayLock::begin(&root, |_| Ok(())).is_err());
        DisplayLock::recover_with(&root, |old| {
            assert_eq!(old, b"disabled");
            Ok(old.to_vec())
        })?;
        assert_eq!(load(&root)?, b"disabled");
        Ok(())
    }

    #[test]
    fn recovery_rejects_external_mutation_and_leaves_marker_dirty() -> io::Result<()> {
        let root = fixture();
        save(&root, None, b"enabled")?;
        drop(DisplayLock::begin(&root, |_| Ok(()))?);
        let result = DisplayLock::recover_with(&root, |_| {
            fs::write(root.join(MANIFEST), b"external")?;
            Ok(b"disabled".to_vec())
        });
        assert!(result.is_err());
        assert_eq!(fs::read(root.join(MANIFEST))?, b"external");
        assert_eq!(fs::read(root.join(SAFETY))?, DIRTY);
        Ok(())
    }

    #[test]
    fn display_exit_and_recovery_do_not_repair_unrecognized_safety_state() -> io::Result<()> {
        for replacement in [None, Some(&b"unknown"[..]), Some(CLOSED)] {
            let root = fixture();
            save(&root, None, b"kept")?;
            let (guard, ()) = DisplayLock::begin(&root, |_| Ok(()))?;
            let path = root.join(SAFETY);
            assert_eq!(fs::read(&path)?, DIRTY);
            fs::rename(&path, root.join("displaced"))?;
            if let Some(bytes) = replacement {
                create(&path)?.write_all(bytes)?;
            }
            assert!(guard.finish().is_err());
            assert!(DisplayLock::recover(&root).is_err());
            assert_eq!(fs::read(path).ok().as_deref(), replacement);
            assert_eq!(fs::read(root.join(MANIFEST))?, b"kept");
        }
        Ok(())
    }

    #[test]
    fn display_cannot_admit_a_snapshot_changed_during_validation() -> io::Result<()> {
        let root = fixture();
        save(&root, None, b"first")?;
        let result = DisplayLock::begin(&root, |bytes| {
            assert_eq!(bytes, b"first");
            assert!(save(&root, Some(bytes), b"competing").is_err());
            fs::write(root.join(MANIFEST), b"externally changed")
        });
        assert!(result.is_err());
        assert_eq!(load(&root)?, b"externally changed");
        Ok(())
    }

    #[test]
    fn unwritable_safety_record_blocks_display_admission() -> io::Result<()> {
        let root = fixture();
        save(&root, None, b"first")?;
        let path = root.join(SAFETY);
        let original = fs::metadata(&path)?.permissions();
        let mut locked = original.clone();
        locked.set_readonly(true);
        fs::set_permissions(&path, locked)?;
        let result = DisplayLock::begin(&root, |_| Ok(()));
        fs::set_permissions(&path, original)?;
        assert!(result.is_err());
        assert_eq!(load(&root)?, b"first");
        Ok(())
    }

    #[test]
    fn writer_exclusion_and_compare_under_lock() -> io::Result<()> {
        let root = fixture();
        save(&root, None, b"first")?;
        let lock = existing(&root.join(LOCK), true)?;
        lock.try_lock()?;
        let busy = save(&root, Some(b"first"), b"other").unwrap_err();
        assert_eq!(busy.kind(), ErrorKind::WouldBlock);
        assert_eq!(load(&root)?, b"first");
        drop(lock);
        save(&root, Some(b"first"), b"second")?;
        assert!(save(&root, Some(b"first"), b"stale").is_err());
        assert_eq!(load(&root)?, b"second");
        Ok(())
    }

    #[test]
    fn interrupted_setup_cannot_be_reinitialized() -> io::Result<()> {
        let root = fixture();
        drop(initialize(&root)?);
        let pending = stage(&root, b"uncommitted")?;
        assert!(load(&root).is_err());
        assert!(save(&root, None, b"reset").is_err());
        assert!(save(&root, Some(b""), b"reset").is_err());
        assert_eq!(fs::read(pending)?, b"uncommitted");
        Ok(())
    }

    #[test]
    fn invalid_safety_or_missing_lock_does_not_reset_state() -> io::Result<()> {
        for name in [SAFETY, LOCK] {
            let root = fixture();
            save(&root, None, b"kept")?;
            fs::rename(root.join(name), root.join("displaced"))?;
            if name == SAFETY {
                create(&root.join(name))?.write_all(b"bad")?;
            }
            assert!(load(&root).is_err());
            assert!(save(&root, Some(b"kept"), b"lost").is_err());
            assert_eq!(fs::read(root.join(MANIFEST))?, b"kept");
        }
        Ok(())
    }

    #[test]
    fn directory_in_place_of_manifest_is_preserved() -> io::Result<()> {
        let root = fixture();
        drop(initialize(&root)?);
        fs::create_dir(root.join(MANIFEST))?;
        assert!(load(&root).is_err());
        assert!(save(&root, Some(b""), b"lost").is_err());
        assert!(root.join(MANIFEST).is_dir());
        Ok(())
    }

    #[test]
    fn reject_traversal_before_creation() {
        let root = fixture();
        assert!(save(&root.join("..").join("store"), None, b"bad").is_err());
        assert!(!root.exists());
    }

    #[cfg(windows)]
    #[test]
    fn windows_ambiguous_paths_are_rejected() {
        for name in [
            r"\\server\share\profile",
            r"\\?\C:\profile",
            r"C:profile",
            "x:stream",
            "AUX.txt",
            "com¹",
            "KSTREL~1",
            "name.",
            "name ",
        ] {
            assert!(root_path(Path::new(name)).is_err(), "{name}");
        }
    }

    #[cfg(windows)]
    #[test]
    fn replacement_failure_leaves_old_manifest_readable() -> io::Result<()> {
        let root = fixture();
        save(&root, None, b"committed")?;
        let prevent_delete = OpenOptions::new()
            .read(true)
            .share_mode(1)
            .open(root.join(MANIFEST))?;
        assert!(save(&root, Some(b"committed"), b"pending").is_err());
        drop(prevent_delete);
        assert_eq!(load(&root)?, b"committed");
        save(&root, Some(b"committed"), b"new")?;
        assert_eq!(load(&root)?, b"new");
        Ok(())
    }

    #[cfg(unix)]
    #[test]
    fn reject_aliases_and_public_permissions() -> io::Result<()> {
        use std::os::unix::fs::{PermissionsExt, symlink};
        let root = fixture();
        save(&root, None, b"private")?;
        let alias = root.with_file_name("alias");
        symlink(&root, &alias)?;
        assert!(load(&alias).is_err());
        assert!(save(&alias.join("nested"), None, b"test").is_err());
        fs::set_permissions(&root, fs::Permissions::from_mode(0o755))?;
        assert!(load(&root).is_err());
        fs::set_permissions(&root, fs::Permissions::from_mode(0o700))?;
        fs::hard_link(root.join(MANIFEST), root.join("duplicate"))?;
        assert!(load(&root).is_err());
        assert!(save(&root, Some(b"private"), b"lost").is_err());
        Ok(())
    }
}
