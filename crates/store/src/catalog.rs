use crate::{Result, disk};
use std::path::{Path, PathBuf};

const FILE: &str = "catalog.json";
const LOCK: &str = "catalog.lock";
const LIMIT: usize = 1 << 20;

/// A bounded byte snapshot of the catalog in an explicitly selected local
/// directory. The caller validates the contents and keeps the tree stable.
pub struct CatalogFile {
    root: PathBuf,
    snapshot: Option<Vec<u8>>,
}

impl CatalogFile {
    /// Open an existing directory without creating a catalog or lock.
    pub fn open(root: &Path) -> Result<Self> {
        let root = disk::selected_directory(root)?;
        let snapshot = disk::snapshot_bytes(&root.join(FILE), LIMIT)?;
        Ok(Self { root, snapshot })
    }

    pub fn bytes(&self) -> Option<&[u8]> {
        self.snapshot.as_deref()
    }

    /// Publish a replacement only if disk still contains the opened snapshot.
    /// On conflict, reopen and review the current contents before retrying.
    pub fn publish(&mut self, bytes: &[u8]) -> Result<()> {
        let root = disk::selected_directory(&self.root)?;
        disk::publish_bytes(&root, FILE, LOCK, bytes, self.bytes(), LIMIT)?;
        self.snapshot = Some(bytes.to_vec());
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Error;
    use std::{fs, thread};

    #[test]
    fn initializes_and_updates_an_opaque_snapshot() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let mut catalog = CatalogFile::open(root).unwrap();
        assert_eq!(catalog.bytes(), None);
        assert_eq!(fs::read_dir(root).unwrap().count(), 0);
        catalog.publish(&[]).unwrap();
        assert_eq!(catalog.bytes(), Some([].as_slice()));
        assert_eq!(CatalogFile::open(root).unwrap().bytes(), catalog.bytes());

        let opaque = [0, 255, 31, 17];
        catalog.publish(&opaque).unwrap();
        assert_eq!(catalog.bytes(), Some(opaque.as_slice()));
        assert_eq!(fs::read(root.join(FILE)).unwrap(), opaque);
        assert!(fs::read(root.join(LOCK)).unwrap().is_empty());
        assert_eq!(fs::read_dir(root).unwrap().count(), 2);
    }

    #[test]
    fn rejects_stale_creations_updates_and_locked_writers() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let mut current = CatalogFile::open(root).unwrap();
        let mut stale = CatalogFile::open(root).unwrap();
        current.publish(b"first").unwrap();
        assert!(matches!(stale.publish(b"stale"), Err(Error::Conflict)));
        assert_eq!(stale.bytes(), None);

        let stale = CatalogFile::open(root).unwrap();
        let competing = thread::spawn(move || {
            let mut stale = stale;
            current.publish(b"second").unwrap();
            assert!(matches!(stale.publish(b"stale"), Err(Error::Conflict)));
            assert_eq!(stale.bytes(), Some(b"first".as_slice()));
            current
        });
        let mut current = competing.join().unwrap();

        let lock = fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(root.join(LOCK))
            .unwrap();
        lock.try_lock().unwrap();
        assert!(matches!(current.publish(b"blocked"), Err(Error::Conflict)));
        assert_eq!(current.bytes(), Some(b"second".as_slice()));
        assert_eq!(fs::read(root.join(FILE)).unwrap(), b"second");
        drop(lock);
        current.publish(b"retried").unwrap();
        assert_eq!(fs::read(root.join(FILE)).unwrap(), b"retried");
        fs::remove_file(root.join(FILE)).unwrap();
        assert!(matches!(current.publish(b"stale"), Err(Error::Conflict)));
        assert_eq!(current.bytes(), Some(b"retried".as_slice()));
        assert!(!root.join(FILE).exists());
    }

    #[test]
    fn rejects_invalid_paths_missing_directories_and_oversize() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let missing = root.join("missing");
        assert!(CatalogFile::open(&missing).is_err());
        assert!(!missing.exists());
        let parent_component = root.join("missing").join("..");
        assert!(CatalogFile::open(&parent_component).is_err());
        let other = root.join("file");
        fs::write(&other, b"keep").unwrap();
        assert!(CatalogFile::open(&other).is_err());

        let mut catalog = CatalogFile::open(root).unwrap();
        let invalid_lock = root.join(LOCK);
        fs::create_dir(&invalid_lock).unwrap();
        assert!(catalog.publish(b"blocked").is_err());
        assert!(!root.join(FILE).exists());
        fs::remove_dir(invalid_lock).unwrap();

        let large = vec![0; LIMIT + 1];
        assert!(matches!(catalog.publish(&large), Err(Error::TooLarge)));
        assert_eq!(catalog.bytes(), None);
        assert!(!root.join(LOCK).exists());
        catalog.publish(&large[..LIMIT]).unwrap();
        assert_eq!(catalog.bytes().unwrap().len(), LIMIT);
        fs::write(root.join(FILE), &large).unwrap();
        assert!(matches!(CatalogFile::open(root), Err(Error::TooLarge)));
        assert!(matches!(catalog.publish(b"blocked"), Err(Error::TooLarge)));
        assert_eq!(catalog.bytes().unwrap().len(), LIMIT);
        assert_eq!(fs::read(root.join(FILE)).unwrap().len(), LIMIT + 1);

        fs::create_dir(&missing).unwrap();
        let mut catalog = CatalogFile::open(&missing).unwrap();
        fs::remove_dir(&missing).unwrap();
        assert!(catalog.publish(b"blocked").is_err());
        assert!(!missing.exists());
    }

    #[cfg(any(unix, windows))]
    #[test]
    fn rejects_symlinked_catalog_and_lock() {
        #[cfg(unix)]
        use std::os::unix::fs::symlink as file_link;
        #[cfg(windows)]
        use std::os::windows::fs::symlink_file as file_link;

        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let target = root.join("target");
        fs::write(&target, b"untouched").unwrap();
        let mut catalog = CatalogFile::open(root).unwrap();
        if let Err(e) = file_link(&target, root.join(FILE)) {
            #[cfg(windows)]
            if e.raw_os_error() == Some(1314) {
                // A non-developer Windows machine may disallow creating test symlinks.
                eprintln!("Windows denied permission to create the symlink fixture.");
                return;
            }
            panic!("could not create test symlink: {e}");
        }
        assert!(CatalogFile::open(root).is_err());
        assert!(catalog.publish(b"blocked").is_err());
        assert!(fs::symlink_metadata(root.join(FILE)).unwrap().is_symlink());
        fs::remove_file(root.join(FILE)).unwrap();
        fs::remove_file(root.join(LOCK)).unwrap();
        file_link(&target, root.join(LOCK)).unwrap();
        assert!(catalog.publish(b"blocked").is_err());
        assert_eq!(catalog.bytes(), None);
        assert_eq!(fs::read(target).unwrap(), b"untouched");
    }
}
