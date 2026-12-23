//! Finds and loads themes. The ones that ship with Kestrel have no special powers.
use crate::library::Result;
use kestrel_interface::{Contract, Theme, Value, theme::ENTRY};
use std::{
    fs, io,
    path::{Path, PathBuf},
    time::SystemTime,
};

pub const DEFAULT: &str = "kestrel";
pub const SCREEN: &str = "launcher";

pub const CONTRACT: Contract = Contract {
    data: &[
        "dark",
        "calm",
        "player",
        "account",
        "profile",
        "profiles",
        "plugins",
        "sources",
        "sources_busy",
        "listening",
        "servers",
        "client",
        "build",
        "builds",
        "settings",
        "themes",
        "running",
        "download",
        "news",
        "news_state",
        "desktop",
        "notice",
        "notice_log",
        "blur",
        "maximized",
        "backups",
        "backups_broken",
        "backups_gone",
        "restore",
        "profile_names",
        "accounts",
        "damaged",
        "crash",
    ],
    actions: &[
        ("play", 0),
        ("play_safe", 0),
        ("join", 1),
        ("profile_use", 1),
        ("profile_step", 1),
        ("profile_add", 1),
        ("profile_new", 1),
        ("profile_duplicate", 2),
        ("profile_rename", 2),
        ("profile_remove", 1),
        ("profile_erase", 1),
        ("profile_account", 2),
        ("profile_copy", 3),
        ("hud_reset", 1),
        ("backup_make", 1),
        ("backup_restore", 2),
        ("backup_add", 1),
        ("backup_remove", 1),
        ("backup_look", 2),
        ("backups_open", 0),
        ("damaged_open", 0),
        ("damaged_clear", 0),
        ("crash_clear", 0),
        ("plugin_set", 2),
        ("plugin_reset", 1),
        ("plugin_add", 0),
        ("plugin_remove", 1),
        ("source_add", 1),
        ("source_remove", 1),
        ("source_refresh", 0),
        ("source_get", 2),
        ("option_press", 1),
        ("option_choose", 2),
        ("option_slide", 2),
        ("option_type", 2),
        ("option_reset", 1),
        ("key_listen", 1),
        ("server_add", 2),
        ("server_remove", 1),
        ("client_use", 1),
        ("build_add", 0),
        ("build_use", 1),
        ("build_remove", 1),
        ("build_options", 2),
        ("build_terminal", 2),
        ("sign_in", 0),
        ("sign_out", 0),
        ("sign_cancel", 0),
        ("player_set", 1),
        ("setting", 2),
        ("theme_use", 1),
        ("theme_copy", 1),
        ("theme_edit", 0),
        ("themes_open", 0),
        ("log_open", 0),
        ("link_open", 1),
        ("notice_clear", 0),
        ("window_minimize", 0),
        ("window_maximize", 0),
        ("window_close", 0),
    ],
};

type Files = &'static [(&'static str, &'static [u8])];
macro_rules! files {
    ($folder:literal, $($name:literal),+) => {
        &[$(($name, include_bytes!(concat!("../../../themes/", $folder, "/", $name)))),+]
    };
}
const SHIPPED: &[(&str, &str, Files)] = &[
    (
        "kestrel",
        "Kestrel",
        files!(
            "kestrel",
            "theme.kui",
            "Manrope.ttf",
            "OFL.txt",
            "valley.jpg"
        ),
    ),
    ("classic", "Classic", files!("classic", "theme.kui")),
];

fn folder(root: &Path) -> PathBuf {
    root.join("themes")
}
pub use kestrel_store::own::theme_folder as location;

/// What players call a theme.
pub fn name(id: &str) -> &str {
    let shipped = SHIPPED.iter().find(|t| t.0 == id);
    shipped.map_or(id.strip_prefix("my/").unwrap_or(id), |t| t.1)
}

pub fn load(root: &Path, id: &str) -> Result<Theme> {
    let theme = if let Some(path) = location(root, id) {
        Theme::from_folder(&path, CONTRACT)
    } else {
        let files = SHIPPED.iter().find(|t| t.0 == id);
        let (_, _, files) = files.ok_or("That theme is no longer there.")?;
        Theme::load(
            |name| {
                let file = files.iter().find(|f| f.0 == name);
                file.map(|f| f.1.to_vec())
                    .ok_or_else(|| io::ErrorKind::NotFound.into())
            },
            CONTRACT,
        )
    }?;
    if !theme.has_screen(SCREEN) {
        return Err(format!("This theme has no screen called {SCREEN}."));
    }
    Ok(theme)
}

/// The file of the theme that a personal copy started from, if its name tells.
pub fn origin(id: &str) -> Option<&'static str> {
    let name = id.strip_prefix("my/")?;
    let shipped = SHIPPED.iter().find(|t| name.starts_with(t.0))?;
    let file = shipped.2.iter().find(|f| f.0 == ENTRY)?;
    std::str::from_utf8(file.1).ok()
}

pub fn list(root: &Path, current: &str) -> Value {
    let entry = |id: &str, name: &str, note: &str| {
        Value::map([
            ("id", id.into()),
            ("name", name.into()),
            ("note", note.into()),
            ("here", (id == current).into()),
        ])
    };
    let mut names: Vec<String> = fs::read_dir(folder(root))
        .into_iter()
        .flatten()
        .flatten()
        .filter(|f| f.path().join(ENTRY).is_file())
        .filter_map(|f| f.file_name().into_string().ok())
        .filter(|n| location(root, &format!("my/{n}")).is_some())
        .collect();
    names.sort_by_key(|n| n.to_lowercase());
    names.truncate(100);
    SHIPPED
        .iter()
        .map(|t| entry(t.0, t.1, "Comes with Kestrel"))
        .chain(
            names
                .iter()
                .map(|n| entry(&format!("my/{n}"), n, "In your themes folder")),
        )
        .collect()
}

pub fn open_folder(root: &Path) -> io::Result<PathBuf> {
    let path = folder(root);
    fs::create_dir_all(&path)?;
    Ok(path)
}

/// Copy a theme into the themes folder and return the copy's id.
pub fn copy(root: &Path, id: &str) -> Result<String> {
    let failed = |e: io::Error| format!("Could not copy the theme. {e}");
    let base = open_folder(root).map_err(failed)?;
    let plain = id.strip_prefix("my/").unwrap_or(id);
    let name = (1..1000)
        .map(|n| match n {
            1 => format!("{plain} copy"),
            n => format!("{plain} copy {n}"),
        })
        .find(|n| !base.join(n).exists())
        .ok_or("There are too many copies of this theme.")?;
    let target = base.join(&name);
    if let Some(source) = location(root, id) {
        copy_files(&source, &target, 0).map_err(failed)?;
    } else {
        let files = SHIPPED.iter().find(|t| t.0 == id);
        let (_, _, files) = files.ok_or("That theme is no longer there.")?;
        fs::create_dir(&target).map_err(failed)?;
        for (name, bytes) in *files {
            fs::write(target.join(name), bytes).map_err(failed)?;
        }
    }
    Ok(format!("my/{name}"))
}
fn copy_files(from: &Path, to: &Path, depth: usize) -> io::Result<()> {
    fs::create_dir(to)?;
    for entry in fs::read_dir(from)?.take(500) {
        let entry = entry?;
        let kind = entry.file_type()?;
        if kind.is_file() {
            fs::copy(entry.path(), to.join(entry.file_name()))?;
        } else if kind.is_dir() && depth < 4 {
            copy_files(&entry.path(), &to.join(entry.file_name()), depth + 1)?;
        }
    }
    Ok(())
}

/// Changes whenever a file in the theme's folder does.
pub fn stamp(path: &Path) -> Vec<(PathBuf, u64, Option<SystemTime>)> {
    let mut out = Vec::new();
    let mut folders = vec![path.to_path_buf()];
    while let Some(next) = folders.pop() {
        for entry in fs::read_dir(next).into_iter().flatten().flatten() {
            let Ok(meta) = entry.metadata() else { continue };
            if meta.is_dir() && folders.len() < 20 {
                folders.push(entry.path());
            } else if out.len() < 500 {
                out.push((entry.path(), meta.len(), meta.modified().ok()));
            }
        }
    }
    out.sort();
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shipped_themes_load_like_any_other() {
        let dir = tempfile::tempdir().unwrap();
        for (id, name, _) in SHIPPED {
            assert_eq!(load(dir.path(), id).map(|t| t.name).unwrap(), *name);
            let copy = copy(dir.path(), id).unwrap();
            assert_eq!(load(dir.path(), &copy).map(|t| t.name).unwrap(), *name);
        }
        assert_eq!(list(dir.path(), "kestrel").list().len(), 4);
        assert_eq!(
            copy(dir.path(), "my/classic copy").unwrap(),
            "my/classic copy copy"
        );
    }

    #[test]
    fn themes_cannot_leave_their_folder() {
        let dir = tempfile::tempdir().unwrap();
        for id in ["my/../x", "my/", "my/a/b", "my/..", "missing"] {
            assert!(load(dir.path(), id).is_err(), "{id}");
        }
        let theme = open_folder(dir.path()).unwrap().join("bad");
        fs::create_dir(&theme).unwrap();
        fs::write(dir.path().join("secret.png"), b"x").unwrap();
        for path in ["../../secret.png", "C:/x.png", "/x.png", "a\\\\b.png"] {
            let source = format!(
                "theme {{ api: 1 name: \"Bad\" }} screen launcher {{ image {{ source: \"{path}\" }} }}"
            );
            fs::write(theme.join(ENTRY), source).unwrap();
            let error = load(dir.path(), "my/bad").err().unwrap();
            assert!(error.contains("inside the theme folder"), "{error}");
        }
    }
}
