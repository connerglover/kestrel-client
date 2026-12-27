//! Profiles and themes as single files that people send each other. They hold
//! settings, pictures and fonts, and never accounts, addresses or programs.
//!
//! ```text
//! kestrel.json      what the file is, its name and its parts
//! options.txt  kestrel-options.json  hud.kui  game.kui      of a profile
//! theme/...         a theme's folder
//! ```
use crate::{Error, Result, own::Files, own::Part};
use serde::{Deserialize, Serialize};
use serde_json::Value as Json;
use std::{
    collections::BTreeMap,
    fs,
    io::{Cursor, Read, Write},
    path::Path,
};

pub const PROFILE: &str = "kprofile";
pub const THEME: &str = "ktheme";
const ABOUT: &str = "kestrel.json";
const ENTRY: &str = "theme.kui";
const MOST: usize = 400;
/// Largest file, and largest size of everything together.
const FILE: u64 = 32 << 20;
const ALL: u64 = 128 << 20;
const TEXT: u64 = 4 << 20;
const KINDS: [&str; 8] = ["kui", "ttf", "otf", "png", "jpg", "jpeg", "txt", "md"];
const BAD: Error =
    Error::Invalid("It isn't a Kestrel profile or theme, or it is damaged. Nothing was changed.");

#[derive(Serialize, Deserialize)]
struct About {
    /// `profile` or `theme`.
    kestrel: String,
    schema: u32,
    name: String,
    #[serde(default)]
    parts: Vec<String>,
    /// A shipped theme's id. An own one is in the file instead.
    #[serde(default)]
    theme: String,
    #[serde(default)]
    theme_name: String,
    #[serde(default)]
    light: bool,
    #[serde(default)]
    plugins: BTreeMap<String, String>,
    #[serde(default)]
    choices: Json,
}

/// What one of these files holds.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shared {
    pub name: String,
    pub whole: bool,
    pub game: bool,
    pub look: bool,
    pub hud: bool,
    pub(crate) files: Files,
    /// The theme's id. For one that is in the file, only its name counts.
    pub theme: Option<String>,
    pub light: bool,
    /// What a theme in the file is called.
    pub theme_name: String,
    pub theme_files: Files,
    /// Names of the plugins that are on, by id, and how they are set.
    pub plugins: Option<(BTreeMap<String, String>, Json)>,
}
impl Shared {
    /// A theme by itself.
    pub fn of_theme(name: &str, theme_files: Files) -> Self {
        Self {
            name: name.into(),
            theme: Some(String::new()),
            theme_files,
            ..Self::default()
        }
    }
    pub fn parts(&self) -> Vec<Part> {
        let all = [
            (Part::Game, self.game),
            (Part::Look, self.look),
            (Part::Hud, self.hud),
        ];
        all.into_iter().filter(|p| p.1).map(|p| p.0).collect()
    }
    pub fn facts(&self) -> crate::own::Facts {
        crate::own::facts(&self.files)
    }
    /// The shader pack that its look needs, if it isn't Kestrel's.
    pub fn pack(&self) -> String {
        crate::own::pack_of(&self.files)
    }
    pub fn theme_bytes(&self) -> u64 {
        self.theme_files.values().map(|b| b.len() as u64).sum()
    }
}

fn good_path(name: &str) -> bool {
    let end = name.rsplit_once('.').map(|e| e.1.to_ascii_lowercase());
    valid_path(name) && name.split('/').count() <= 5 && end.is_some_and(|e| KINDS.contains(&&*e))
}

/// The files of a theme's folder that can be shared. Others stay behind.
pub fn theme_files(folder: &Path) -> Result<Files> {
    fn gather(at: &Path, before: &str, out: &mut Files, size: &mut u64) -> Result<()> {
        for entry in fs::read_dir(at)? {
            let entry = entry?;
            let meta = entry.metadata()?;
            let name = format!("{before}{}", entry.file_name().to_string_lossy());
            if meta.is_dir() && name.split('/').count() < 5 {
                gather(&entry.path(), &format!("{name}/"), out, size)?;
            } else if meta.is_file() && good_path(&name) {
                *size += meta.len();
                if out.len() >= MOST || *size > ALL {
                    return Err(Error::TooLarge);
                }
                out.insert(name, crate::disk::read(&entry.path(), FILE as usize)?);
            }
        }
        Ok(())
    }
    let (mut out, mut size) = (Files::new(), 0);
    gather(folder, "", &mut out, &mut size)?;
    if !out.contains_key(ENTRY) {
        return Err(Error::Invalid("This theme has no theme.kui."));
    }
    Ok(out)
}

pub fn write(shared: &Shared) -> Result<Vec<u8>> {
    let failed = |_| Error::Invalid("Could not put the file together.");
    let parts = [
        ("game", shared.game),
        ("look", shared.look),
        ("hud", shared.hud),
        ("theme", shared.theme.is_some()),
        ("plugins", shared.plugins.is_some()),
    ];
    let parts = parts.iter().filter(|p| p.1).map(|p| p.0.to_string());
    let (plugins, choices) = shared.plugins.clone().unwrap_or_default();
    let kind = if shared.whole { "profile" } else { "theme" };
    let about = About {
        kestrel: kind.into(),
        schema: 1,
        name: shared.name.clone(),
        parts: parts.collect(),
        theme: shared.theme.clone().unwrap_or_default(),
        theme_name: shared.theme_name.clone(),
        light: shared.light,
        plugins,
        choices,
    };
    let about = serde_json::to_vec_pretty(&about)
        .map_err(|_| Error::Invalid("Could not put the file together."))?;
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let how = zip::write::SimpleFileOptions::default();
    let own = shared.files.iter().map(|(n, b)| (n.clone(), b));
    let theme = shared.theme_files.iter();
    let theme = theme.map(|(n, b)| (format!("theme/{n}"), b));
    for (name, bytes) in std::iter::once((ABOUT.into(), &about))
        .chain(own)
        .chain(theme)
    {
        zip.start_file(name, how).map_err(failed)?;
        zip.write_all(bytes)?;
    }
    Ok(zip.finish().map_err(failed)?.into_inner())
}

/// Read a file that someone sent. Everything in it has to be as expected.
pub fn read(path: &Path) -> Result<Shared> {
    let bytes = crate::disk::read(path, ALL as usize).map_err(|e| match e {
        Error::Io(e) => Error::Io(e),
        _ => BAD,
    })?;
    let mut zip = zip::ZipArchive::new(Cursor::new(&bytes[..])).map_err(|_| BAD)?;
    if zip.len() > MOST + 8 {
        return Err(BAD);
    }
    let (mut files, mut theme_files) = (Files::new(), Files::new());
    let (mut about, mut size) = (None, 0);
    for i in 0..zip.len() {
        let entry = zip.by_index(i).map_err(|_| BAD)?;
        if entry.is_dir() {
            continue;
        }
        let name = entry.name().map_err(|_| BAD)?.into_owned();
        let picture = crate::own::is_picture(&name);
        let limit = if picture || name.starts_with("theme/") {
            FILE
        } else {
            TEXT
        };
        let mut bytes = Vec::new();
        // The size it claims can be wrong, so count what comes out.
        entry
            .take(limit + 1)
            .read_to_end(&mut bytes)
            .map_err(|_| BAD)?;
        size += bytes.len() as u64;
        if bytes.len() as u64 > limit || size > ALL {
            return Err(BAD);
        }
        if name == ABOUT {
            about = Some(serde_json::from_slice::<About>(&bytes).map_err(|_| BAD)?);
        } else if let Some(name) = name.strip_prefix("theme/").filter(|n| good_path(n)) {
            theme_files.insert(name.into(), bytes);
        } else if picture || crate::own::SHARED_FILES.contains(&&*name) {
            files.insert(name, bytes);
        } else {
            return Err(BAD);
        }
    }
    let about = about.ok_or(BAD)?;
    if about.schema != 1 {
        return Err(Error::Invalid(
            "It comes from a newer Kestrel. Update Kestrel to add it.",
        ));
    }
    let has = |part: &str| about.parts.iter().any(|p| p == part);
    let whole = about.kestrel == "profile";
    let odd = |c: char| c.is_control() || "/\\:*?\"<>|".contains(c);
    let name: String = about.name.chars().filter(|c| !odd(*c)).take(36).collect();
    let name = name.trim().trim_end_matches('.').to_string();
    let own_theme = theme_files.contains_key(ENTRY);
    let theme_named = !about.theme.is_empty() && !about.theme.starts_with("my/");
    let texts = files.iter().chain(&theme_files);
    let mut texts = texts.filter(|f| f.0.ends_with(".kui"));
    if !(whole || about.kestrel == "theme")
        || name.is_empty()
        || (!whole && !own_theme)
        || (has("theme") && !own_theme && !theme_named)
        || about.plugins.len() > 500
        || texts.any(|f| std::str::from_utf8(f.1).is_err())
    {
        return Err(BAD);
    }
    crate::own::clean(&mut files).map_err(|_| BAD)?;
    let plain = |t: &String| t.chars().count() <= 80 && !t.chars().any(char::is_control);
    let mut plugins = about.plugins;
    plugins.retain(|id, name| plain(id) && plain(name));
    Ok(Shared {
        name,
        whole,
        game: whole && has("game"),
        look: whole && has("look"),
        hud: whole && has("hud"),
        files,
        theme: (!whole || has("theme")).then_some(if own_theme {
            String::new()
        } else {
            about.theme
        }),
        light: about.light,
        theme_name: about.theme_name,
        theme_files,
        plugins: (whole && has("plugins")).then_some((plugins, about.choices)),
    })
}

/// Whether every system can have a file with this path.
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::own::{Look, Own};
    use serde_json::json;

    #[test]
    fn a_name_that_could_leave_its_folder_is_refused() {
        assert!(valid_path("theme/fonts/A b-1.ttf"));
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
        }
    }

    fn start(root: &Path) -> Own {
        let game = root.join("game");
        let look = Look::new("kestrel", false);
        let list = [(1, "Default"), (2, "Other")];
        let own = Own::open(root, &game, &list, 1, &look, |_| Json::Null).unwrap();
        own.0
    }
    fn zipped(files: &[(&str, &[u8])]) -> Vec<u8> {
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        for (name, bytes) in files {
            let how = zip::write::SimpleFileOptions::default();
            zip.start_file(*name, how).unwrap();
            zip.write_all(bytes).unwrap();
        }
        zip.finish().unwrap().into_inner()
    }

    #[test]
    fn a_profile_arrives_with_its_parts_and_nothing_private() {
        let dir = tempfile::tempdir().unwrap();
        let own = start(dir.path());
        let put = |name: &str, text: &str| fs::write(own.folder(1).join(name), text).unwrap();
        put(
            "options.txt",
            "fov:0.5\nkey_key.jump:34\nkey_Quick menu:60\nlastServer:secret.example\nresourcePacks:[\"C:/secret\"]\nmod.key:secret\n",
        );
        put(
            "kestrel-options.json",
            r#"{"schema":1,"game":{"calm":true},"preset":"balanced","shader":{"fov":90,"rays":true},"recent":["secret"],"secret":"secret"}"#,
        );
        put("hud.kui", "tidy");
        put("frame.png", "a picture");
        put(
            "profile.json",
            r#"{"schema":1,"theme":"kestrel","account":{"id":"secret","name":"secret"}}"#,
        );
        let mut shared = own.share(1, &[Part::Game, Part::Look, Part::Hud]).unwrap();
        shared.name = "Clutch: settings".into();
        shared.theme = Some("classic".into());
        shared.plugins = Some((
            BTreeMap::from([("zoom".into(), "Zoom".into())]),
            json!({"on": {"zoom": true}}),
        ));
        let bytes = write(&shared).unwrap();
        let file = dir.path().join("a.kprofile");
        fs::write(&file, &bytes).unwrap();
        let got = read(&file).unwrap();
        for text in got.files.values() {
            assert!(!String::from_utf8_lossy(text).contains("secret"));
        }
        assert_eq!(
            (&*got.name, got.theme.as_deref()),
            ("Clutch settings", Some("classic"))
        );
        assert_eq!((got.facts().fov, got.facts().keys), (90., 2));
        own.take_shared(2, &got, &[Part::Look, Part::Hud]).unwrap();
        // The HUD's pictures come along, and back out of a backup.
        assert!(own.folder(2).join("frame.png").is_file());
        let facts = own.facts(2).unwrap();
        assert_eq!(
            (facts.fov, &*facts.look, facts.hud),
            (70., "Enhanced 2", true)
        );
        own.take_shared(2, &got, &got.parts()).unwrap();
        assert_eq!(own.facts(2).unwrap().fov, 90.);
        assert!(got.plugins.is_some() && got.pack().is_empty());

        // Only what was chosen is in the file.
        let less = own.share(1, &[Part::Hud]).unwrap();
        assert_eq!(
            less.files.keys().collect::<Vec<_>>(),
            ["frame.png", "hud.kui"]
        );
        let camera = own.share(1, &[Part::Look]).unwrap();
        let text = String::from_utf8_lossy(&camera.files["kestrel-options.json"]).into_owned();
        assert!(text.contains("rays") && !text.contains("fov") && !text.contains("calm"));
    }

    #[test]
    fn odd_files_are_refused() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("a.kprofile");
        let about = |kind: &str| {
            json!({"kestrel": kind, "schema": 1, "name": "X", "parts": ["hud", "theme"], "theme": "classic"})
                .to_string()
        };
        let (profile, theme) = (about("profile"), about("theme"));
        let profile = profile.as_bytes();
        let good = zipped(&[(ABOUT, profile), ("hud.kui", b"x")]);
        fs::write(&file, &good).unwrap();
        assert!(read(&file).is_ok());
        let newer = br#"{"kestrel":"profile","schema":2,"name":"X"}"#;
        for bad in [
            b"{\"old\": true}".to_vec(),
            good[..good.len() / 2].to_vec(),
            zipped(&[("hud.kui", b"x")]),
            zipped(&[(ABOUT, b"{")]),
            zipped(&[(ABOUT, newer)]),
            zipped(&[(ABOUT, theme.as_bytes())]),
            zipped(&[(ABOUT, about("other").as_bytes())]),
            zipped(&[(ABOUT, profile), ("../hud.kui", b"x")]),
            zipped(&[(ABOUT, profile), ("theme/../../x.kui", b"x")]),
            zipped(&[(ABOUT, profile), ("theme/run.exe", b"x")]),
            zipped(&[(ABOUT, profile), ("profile.json", b"{}")]),
            zipped(&[(ABOUT, profile), ("kestrel-options.json", b"[1")]),
            zipped(&[(ABOUT, profile), ("hud.kui", &[0xff, 0xfe])]),
            // Small on disk, huge when unpacked.
            zipped(&[(ABOUT, profile), ("hud.kui", &vec![b' '; 5 << 20])]),
        ] {
            fs::write(&file, &bad).unwrap();
            assert!(read(&file).is_err());
        }
    }

    #[test]
    fn themes_travel_with_their_pictures() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("Night rail");
        fs::create_dir_all(folder.join("art")).unwrap();
        for (name, text) in [("theme.kui", "x"), ("art/a.png", "y"), ("notes.exe", "z")] {
            fs::write(folder.join(name), text).unwrap();
        }
        let files = theme_files(&folder).unwrap();
        assert_eq!(files.keys().collect::<Vec<_>>(), ["art/a.png", "theme.kui"]);
        let shared = Shared {
            name: "Night rail".into(),
            theme: Some(String::new()),
            theme_files: files.clone(),
            ..Shared::default()
        };
        let file = dir.path().join("a.ktheme");
        fs::write(&file, write(&shared).unwrap()).unwrap();
        let got = read(&file).unwrap();
        assert!(!got.whole && got.theme_files == files && got.theme_bytes() == 2);
        fs::remove_file(folder.join("theme.kui")).unwrap();
        assert!(theme_files(&folder).is_err());
    }
}
