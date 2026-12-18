use crate::Error;
use std::path::{Component, Path, Prefix};

use super::tape::MAX_BYTES;

// Reject network and stream syntax even on platforms that treat it as a
// literal filename. The store validates the directory chain and file type.
fn recording_path(path: &Path) -> bool {
    let raw = path.as_os_str().as_encoded_bytes();
    raw.ends_with(b".kstrpl")
        && path.extension().is_some()
        && !raw.starts_with(b"//")
        && !raw.iter().any(u8::is_ascii_control)
        && path.components().all(|part| match part {
            Component::Prefix(prefix) => {
                matches!(prefix.kind(), Prefix::Disk(_)) && path.is_absolute()
            }
            Component::RootDir => path.is_absolute(),
            Component::ParentDir => false,
            Component::CurDir => true,
            Component::Normal(name) => !name.to_string_lossy().contains([':', '\\']),
        })
}

/// The owner selects a recording under a stable local directory. Never
/// resolve filenames from recorded packets or include paths in errors.
pub(super) fn load(path: &Path) -> Result<Vec<u8>, Error> {
    if !recording_path(path) {
        return Err(Error::Recording);
    }
    kestrel_store::read_selected_file(path, MAX_BYTES).map_err(|_| Error::Recording)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn ambiguous_or_remote_names_fail_before_file_access() {
        assert!(recording_path(Path::new("./out/first walk.kstrpl")));
        for name in [
            ".kstrpl",
            "walk.kstrpl/.",
            "walk.kstrpl.txt",
            "../walk.kstrpl",
            "https://example.invalid/walk.kstrpl",
            "//host/share/walk.kstrpl",
            r"\\host\share\walk.kstrpl",
            "C:walk.kstrpl",
            "walk:stream.kstrpl",
        ] {
            assert!(!recording_path(Path::new(name)));
        }
    }

    #[test]
    fn reads_only_selected_bounded_files_and_redacts_failures() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("walk.kstrpl");
        assert_eq!(load(&path), Err(Error::Recording));
        fs::write(&path, b"fixture").unwrap();
        assert_eq!(load(&path).unwrap(), b"fixture");
        fs::File::options()
            .write(true)
            .open(&path)
            .unwrap()
            .set_len(MAX_BYTES as u64 + 1)
            .unwrap();
        assert_eq!(load(&path), Err(Error::Recording));
        let folder = dir.path().join("folder.kstrpl");
        fs::create_dir(&folder).unwrap();
        assert_eq!(load(&folder), Err(Error::Recording));
    }

    #[cfg(unix)]
    #[test]
    fn rejects_file_and_directory_links() {
        use std::os::unix::fs::symlink;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("walk.kstrpl");
        fs::write(&path, b"fixture").unwrap();
        let alias = dir.path().join("alias.kstrpl");
        symlink(&path, &alias).unwrap();
        assert_eq!(load(&alias), Err(Error::Recording));
        let link = dir.path().join("link");
        symlink(dir.path(), &link).unwrap();
        assert_eq!(load(&link.join("walk.kstrpl")), Err(Error::Recording));
    }
}
