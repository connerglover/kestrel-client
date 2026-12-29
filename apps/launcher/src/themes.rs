//! Finds and loads themes. The ones that ship with Kestrel have no special powers.
use crate::library::Result;
use kestrel_interface::{Contract, Theme, Value, theme::ENTRY};
use std::{
    collections::BTreeMap,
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
        "sounds",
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
        "newer",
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
        "notice_act",
        "blur",
        "maximized",
        "dropping",
        "backups",
        "backups_broken",
        "backups_gone",
        "restore",
        "profile_names",
        "rules",
        "accounts",
        "places",
        "shots",
        "playing",
        "connections",
        "update",
        "flight",
        "opening",
        "damaged",
        "crash",
        "launch",
        "setup",
        "controls",
        "launchers",
        "import",
        "files",
        "file_kinds",
        "packs",
        "share",
        "shared",
        "versions",
        "adding",
        "making",
        "design",
    ],
    actions: &[
        ("play", 0),
        ("play_safe", 0),
        ("play_with", 1),
        ("join", 1),
        ("world_play", 1),
        ("shot_show", 1),
        ("shortcut", 2),
        ("account_use", 1),
        ("account_remove", 1),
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
        ("rules_use", 1),
        ("rule_set", 5),
        ("rule_remove", 1),
        ("backup_make", 1),
        ("backup_restore", 2),
        ("backup_add", 1),
        ("backup_remove", 1),
        ("backup_look", 2),
        ("backups_open", 0),
        ("damaged_open", 0),
        ("damaged_clear", 0),
        ("crash_clear", 0),
        ("update_look", 0),
        ("update_get", 0),
        ("update_use", 0),
        ("update_back", 0),
        ("update_skip", 1),
        ("report_save", 0),
        ("report_share", 0),
        ("plugin_set", 2),
        ("plugin_reset", 1),
        ("plugin_add", 0),
        ("plugin_remove", 1),
        ("plugin_take", 0),
        ("plugin_leave", 0),
        ("plugin_back", 2),
        ("making_pick", 0),
        ("making_stop", 0),
        ("design_packs", 0),
        ("design_new", 0),
        ("design_open", 1),
        ("design_page", 1),
        ("design_page_add", 1),
        ("design_page_remove", 0),
        ("design_move", 2),
        ("design_put", 8),
        ("design_remove", 1),
        ("design_save", 0),
        ("design_close", 0),
        ("design_file", 0),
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
        ("servers_ask", 0),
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
        ("start_set", 2),
        ("theme_use", 1),
        ("theme_copy", 1),
        ("theme_edit", 0),
        ("themes_open", 0),
        ("log_open", 0),
        ("launch_stop", 0),
        ("launch_find", 1),
        ("launch_show", 1),
        ("launch_copy", 0),
        ("setup_look", 1),
        ("setup_hud", 1),
        ("setup_speed", 0),
        ("speed_use", 0),
        ("setup_done", 0),
        ("import_from", 1),
        ("import_folder", 0),
        ("import_place", 1),
        ("import_copy", 0),
        ("import_stop", 0),
        ("import_clear", 0),
        ("files_show", 1),
        ("files_find", 1),
        ("files_more", 0),
        ("files_open", 0),
        ("packs_find", 1),
        ("packs_more", 0),
        ("packs_update", 0),
        ("pack_get", 1),
        ("file_show", 1),
        ("file_look", 1),
        ("file_open", 1),
        ("file_delete", 1),
        ("file_restore", 1),
        ("tick", 2),
        ("profile_share", 1),
        ("share_save", 0),
        ("share_clear", 0),
        ("theme_share", 1),
        ("shared_add", 0),
        ("shared_take", 0),
        ("shared_clear", 0),
        ("link_open", 1),
        ("notice_act", 0),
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
            "Jersey10-Regular.ttf",
            "Jersey15-Regular.ttf",
            "Jersey-OFL.txt",
            "OFL.txt"
        ),
    ),
    // A second, simpler theme shows in the tests that the launcher isn't tied to one.
    #[cfg(test)]
    (
        "classic",
        "Classic",
        &[("theme.kui", include_bytes!("walk/plain.kui"))],
    ),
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

/// Names of the themes that come with Kestrel.
pub fn shipped() -> impl Iterator<Item = &'static str> {
    SHIPPED.iter().map(|t| t.1)
}
pub fn is_shipped(id: &str) -> bool {
    SHIPPED.iter().any(|t| t.0 == id)
}

/// Whether the files of a theme that isn't in the themes folder work here.
pub fn try_out(files: &BTreeMap<String, Vec<u8>>) -> Result<()> {
    let read = |name: &str| {
        let file = files.get(name).cloned();
        file.ok_or_else(|| io::ErrorKind::NotFound.into())
    };
    if Theme::load(read, CONTRACT)?.has_screen(SCREEN) {
        Ok(())
    } else {
        Err(format!("It has no screen called {SCREEN}."))
    }
}
/// Put a theme in the themes folder, under a name nothing else has, and return
/// its id.
pub fn install(root: &Path, name: &str, files: &BTreeMap<String, Vec<u8>>) -> Result<String> {
    try_out(files)?;
    let failed = |e: io::Error| format!("Could not add the theme. {e}");
    let base = open_folder(root).map_err(failed)?;
    let odd = |c: char| {
        if c.is_alphanumeric() || " -_".contains(c) {
            c
        } else {
            ' '
        }
    };
    let plain: String = name.chars().map(odd).take(60).collect();
    let plain = Some(plain.trim())
        .filter(|n| !n.is_empty())
        .unwrap_or("Theme");
    let staged = tempfile::Builder::new()
        .prefix(".new-")
        .tempdir_in(&base)
        .map_err(failed)?;
    for (name, bytes) in files {
        let to = staged.path().join(name);
        fs::create_dir_all(to.parent().unwrap_or(&base)).map_err(failed)?;
        fs::write(to, bytes).map_err(failed)?;
    }
    let place = kestrel_store::import::free_name(&base, plain);
    fs::rename(staged.path(), &place).map_err(failed)?;
    // It has moved, so there is nothing left to clean up.
    let _ = staged.keep();
    let name = place.file_name().unwrap_or_default().to_string_lossy();
    Ok(format!("my/{name}"))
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
            ("own", id.starts_with("my/").into()),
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
