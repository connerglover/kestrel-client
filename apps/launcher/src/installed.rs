//! How this Kestrel got here. A folder can be replaced by Kestrel itself. The others
//! can't be written to. The files in an AppImage stay until both the launcher and a game
//! that it started are closed.
use crate::library::Result;
use std::path::{Path, PathBuf};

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
}
