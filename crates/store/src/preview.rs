use crate::{Error, Result, disk};
use std::path::{Path, PathBuf};

const FILE: &str = "preview.png";
const LOCK: &str = "preview.lock";
const LIMIT: usize = 8 << 20;
const SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";

/// One local preview session. The operator supplies an existing stable
/// directory. A new session cannot take ownership of an existing image.
pub struct PreviewFile {
    root: PathBuf,
    snapshot: Option<Vec<u8>>,
}

impl PreviewFile {
    pub fn new(root: &Path) -> Result<Self> {
        let root = disk::selected_directory(root)?;
        disk::check_new_file(&root.join(FILE))?;
        Ok(Self {
            root,
            snapshot: None,
        })
    }

    /// Publish a finished frame from the trusted encoder. Only the PNG
    /// signature and encoded size are checked here. On failure the expected
    /// bytes stay unchanged, so a retry cannot adopt an external edit.
    pub fn publish(&mut self, png: &[u8]) -> Result<()> {
        if png.len() > LIMIT {
            return Err(Error::TooLarge);
        }
        if !png.starts_with(SIGNATURE) || png.len() == SIGNATURE.len() {
            return Err(Error::Invalid("Missing PNG preview data."));
        }
        let root = disk::selected_directory(&self.root)?;
        disk::publish_bytes(&root, FILE, LOCK, png, self.snapshot.as_deref(), LIMIT)?;
        self.snapshot = Some(png.to_vec());
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, sync::Barrier, thread};

    const FIRST: &[u8] = b"\x89PNG\r\n\x1a\nfirst";
    const NEXT: &[u8] = b"\x89PNG\r\n\x1a\nnext";

    #[test]
    fn invalid_frame_leaves_last_image_and_session_unchanged() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let path = root.join(FILE);
        let mut file = PreviewFile::new(root).unwrap();
        for bad in [&[][..], SIGNATURE, b"not a PNG"] {
            assert!(matches!(file.publish(bad), Err(Error::Invalid(_))));
        }
        assert_eq!(fs::read_dir(root).unwrap().count(), 0);
        file.publish(FIRST).unwrap();
        let mut png = vec![0; LIMIT + 1];
        png[..SIGNATURE.len()].copy_from_slice(SIGNATURE);
        assert!(matches!(file.publish(&png), Err(Error::TooLarge)));
        assert!(matches!(file.publish(b"bad"), Err(Error::Invalid(_))));
        assert_eq!(fs::read(&path).unwrap(), FIRST);
        file.publish(&png[..LIMIT]).unwrap();
        assert_eq!(fs::metadata(&path).unwrap().len(), LIMIT as u64);
        file.publish(NEXT).unwrap();
        assert_eq!(fs::read(path).unwrap(), NEXT);
        assert!(fs::read(root.join(LOCK)).unwrap().is_empty());
        assert_eq!(fs::read_dir(root).unwrap().count(), 2);
    }

    #[test]
    fn competing_initial_publishers_cannot_both_claim_the_output() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let start = Barrier::new(2);
        let mut a = PreviewFile::new(root).unwrap();
        let mut b = PreviewFile::new(root).unwrap();
        let (first, second) = thread::scope(|scope| {
            let worker = scope.spawn(|| {
                start.wait();
                a.publish(FIRST)
            });
            start.wait();
            let second = b.publish(NEXT);
            (worker.join().unwrap(), second)
        });
        let winner = match (first, second) {
            (Ok(()), Err(Error::Conflict)) => FIRST,
            (Err(Error::Conflict), Ok(())) => NEXT,
            other => panic!("Expected a single owner, got {other:?}"),
        };
        assert_eq!(fs::read(root.join(FILE)).unwrap(), winner);
        assert!(PreviewFile::new(root).is_err());
    }

    #[test]
    fn lock_conflict_can_retry_but_cannot_adopt_a_replacement() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let path = root.join(FILE);
        let mut file = PreviewFile::new(root).unwrap();
        file.publish(FIRST).unwrap();
        let lock = fs::File::options()
            .read(true)
            .write(true)
            .open(root.join(LOCK))
            .unwrap();
        lock.try_lock().unwrap();
        assert!(matches!(file.publish(NEXT), Err(Error::Conflict)));
        assert_eq!(fs::read(&path).unwrap(), FIRST);
        drop(lock);
        file.publish(NEXT).unwrap();
        fs::write(&path, b"another writer").unwrap();
        for _ in 0..2 {
            assert!(matches!(file.publish(FIRST), Err(Error::Conflict)));
            assert_eq!(fs::read(&path).unwrap(), b"another writer");
        }
        fs::remove_file(&path).unwrap();
        assert!(matches!(file.publish(FIRST), Err(Error::Conflict)));
        assert!(!path.exists());
    }

    #[test]
    fn rechecks_selected_directory_and_lock_destination() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("output");
        assert!(PreviewFile::new(&root).is_err());
        assert!(PreviewFile::new(&root.join("..")).is_err());
        fs::create_dir(&root).unwrap();
        let mut file = PreviewFile::new(&root).unwrap();
        fs::create_dir(root.join(LOCK)).unwrap();
        assert!(file.publish(FIRST).is_err());
        assert!(!root.join(FILE).exists());
        fs::remove_dir(root.join(LOCK)).unwrap();
        fs::remove_dir(&root).unwrap();
        fs::write(&root, b"keep").unwrap();
        assert!(file.publish(FIRST).is_err());
        assert_eq!(fs::read(root).unwrap(), b"keep");
    }

    #[cfg(unix)]
    #[test]
    fn refuses_redirected_output_tree_and_lock() {
        use std::os::unix::fs::symlink;
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("output");
        fs::create_dir(&root).unwrap();
        let target = dir.path().join("keep");
        fs::write(&target, FIRST).unwrap();
        let mut file = PreviewFile::new(&root).unwrap();
        for name in [LOCK, FILE] {
            symlink(&target, root.join(name)).unwrap();
            assert!(file.publish(NEXT).is_err());
            assert_eq!(fs::read(&target).unwrap(), FIRST);
            fs::remove_file(root.join(name)).unwrap();
        }
        fs::rename(&root, dir.path().join("old")).unwrap();
        symlink(dir.path(), &root).unwrap();
        assert!(file.publish(NEXT).is_err());
        assert!(!dir.path().join(FILE).exists());
    }
}
