//! Explicit local resource selection. No discovery, extraction, execution or remote assets.
//! Use a trusted, stable local directory during selection. Reopen for each reload.
mod archive;
mod theme;
use crate::{Error, Result, disk};
use archive::Archive;
use serde::Deserialize;
use std::{
    fs,
    io::ErrorKind,
    path::{Path, PathBuf},
};
pub use theme::ThemeFiles;

const MAX_STACK: usize = 16;
const MAX_ARCHIVES: u64 = 128 << 20;
const MAX_METADATA: usize = 64 << 10;
const MAX_TEXTURE: usize = 4 << 20;

pub(crate) fn valid_path(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 512
        && name.split('/').count() <= 24
        && name.split('/').all(|part| {
            let stem = part
                .split('.')
                .next()
                .unwrap_or_default()
                .trim_end()
                .to_ascii_uppercase();
            !part.is_empty()
                && part.len() <= 160
                && !part.ends_with(['.', ' '])
                && !matches!(
                    stem.as_str(),
                    "CON" | "AUX" | "PRN" | "NUL" | "CLOCK$" | "CONIN$" | "CONOUT$"
                )
                && !matches!(
                    stem.as_bytes(),
                    [b'C', b'O', b'M', b'0'..=b'9'] | [b'L', b'P', b'T', b'0'..=b'9']
                )
                && part
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"._- +()".contains(&b))
        })
}

fn check_component(meta: &fs::Metadata) -> Result<()> {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if meta.file_attributes() & 0x400 != 0 {
            return Err(Error::Invalid("Redirected pack path."));
        }
    }
    if meta.is_symlink() || !(meta.is_dir() || meta.is_file()) {
        return Err(Error::Invalid("Unsupported pack path."));
    }
    Ok(())
}

enum Source {
    Folder(PathBuf),
    Zip(Box<Archive>),
}
impl Source {
    fn read(&mut self, name: &str, limit: usize) -> Result<Option<Vec<u8>>> {
        match self {
            Self::Zip(z) => z.read(name, limit),
            Self::Folder(root) => {
                let mut path = root.clone();
                check_component(&fs::symlink_metadata(&path)?)?;
                for component in name.split('/') {
                    path.push(component);
                    match fs::symlink_metadata(&path) {
                        Ok(meta) => check_component(&meta)?,
                        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
                        Err(e) => return Err(e.into()),
                    }
                }
                disk::read(&path, limit).map(Some)
            }
        }
    }
}

#[derive(Deserialize)]
struct Metadata {
    pack: Pack,
}
#[derive(Deserialize)]
struct Pack {
    pack_format: u32,
}

/// Layer zero is the first override. A base, if present, comes last.
pub struct Stack {
    sources: Vec<Source>,
}

pub struct Texture {
    pub bytes: Vec<u8>,
    /// Only a sidecar in the selected PNG's own layer can affect playback.
    pub metadata: Option<Vec<u8>>,
    pub layer: usize,
}

impl Stack {
    /// Supply overrides from highest priority to lowest. Only the explicit
    /// base folder (the parent of assets/) may omit the format-1 manifest.
    pub fn open(base: Option<&Path>, overrides: &[PathBuf]) -> Result<Self> {
        Self::open_checked(base, overrides, || Ok(()))
    }

    /// Like [`Self::open`], with a cancellation check before opening each
    /// override and the optional base. An in-progress read or ZIP index
    /// finishes before the next check. An empty stack needs no checks.
    pub fn open_checked(
        base: Option<&Path>,
        overrides: &[PathBuf],
        mut check: impl FnMut() -> Result<()>,
    ) -> Result<Self> {
        if overrides.len() > MAX_STACK {
            return Err(Error::TooLarge);
        }
        let mut sources = Vec::new();
        let mut budget = MAX_ARCHIVES;
        for (i, path) in overrides
            .iter()
            .map(PathBuf::as_path)
            .chain(base)
            .enumerate()
        {
            check()?;
            let base = i == overrides.len();
            if path
                .components()
                .any(|c| c == std::path::Component::ParentDir)
            {
                return Err(Error::Invalid("Select a direct local pack path."));
            }
            let path = disk::local_path(path)?;
            let meta = fs::symlink_metadata(&path)?;
            check_component(&meta)?;
            let mut source = if meta.is_dir() {
                Source::Folder(path)
            } else if !base
                && path
                    .extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("zip"))
            {
                budget = budget.checked_sub(meta.len()).ok_or(Error::TooLarge)?;
                Source::Zip(Box::new(Archive::open(&path)?))
            } else {
                return Err(Error::Invalid("Choose a resource folder or ZIP."));
            };
            if !base {
                let manifest = source
                    .read("pack.mcmeta", MAX_METADATA)?
                    .ok_or(Error::Invalid(
                        "Resource pack needs pack.mcmeta at the root.",
                    ))?;
                let data: Metadata = serde_json::from_slice(&manifest)
                    .map_err(|_| Error::Invalid("Invalid pack.mcmeta."))?;
                if data.pack.pack_format != 1 {
                    return Err(Error::Invalid("Expected resource pack format 1."));
                }
            }
            sources.push(source);
        }
        Ok(Self { sources })
    }

    /// Look up a PNG and its optional metadata. Pass a domain and logical name such as
    /// ("minecraft", "font/ascii"). A corrupt override fails the reload.
    pub fn texture(&mut self, domain: &str, key: &str) -> Result<Option<Texture>> {
        if domain.is_empty()
            || key.is_empty()
            || domain.len() > 64
            || key.len() > 400
            || domain.contains('/')
            || ![domain, key].iter().all(|s| {
                s.bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"_-./".contains(&b))
            })
            || !valid_path(domain)
            || !valid_path(key)
        {
            return Err(Error::Invalid("Invalid texture identifier."));
        }
        let name = format!("assets/{domain}/textures/{key}.png");
        if !valid_path(&name) {
            return Err(Error::Invalid("Invalid texture path."));
        }
        for (layer, source) in self.sources.iter_mut().enumerate() {
            if let Some(bytes) = source.read(&name, MAX_TEXTURE)? {
                let metadata = source.read(&format!("{name}.mcmeta"), MAX_METADATA)?;
                return Ok(Some(Texture {
                    bytes,
                    metadata,
                    layer,
                }));
            }
        }
        Ok(None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fixture(root: &Path, format: u32) {
        fs::create_dir_all(root.join("assets/minecraft/textures/blocks")).unwrap();
        fs::write(
            root.join("pack.mcmeta"),
            format!(r#"{{"pack":{{"pack_format":{format}}}}}"#),
        )
        .unwrap();
    }

    #[test]
    fn cancelled_open_stops_before_the_next_layer() {
        let dir = tempfile::tempdir().unwrap();
        let valid = dir.path().join("valid");
        fixture(&valid, 1);
        let broken = dir.path().join("broken.zip");
        fs::write(&broken, b"invalid archive").unwrap();
        let missing = dir.path().join("missing-base");
        for (overrides, stop) in [
            (vec![broken.clone()], 1),
            (vec![valid.clone(), broken], 2),
            (vec![valid.clone(), valid], 3),
        ] {
            // Without cancellation each stack reaches a broken ZIP or
            // missing base. The caller's error must win before that I/O.
            assert!(Stack::open(Some(&missing), &overrides).is_err());
            let mut checks = 0;
            let result = Stack::open_checked(Some(&missing), &overrides, || {
                checks += 1;
                if checks == stop {
                    return Err(Error::Conflict);
                }
                Ok(())
            });
            assert!(matches!(result, Err(Error::Conflict)));
            assert_eq!(checks, stop);
        }
    }

    #[test]
    fn opening_checks_exactly_once_per_layer_after_validating_the_count() {
        let dir = tempfile::tempdir().unwrap();
        fixture(dir.path(), 1);
        let layers = vec![dir.path().to_path_buf(); MAX_STACK + 1];
        let mut checks = 0;
        let mut check = || {
            checks += 1;
            Ok(())
        };
        Stack::open_checked(None, &[], &mut check).unwrap();
        assert!(matches!(
            Stack::open_checked(None, &layers, &mut check),
            Err(Error::TooLarge)
        ));
        Stack::open_checked(Some(dir.path()), &layers[..MAX_STACK], check).unwrap();
        assert_eq!(checks, MAX_STACK + 1);
    }

    #[test]
    fn first_matching_layer_and_fallback() {
        let dir = tempfile::tempdir().unwrap();
        let base = dir.path().join("base");
        let pack = dir.path().join("pack");
        let file = "assets/minecraft/textures/blocks/stone.png";
        fixture(&base, 1);
        fixture(&pack, 1);
        fs::remove_file(base.join("pack.mcmeta")).unwrap();
        fs::write(base.join(file), b"default").unwrap();
        fs::write(base.join(format!("{file}.mcmeta")), b"base metadata").unwrap();
        fs::write(pack.join(file), b"override").unwrap();
        let mut stack = Stack::open(Some(&base), std::slice::from_ref(&pack)).unwrap();
        let chosen = stack.texture("minecraft", "blocks/stone").unwrap().unwrap();
        assert!(chosen.metadata.is_none());
        assert_eq!((chosen.layer, chosen.bytes), (0, b"override".to_vec()));
        assert!(stack.texture("minecraft", "blocks/dirt").unwrap().is_none());
        fs::remove_file(pack.join(file)).unwrap();
        fs::write(pack.join(format!("{file}.mcmeta")), b"unrelated").unwrap();
        let chosen = stack.texture("minecraft", "blocks/stone").unwrap().unwrap();
        assert_eq!(chosen.metadata.unwrap(), b"base metadata");
        assert_eq!((chosen.layer, chosen.bytes), (1, b"default".to_vec()));
        fs::File::create(pack.join(file))
            .unwrap()
            .set_len(MAX_TEXTURE as u64 + 1)
            .unwrap();
        assert!(matches!(
            stack.texture("minecraft", "blocks/stone"),
            Err(Error::TooLarge)
        ));
    }
    #[test]
    fn validate_names_and_format_before_loading() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().to_owned();
        fixture(&path, 2);
        assert!(Stack::open(None, std::slice::from_ref(&path)).is_err());
        fixture(&path, 1);
        assert!(Stack::open(None, &vec![path.clone(); 17]).is_err());
        let mut stack = Stack::open(None, &[path]).unwrap();
        for name in [
            "a/../outside",
            "C:/windows",
            "x:stream",
            "NUL",
            "aux.test",
            "x/./y",
            "/root",
            "a//b",
            "a\\b",
            "x/COM1.png",
            "trailing.",
        ] {
            assert!(!valid_path(name), "{name}");
            assert!(stack.texture("minecraft", name).is_err());
        }
        assert!(stack.texture("foo/bar", "font/ascii").is_err());
    }
}
