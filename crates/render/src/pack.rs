//! Shader packs: a folder with settings, materials and WGSL files.
use kestrel_scene::shader::settings::{Control, Kind, Settings, Values};
use serde::Deserialize;
use std::{
    collections::BTreeMap,
    fmt::Write as _,
    fs,
    io::Read,
    path::{Path, PathBuf},
    time::SystemTime,
};

pub const MANIFEST: &str = "pack.json";
const MATERIALS: &str = "materials.json";
/// Files that may be left out of a pack. Kestrel's own take their place.
macro_rules! shipped {
    ($($name:literal),*) => {
        &[$(($name, include_str!(concat!("../../../shaders/kestrel/", $name)))),*]
    };
}
const SHIPPED: &[(&str, &str)] = shipped!(
    "pack.json",
    "materials.json",
    "common.wgsl",
    "surface.wgsl",
    "shadow.wgsl",
    "bounce.wgsl",
    "air.wgsl",
    "light.wgsl",
    "water.wgsl",
    "hand.wgsl",
    "game.wgsl",
    "lens.wgsl"
);
const LIMIT: u64 = 1 << 20;

#[derive(Clone, Copy, Debug, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Material {
    pub light: [f32; 3],
    pub power: f32,
    pub rough: f32,
    pub metal: f32,
}
impl Default for Material {
    fn default() -> Self {
        Self {
            light: [0.; 3],
            power: 0.,
            rough: 0.9,
            metal: 0.,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Pack {
    /// Folder name, or empty for the built-in pack.
    pub id: String,
    pub name: String,
    pub settings: Settings,
    pub materials: BTreeMap<u8, Material>,
    folder: Option<PathBuf>,
    files: BTreeMap<&'static str, String>,
    stamp: Vec<Option<SystemTime>>,
}

/// Everything else in a pack is read from its files.
impl PartialEq for Pack {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id && self.files == other.files
    }
}

#[derive(Deserialize)]
struct Manifest {
    name: String,
    #[serde(flatten)]
    settings: serde_json::Map<String, serde_json::Value>,
}

fn stamp(folder: &Path) -> Vec<Option<SystemTime>> {
    let time = |name: &&(&str, &str)| fs::metadata(folder.join(name.0)).ok()?.modified().ok();
    SHIPPED.iter().map(|f| time(&f)).collect()
}

impl Pack {
    pub fn shipped() -> Self {
        let files = SHIPPED.iter().map(|&(n, t)| (n, t.to_string())).collect();
        Self::parse(String::new(), None, files).expect("the built-in pack is valid")
    }
    pub fn open(folder: &Path) -> Result<Self, String> {
        let mut files = BTreeMap::new();
        for &(name, own) in SHIPPED {
            let mut text = String::new();
            match fs::File::open(folder.join(name)) {
                Ok(file) => {
                    file.take(LIMIT)
                        .read_to_string(&mut text)
                        .map_err(|e| format!("{name}: {e}"))?;
                }
                Err(_) if name != MANIFEST => text = own.into(),
                Err(e) => return Err(format!("{name}: {e}")),
            }
            files.insert(name, text);
        }
        let id = folder.file_name().unwrap_or_default().to_string_lossy();
        Self::parse(id.into(), Some(folder.into()), files)
    }
    /// Every usable pack in a folder of packs, after the built-in one.
    pub fn all(folder: &Path) -> (Vec<Self>, Vec<String>) {
        let (mut packs, mut problems) = (vec![Self::shipped()], Vec::new());
        let mut found: Vec<_> = fs::read_dir(folder)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.join(MANIFEST).is_file())
            .collect();
        found.sort();
        for path in found.into_iter().take(64) {
            match Self::open(&path) {
                Ok(pack) => packs.push(pack),
                Err(e) => problems.push(format!("Shader pack {}: {e}", path.display())),
            }
        }
        (packs, problems)
    }
    fn parse(
        id: String,
        folder: Option<PathBuf>,
        files: BTreeMap<&'static str, String>,
    ) -> Result<Self, String> {
        let manifest: Manifest =
            serde_json::from_str(&files[MANIFEST]).map_err(|e| format!("{MANIFEST}: {e}"))?;
        let settings: Settings = serde_json::from_value(manifest.settings.into())
            .map_err(|e| format!("{MANIFEST}: {e}"))?;
        settings
            .validate()
            .map_err(|e| format!("{MANIFEST}: {e}"))?;
        if settings.presets.is_empty() {
            return Err(format!("{MANIFEST}: add at least one preset."));
        }
        for c in settings.pages.iter().flat_map(|p| &p.controls) {
            let ok = c.id.starts_with(|c: char| c.is_ascii_lowercase())
                && c.id.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
            if !ok {
                return Err(format!("{MANIFEST}: {:?} can't be a shader name.", c.id));
            }
        }
        let materials =
            serde_json::from_str(&files[MATERIALS]).map_err(|e| format!("{MATERIALS}: {e}"))?;
        Ok(Self {
            id,
            name: manifest.name,
            settings,
            materials,
            stamp: folder.as_deref().map(stamp).unwrap_or_default(),
            folder,
            files,
        })
    }
    /// The pack again if its files changed since it was read.
    pub fn changed(&self) -> Option<Result<Self, String>> {
        let folder = self.folder.as_deref()?;
        (stamp(folder) != self.stamp).then(|| Self::open(folder))
    }
    /// Remember the current files without using them, after a failed reload.
    pub fn skip(&mut self) {
        if let Some(folder) = &self.folder {
            self.stamp = stamp(folder);
        }
    }

    fn controls(&self) -> impl Iterator<Item = &Control> {
        self.settings.pages.iter().flat_map(|p| &p.controls)
    }
    /// The WGSL of one pass. Settings come first, as numbers.
    pub fn source(&self, name: &str) -> String {
        let mut text = "struct Settings {".to_string();
        for c in self.controls() {
            let _ = write!(text, " {}: f32,", c.id);
        }
        // Kestrel's own passes must still compile in a pack with few settings.
        for id in self.missing() {
            let _ = write!(text, " {id}: f32,");
        }
        text + " }\n" + &self.files["common.wgsl"] + "\n" + &self.files[name]
    }
    fn missing(&self) -> Vec<String> {
        if self.id.is_empty() {
            return Vec::new();
        }
        let own = Self::shipped();
        let ids = own.controls().map(|c| c.id.clone());
        ids.filter(|id| self.settings.control(id).is_none())
            .collect()
    }
    /// The numbers for the same settings, in the same order.
    pub fn numbers(&self, values: &Values) -> Vec<f32> {
        let number = |c| number(c, values);
        let mut out: Vec<f32> = self.controls().map(number).collect();
        let own = Self::shipped();
        for id in self.missing() {
            // `values` never holds a setting that this pack doesn't declare.
            out.extend(own.settings.control(&id).map(number));
        }
        out.resize(out.len().next_multiple_of(4), 0.);
        out
    }
}

/// Chosen settings by name, with Kestrel's defaults for anything a pack leaves out.
pub fn value(pack: &Pack, values: &Values, id: &str) -> f32 {
    if let Some(c) = pack.settings.control(id) {
        return number(c, values);
    }
    let own = Pack::shipped();
    own.settings
        .control(id)
        .map_or(0., |c| number(c, &Values::new()))
}

fn number(c: &Control, values: &Values) -> f32 {
    let v = values.get(&c.id).unwrap_or(&c.default);
    match c.kind {
        Kind::Toggle => f32::from(u8::from(v == true)),
        Kind::Choice => {
            let list = c.choices.as_deref().unwrap_or_default();
            list.iter().position(|x| v == x.as_str()).unwrap_or(0) as f32
        }
        Kind::Slider | Kind::Number => v.as_f64().unwrap_or(0.) as f32,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_small_pack_borrows_the_rest_and_notices_edits() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("mine");
        fs::create_dir(&folder).unwrap();
        let write = |text: &str| fs::write(folder.join(MANIFEST), text).unwrap();
        write(
            r#"{"name":"Mine","pages":[{"id":"p","label":"P","controls":[
            {"id":"scale","label":"Resolution","kind":"slider","min":0.5,"max":1,"step":0.5,"default":0.5}]}],
            "presets":[{"id":"only","label":"Only","values":{}}]}"#,
        );
        let (packs, problems) = Pack::all(dir.path());
        assert!(problems.is_empty(), "{problems:?}");
        let mine = &packs[1];
        assert_eq!((packs.len(), &*mine.name), (2, "Mine"));
        assert!(mine.source("light.wgsl").contains("scale: f32, fov: f32,"));
        assert_eq!(value(mine, &Values::new(), "scale"), 0.5);
        assert_eq!(value(mine, &Values::new(), "fov"), 70.);
        assert!(mine.changed().is_none());
        write("{}");
        let later = SystemTime::now() + std::time::Duration::from_secs(5);
        let file = fs::File::options().write(true).open(folder.join(MANIFEST));
        file.unwrap().set_modified(later).unwrap();
        assert!(mine.changed().unwrap().is_err());
    }
}
