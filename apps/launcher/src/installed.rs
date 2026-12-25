//! How this Kestrel got here. A folder can be replaced by Kestrel itself. The others
//! can't be written to, and an AppImage is only there while its launcher runs.
use crate::library::Result;
use std::{
    fs,
    path::{Path, PathBuf},
};

#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    Folder,
    /// The file that the player has.
    AppImage(PathBuf),
    /// Windows replaces it, from the Microsoft Store.
    Store,
    /// The app of a Mac, whose signature covers every file.
    Mac,
}

pub fn kind() -> Kind {
    let var = |name: &str| std::env::var_os(name).map(PathBuf::from);
    kind_of(
        &std::env::current_exe().unwrap_or_default(),
        var("APPDIR"),
        var("APPIMAGE"),
    )
}
/// Programs that an AppImage starts have its variables too, so the place has to fit.
fn kind_of(program: &Path, inside: Option<PathBuf>, image: Option<PathBuf>) -> Kind {
    let within = inside.is_some_and(|i| !i.as_os_str().is_empty() && program.starts_with(i));
    if let Some(image) = image.filter(|i| within && i.is_absolute()) {
        return Kind::AppImage(image);
    }
    let has = |name: &str| {
        let mut parts = program.components();
        parts.any(|p| p.as_os_str().eq_ignore_ascii_case(name))
    };
    if cfg!(windows) && has("WindowsApps") {
        Kind::Store
    } else if cfg!(target_os = "macos")
        && program
            .parent()
            .is_some_and(|p| p.ends_with("Contents/MacOS"))
    {
        Kind::Mac
    } else {
        Kind::Folder
    }
}

/// What starts Kestrel again later, for shortcuts.
pub fn program() -> Result<PathBuf> {
    let program = std::env::current_exe().map_err(|e| e.to_string())?;
    Ok(match kind() {
        Kind::AppImage(image) => image,
        // The folder's name has the version, and this one stays the same.
        Kind::Store => std::env::var_os("LOCALAPPDATA")
            .map(|d| PathBuf::from(d).join("Microsoft/WindowsApps/kestrel-launcher.exe"))
            .ok_or("Could not find your programs.")?,
        Kind::Folder | Kind::Mac => program,
    })
}

/// The add-on for a game that may run longer than this launcher.
pub fn lasting(addon: PathBuf, data: &Path) -> Result<PathBuf> {
    let Kind::AppImage(image) = kind() else {
        return Ok(addon);
    };
    let made = fs::metadata(&image).and_then(|m| m.modified());
    let made = made.map_err(|e| format!("{} can't be read. {e}", image.display()))?;
    let made = made.duration_since(std::time::UNIX_EPOCH);
    let made = made.map_or(0, |d| d.as_millis());
    let name = format!("{}-{made}", crate::update::NOW);
    let from = addon.parent().ok_or("The add-on has no folder.")?;
    keep(from, &data.join("addon"), &name)
        .map(|to| to.join("kestrel.jar"))
        .map_err(|e| format!("The add-on can't be put in {}. {e}", data.display()))
}
/// Copy a folder to `name` in `all`, unless it is there, and remove the older ones.
fn keep(from: &Path, all: &Path, name: &str) -> std::io::Result<PathBuf> {
    let to = all.join(name);
    if to.is_dir() {
        return Ok(to);
    }
    fs::create_dir_all(all)?;
    // A copy that was cut off never gets the name.
    let half = tempfile::tempdir_in(all)?;
    copy(from, &half.path().join("addon"))?;
    fs::rename(half.path().join("addon"), &to)?;
    drop(half);
    for old in fs::read_dir(all)?.flatten().filter(|f| f.path() != to) {
        // A game that still uses one keeps its open files.
        let _ = fs::remove_dir_all(old.path());
    }
    Ok(to)
}
fn copy(from: &Path, to: &Path) -> std::io::Result<()> {
    fs::create_dir_all(to)?;
    for file in fs::read_dir(from)? {
        let file = file?;
        let to = to.join(file.file_name());
        if file.file_type()?.is_dir() {
            copy(&file.path(), &to)?;
        } else {
            fs::copy(file.path(), &to)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_appimage_is_known_by_its_place() {
        let kind = |program: &str, inside: &str| {
            let image = Some("/home/me/Kestrel.AppImage".into());
            kind_of(Path::new(program), Some(inside.into()), image)
        };
        if cfg!(unix) {
            let image = Kind::AppImage("/home/me/Kestrel.AppImage".into());
            assert_eq!(
                kind("/tmp/.mount_K/kestrel-launcher", "/tmp/.mount_K"),
                image
            );
            // Another AppImage started this one, such as a file manager.
            assert_eq!(
                kind("/opt/kestrel/kestrel-launcher", "/tmp/.mount_F"),
                Kind::Folder
            );
            assert_eq!(kind("/opt/kestrel/kestrel-launcher", ""), Kind::Folder);
        }
    }
    #[test]
    fn the_add_on_is_kept_once() {
        let dir = tempfile::tempdir().unwrap();
        let (from, all) = (dir.path().join("from"), dir.path().join("all"));
        fs::create_dir_all(from.join("plugins")).unwrap();
        fs::write(from.join("kestrel.jar"), "1").unwrap();
        fs::write(from.join("plugins/a.wasm"), "a").unwrap();
        let one = keep(&from, &all, "1").unwrap();
        assert_eq!(fs::read(one.join("plugins/a.wasm")).unwrap(), b"a");
        fs::write(from.join("kestrel.jar"), "2").unwrap();
        // A game may be using it, so it isn't written again.
        assert_eq!(
            fs::read(keep(&from, &all, "1").unwrap().join("kestrel.jar")).unwrap(),
            b"1"
        );
        let two = keep(&from, &all, "2").unwrap();
        assert_eq!(fs::read(two.join("kestrel.jar")).unwrap(), b"2");
        assert_eq!(fs::read_dir(&all).unwrap().count(), 1);
    }
}
