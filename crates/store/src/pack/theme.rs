//! Bounded local containers for portable themes. Payload interpretation belongs
//! to the trusted caller. The selected directory tree must stay stable during use.
use super::{
    archive::{Archive, Limits},
    check_component,
};
use crate::{BACKGROUND_LIMIT, Error, Result, disk};
use std::{
    fs,
    io::{Cursor, Write},
    path::Path,
};
use zip::{CompressionMethod, ZipWriter, write::SimpleFileOptions};

const FILES: [(&str, usize); 5] = [
    ("theme.json", 4 << 10),
    ("style.kss", 256 << 10),
    ("preview.png", 4 << 20),
    ("fps.png", BACKGROUND_LIMIT),
    ("keystrokes.png", BACKGROUND_LIMIT),
];
const MAX_EXPANDED: usize = FILES[0].1 + FILES[1].1 + FILES[2].1 + 2 * BACKGROUND_LIMIT;
const LIMITS: Limits = Limits {
    archive: MAX_EXPANDED + (16 << 10),
    entries: FILES.len(),
    expanded: MAX_EXPANDED as u64,
    directory: 4 << 10,
};

/// Bounded theme payloads, before validation of their contents.
#[derive(Debug, PartialEq, Eq)]
pub struct ThemeFiles {
    pub manifest: Vec<u8>,
    pub kss: Vec<u8>,
    pub preview: Option<Vec<u8>>,
    pub fps: Option<Vec<u8>>,
    pub keystrokes: Option<Vec<u8>>,
}

impl ThemeFiles {
    /// Read an explicitly selected directory or a self-contained .ktheme ZIP.
    pub fn read(path: &Path) -> Result<Self> {
        let path = disk::selected(path)?;
        let meta = fs::symlink_metadata(&path)?;
        check_component(&meta)?;
        let mut contents: [Option<Vec<u8>>; FILES.len()] = Default::default();
        if meta.is_dir() {
            for entry in fs::read_dir(&path)? {
                let entry = entry?;
                let name = entry.file_name();
                let index = FILES
                    .iter()
                    .position(|(allowed, _)| name == *allowed)
                    .ok_or(Error::Invalid("Unexpected file in theme directory."))?;
                let meta = fs::symlink_metadata(entry.path())?;
                check_component(&meta)?;
                #[cfg(unix)]
                {
                    use std::os::unix::fs::MetadataExt;
                    if meta.nlink() != 1 {
                        return Err(Error::Invalid(
                            "Hard links are unsupported in theme folders.",
                        ));
                    }
                }
                contents[index] = Some(disk::read(&entry.path(), FILES[index].1)?);
            }
        } else {
            check_extension(&path)?;
            let mut zip = Archive::open_bounded(&path, LIMITS, Some(&FILES))?;
            for ((name, limit), bytes) in FILES.into_iter().zip(&mut contents) {
                *bytes = zip.read(name, limit)?;
            }
        }
        let [manifest, kss, preview, fps, keystrokes] = contents;
        Ok(Self {
            manifest: manifest.ok_or(Error::Invalid("Theme needs theme.json."))?,
            kss: kss.ok_or(Error::Invalid("Theme needs style.kss."))?,
            preview,
            fps,
            keystrokes,
        })
    }

    /// Publish a complete ZIP using exact root names and no external dependencies.
    pub fn write(&self, path: &Path) -> Result<()> {
        check_extension(path)?;
        let contents = [
            Some(self.manifest.as_slice()),
            Some(self.kss.as_slice()),
            self.preview.as_deref(),
            self.fps.as_deref(),
            self.keystrokes.as_deref(),
        ];
        if FILES
            .iter()
            .zip(contents)
            .any(|((_, limit), bytes)| bytes.is_some_and(|bytes| bytes.len() > *limit))
        {
            return Err(Error::TooLarge);
        }
        disk::check_new_file(path)?;
        let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
        let options = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
        for ((name, _), contents) in FILES.into_iter().zip(contents) {
            if let Some(bytes) = contents {
                zip.start_file(name, options)
                    .map_err(|_| Error::Invalid("Could not create theme ZIP."))?;
                zip.write_all(bytes)?;
            }
        }
        let bytes = zip
            .finish()
            .map_err(|_| Error::Invalid("Could not finish theme ZIP."))?
            .into_inner();
        disk::write_new_file(path, &bytes)
    }
}

fn check_extension(path: &Path) -> Result<()> {
    if path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("ktheme"))
    {
        return Ok(());
    }
    Err(Error::Invalid("Choose a .ktheme file."))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> ThemeFiles {
        ThemeFiles {
            manifest: b"manifest payload".to_vec(),
            kss: b"style payload".to_vec(),
            preview: Some(b"preview payload".to_vec()),
            fps: Some(b"fps image".to_vec()),
            keystrokes: Some(b"keys image".to_vec()),
        }
    }

    fn write_zip(path: &Path, files: &[(&str, &[u8])]) {
        let mut zip = ZipWriter::new(fs::File::create(path).unwrap());
        for &(name, bytes) in files {
            let options =
                SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
            if name.ends_with('/') {
                zip.add_directory(name, options).unwrap();
            } else {
                zip.start_file(name, options).unwrap();
                zip.write_all(bytes).unwrap();
            }
        }
        zip.finish().unwrap();
    }

    #[test]
    fn folder_and_archive_preserve_the_same_bounded_payloads() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("theme");
        fs::create_dir(&root).unwrap();
        let path = tmp.path().join("skin.ktheme");
        let expected = fixture();
        fs::write(root.join("theme.json"), &expected.manifest).unwrap();
        fs::write(root.join("style.kss"), &expected.kss).unwrap();
        fs::write(root.join("preview.png"), expected.preview.as_ref().unwrap()).unwrap();
        fs::write(root.join("fps.png"), expected.fps.as_ref().unwrap()).unwrap();
        fs::write(
            root.join("keystrokes.png"),
            expected.keystrokes.as_ref().unwrap(),
        )
        .unwrap();
        expected.write(&path).unwrap();
        assert_eq!(ThemeFiles::read(&root).unwrap(), expected);
        assert_eq!(ThemeFiles::read(&path).unwrap(), expected);
        let compressed = tmp.path().join("compressed.ktheme");
        write_zip(
            &compressed,
            &[
                ("theme.json", &expected.manifest),
                ("style.kss", &expected.kss),
                ("preview.png", expected.preview.as_ref().unwrap()),
                ("fps.png", expected.fps.as_ref().unwrap()),
                ("keystrokes.png", expected.keystrokes.as_ref().unwrap()),
            ],
        );
        assert_eq!(ThemeFiles::read(&compressed).unwrap(), expected);

        let mut no_preview = fixture();
        no_preview.preview = None;
        assert!(no_preview.write(&path).is_err());
        assert_eq!(ThemeFiles::read(&path).unwrap(), expected);
        assert!(no_preview.write(&tmp.path().join("skin.zip")).is_err());
        fs::remove_file(root.join("preview.png")).unwrap();
        let path = tmp.path().join("plain.ktheme");
        no_preview.write(&path).unwrap();
        assert_eq!(ThemeFiles::read(&root).unwrap(), no_preview);
        assert_eq!(ThemeFiles::read(&path).unwrap(), no_preview);
    }

    #[test]
    fn rejects_missing_unexpected_and_oversized_payloads() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("folder");
        fs::create_dir(&root).unwrap();
        let path = tmp.path().join("bad.ktheme");
        fs::write(root.join("theme.json"), []).unwrap();
        write_zip(&path, &[("theme.json", b"")]);
        assert!(ThemeFiles::read(&root).is_err());
        assert!(ThemeFiles::read(&path).is_err());
        fs::write(root.join("style.kss"), []).unwrap();
        fs::create_dir(root.join("extra")).unwrap();
        assert!(ThemeFiles::read(&root).is_err());
        fs::remove_dir(root.join("extra")).unwrap();
        fs::rename(root.join("theme.json"), root.join("manifest")).unwrap();
        fs::rename(root.join("manifest"), root.join("Theme.json")).unwrap();
        assert!(ThemeFiles::read(&root).is_err());
        fs::remove_file(root.join("Theme.json")).unwrap();
        for extra in ["Theme.json", "../theme.json", "x/", "x/y", "extra.txt"] {
            write_zip(
                &path,
                &[("theme.json", b""), ("style.kss", b""), (extra, b"")],
            );
            assert!(ThemeFiles::read(&path).is_err(), "{extra}");
        }
        write_zip(
            &path,
            &[
                ("theme.json", b""),
                ("style.kss", b""),
                ("preview.png", b""),
                ("fps.png", b""),
                ("keystrokes.png", b""),
                ("extra", b""),
            ],
        );
        assert!(matches!(ThemeFiles::read(&path), Err(Error::TooLarge)));
        let large = vec![0; FILES[0].1 + 1];
        fs::write(root.join("theme.json"), &large).unwrap();
        write_zip(&path, &[("theme.json", &large), ("style.kss", b"")]);
        assert!(matches!(ThemeFiles::read(&root), Err(Error::TooLarge)));
        assert!(matches!(ThemeFiles::read(&path), Err(Error::TooLarge)));
        let mut over = fixture();
        over.manifest = large;
        let dest = tmp.path().join("oversize.ktheme");
        assert!(matches!(over.write(&dest), Err(Error::TooLarge)));
        assert!(!dest.exists());

        fs::write(root.join("theme.json"), []).unwrap();
        let large = vec![0; BACKGROUND_LIMIT + 1];
        for name in ["fps.png", "keystrokes.png"] {
            fs::write(root.join(name), &large).unwrap();
            write_zip(
                &path,
                &[("theme.json", b""), ("style.kss", b""), (name, &large)],
            );
            assert!(matches!(ThemeFiles::read(&root), Err(Error::TooLarge)));
            assert!(matches!(ThemeFiles::read(&path), Err(Error::TooLarge)));
            fs::remove_file(root.join(name)).unwrap();
        }
        let over = ThemeFiles {
            fps: Some(large),
            ..fixture()
        };
        assert!(matches!(over.write(&dest), Err(Error::TooLarge)));
        assert!(!dest.exists());
    }

    #[test]
    fn rejects_corrupted_entries_links_and_oversized_archive() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("bad.ktheme");
        fixture().write(&path).unwrap();
        let mut bytes = fs::read(&path).unwrap();
        bytes.push(0);
        fs::write(&path, &bytes).unwrap();
        assert!(ThemeFiles::read(&path).is_err());
        bytes.pop();
        let index = bytes
            .windows(b"preview payload".len())
            .position(|part| part == b"preview payload")
            .unwrap();
        bytes[index] ^= 1;
        fs::write(&path, bytes).unwrap();
        assert!(ThemeFiles::read(&path).is_err());
        let mut zip = ZipWriter::new(fs::File::create(&path).unwrap());
        let options = SimpleFileOptions::default();
        zip.start_file("theme.json", options).unwrap();
        zip.add_symlink("style.kss", "theme.json", options).unwrap();
        zip.finish().unwrap();
        assert!(ThemeFiles::read(&path).is_err());
        fs::File::create(&path)
            .unwrap()
            .set_len((LIMITS.archive + 1) as u64)
            .unwrap();
        assert!(matches!(ThemeFiles::read(&path), Err(Error::TooLarge)));
    }

    #[cfg(unix)]
    #[test]
    fn rejects_redirected_folders_and_linked_files() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("theme");
        fs::create_dir(&root).unwrap();
        fs::write(root.join("theme.json"), []).unwrap();
        let style = root.join("style.kss");
        std::os::unix::fs::symlink("theme.json", &style).unwrap();
        assert!(ThemeFiles::read(&root).is_err());
        fs::remove_file(&style).unwrap();
        fs::hard_link(root.join("theme.json"), &style).unwrap();
        assert!(ThemeFiles::read(&root).is_err());
        let link = tmp.path().join("linked");
        std::os::unix::fs::symlink(&root, &link).unwrap();
        assert!(ThemeFiles::read(&link).is_err());
    }
}
