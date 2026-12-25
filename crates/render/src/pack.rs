//! Shader packs: a folder with settings, materials and WGSL files.
use crate::matter::{Rule, Rules};
use kestrel_scene::shader::settings::{Control, Kind, Settings, Values};
use serde::Deserialize;
use std::{
    collections::BTreeMap,
    fmt::Write as _,
    fs,
    io::Read,
    path::{Path, PathBuf},
    sync::LazyLock,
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
    "art.wgsl",
    "surface.wgsl",
    "far.wgsl",
    "shadow.wgsl",
    "rays.wgsl",
    "fluids.wgsl",
    "flow.wgsl",
    "fire.wgsl",
    "storm.wgsl",
    "particles.wgsl",
    "bounce.wgsl",
    "mirror.wgsl",
    "air.wgsl",
    "light.wgsl",
    "water.wgsl",
    "hand.wgsl",
    "game.wgsl",
    "lens.wgsl"
);
/// Kestrel's own shaders from the lightest to the heaviest: their manifest, and
/// how they draw what others leave to `art.wgsl`.
const OWN: [(&str, &str, Option<&str>); 5] = [
    (
        "competitive",
        include_str!("../../../shaders/competitive/pack.json"),
        None,
    ),
    (
        "classic",
        include_str!("../../../shaders/classic/pack.json"),
        None,
    ),
    (
        "enhanced",
        include_str!("../../../shaders/enhanced/pack.json"),
        None,
    ),
    (
        "fantasy",
        include_str!("../../../shaders/fantasy/pack.json"),
        Some(include_str!("../../../shaders/fantasy/art.wgsl")),
    ),
    (
        "photoreal",
        include_str!("../../../shaders/photoreal/pack.json"),
        Some(include_str!("../../../shaders/photoreal/art.wgsl")),
    ),
];
/// Every setting there is, with its usual value.
static BASE: LazyLock<Pack> = LazyLock::new(|| {
    let own = |&(n, t): &(&str, &str)| (n.to_string(), t.to_string());
    let files = SHIPPED.iter().map(own).collect();
    Pack::parse(String::new(), None, files).expect("the built-in files are valid")
});
const LIMIT: u64 = 1 << 20;
/// How much a pack may add of its own.
const MOST: usize = 8;
const WIDEST: u32 = 4096;

/// Stands in for `rays.wgsl` on other cards.
const WITHOUT: &str = "
const HARDWARE = false;
fn ray_light(base: vec3f, d: vec3f, own: vec2f) -> Seen { return Seen(vec3f(0.), 0.); }
fn ray_clear(p: vec3f, d: vec3f, far: f32) -> f32 { return 1.; }
fn ray_through(p: vec3f, d: vec3f, far: f32, still: bool) -> vec3f { return vec3f(1.); }
fn ray_stain(p: vec3f, d: vec3f, far: f32) -> vec3f { return vec3f(1.); }
";

/// How a block looks to light rays.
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

/// A picture that a pack brings along.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Brought {
    file: String,
    /// Colors as a picture shows them. Off for plain numbers, such as noise.
    #[serde(default = "yes")]
    color: bool,
}
fn yes() -> bool {
    true
}
#[derive(Clone, Debug, PartialEq)]
pub struct Picture {
    pub name: String,
    pub color: bool,
    pub size: [u32; 2],
    pub pixels: Vec<u8>,
}

/// When a pass of a pack's own runs.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum After {
    /// Every visible point is known, but nothing is lit.
    Surface,
    Light,
    Water,
    /// Edges are smooth.
    Settle,
    /// Colors are as the screen shows them.
    Finish,
}
/// A pass of a pack's own. Its result goes by its name, or takes the place of
/// the picture.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Step {
    pub name: String,
    pub file: String,
    #[serde(default = "entry")]
    pub entry: String,
    pub after: After,
    /// Compared to the picture.
    #[serde(default = "whole")]
    pub size: f32,
    /// Kestrel's pictures that it needs.
    #[serde(default)]
    pub reads: Vec<String>,
    #[serde(default)]
    pub replaces: bool,
}
fn entry() -> String {
    "main".into()
}
fn whole() -> f32 {
    1.
}
impl Step {
    /// What it may read by the time it runs.
    pub const PICTURES: [(&str, After); 8] = [
        ("depth", After::Surface),
        ("colors", After::Surface),
        ("normals", After::Surface),
        ("light_levels", After::Surface),
        ("matters", After::Surface),
        ("last", After::Surface),
        ("scene", After::Light),
        ("bloom", After::Finish),
    ];
}

#[derive(Clone, Debug)]
pub struct Pack {
    /// Folder name, or empty for what all packs have in common.
    pub id: String,
    pub name: String,
    /// What it is about, in a few words.
    pub note: String,
    /// The picture is Minecraft's own, without any light of Kestrel's.
    pub plain: bool,
    /// Settings of the game itself that go with it and aren't offered.
    pub game: Values,
    /// Values of settings that aren't offered, where the usual ones don't fit.
    fixed: Values,
    pub settings: Settings,
    /// By block number: what light rays see, and surfaces without maps.
    pub materials: BTreeMap<u8, Material>,
    /// By the name of a picture.
    pub rules: Rules,
    pub pictures: Vec<Picture>,
    pub steps: Vec<Step>,
    folder: Option<PathBuf>,
    files: BTreeMap<String, String>,
    stamp: Vec<Option<SystemTime>>,
}

/// Everything else in a pack is read from its files.
impl PartialEq for Pack {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id && self.files == other.files && self.pictures == other.pictures
    }
}

#[derive(Deserialize)]
struct Manifest {
    name: String,
    #[serde(default)]
    note: String,
    #[serde(default)]
    plain: bool,
    #[serde(default)]
    game: Values,
    #[serde(default)]
    fixed: Values,
    #[serde(default)]
    textures: BTreeMap<String, Brought>,
    #[serde(default)]
    passes: Vec<Step>,
    #[serde(flatten)]
    settings: serde_json::Map<String, serde_json::Value>,
}
impl Manifest {
    /// Files besides the usual ones. Shaders first.
    fn files(&self) -> impl Iterator<Item = &String> {
        let pictures = self.textures.values().map(|t| &t.file);
        self.passes.iter().map(|p| &p.file).chain(pictures)
    }
    fn check(&self) -> Result<(), String> {
        if self.passes.len() > MOST || self.textures.len() > MOST {
            return Err(format!("use at most {MOST} passes and {MOST} textures."));
        }
        let mut names: Vec<_> = self.textures.keys().collect();
        names.extend(self.passes.iter().map(|p| &p.name));
        for (i, name) in names.iter().enumerate() {
            if !shader_name(name) || names[..i].contains(name) {
                return Err(format!("{name:?} can't be the name of a pass or texture."));
            }
        }
        if let Some(file) = self.files().find(|f| !beside(f)) {
            return Err(format!("{file:?} has to be a file in the pack's folder."));
        }
        for p in &self.passes {
            if !(0.05..=2.).contains(&p.size) {
                return Err(format!("the size of {} has to be 0.05 to 2.", p.name));
            }
            if p.replaces && p.after == After::Surface {
                return Err(format!("{} has no picture to replace yet.", p.name));
            }
            for read in &p.reads {
                let known = Step::PICTURES.iter().find(|k| k.0 == read);
                if known.is_none_or(|k| k.1 as u8 > p.after as u8) {
                    return Err(format!("{} can't read {read:?} at that point.", p.name));
                }
            }
        }
        Ok(())
    }
}
/// A setting that only has a name is the usual one of that name. One without a
/// kind differs from it in what it says. It depends on another setting only if
/// that one is offered too.
fn borrow(settings: &mut serde_json::Map<String, serde_json::Value>, from_base: bool) {
    if !from_base {
        return;
    }
    let pages = settings.get_mut("pages").and_then(|p| p.as_array_mut());
    let offered: Vec<String> = pages
        .iter()
        .flat_map(|p| p.iter())
        .filter_map(|p| p["controls"].as_array())
        .flatten()
        .filter_map(|c| Some(c.as_str().or(c["id"].as_str())?.to_string()))
        .collect();
    let all = pages.into_iter().flatten();
    for c in all
        .filter_map(|p| p.get_mut("controls")?.as_array_mut())
        .flatten()
    {
        if c.get("kind").is_some() {
            continue;
        }
        let id = c.as_str().or(c["id"].as_str()).unwrap_or_default();
        let base: serde_json::Value =
            serde_json::from_str(&BASE.files[MANIFEST]).unwrap_or_default();
        let mut usual = base["pages"].as_array().into_iter().flatten();
        let usual = usual.find_map(|p| {
            let mut all = p["controls"].as_array()?.iter();
            all.find(|b| b["id"] == id).cloned()
        });
        if let Some(mut usual) = usual {
            if let (Some(to), Some(own)) = (usual.as_object_mut(), c.as_object()) {
                to.extend(own.clone());
            }
            let on = usual["when"]["id"].as_str();
            if on.is_some_and(|on| !offered.iter().any(|o| o == on)) {
                usual.as_object_mut().map(|to| to.remove("when"));
            }
            *c = usual;
        }
    }
}
fn shader_name(name: &str) -> bool {
    name.starts_with(|c: char| c.is_ascii_lowercase())
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}
/// A plain file name, never a path out of the folder.
fn beside(file: &str) -> bool {
    !file.starts_with('.')
        && !file.is_empty()
        && file
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "._-".contains(c))
}
fn has_word(text: &str, word: &str) -> bool {
    let inside = |c: char| c.is_ascii_alphanumeric() || c == '_';
    text.match_indices(word)
        .any(|(i, _)| !text[..i].ends_with(inside) && !text[i + word.len()..].starts_with(inside))
}
fn read(path: &Path) -> std::io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    fs::File::open(path)?
        .take(LIMIT * 32)
        .read_to_end(&mut bytes)?;
    Ok(bytes)
}
fn picture(name: &str, about: &Brought, bytes: &[u8]) -> Result<Picture, String> {
    let mut reader = image::ImageReader::new(std::io::Cursor::new(bytes));
    reader.set_format(image::ImageFormat::Png);
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(WIDEST);
    limits.max_image_height = Some(WIDEST);
    reader.limits(limits);
    let made = reader
        .decode()
        .map_err(|e| format!("{}: {e}", about.file))?;
    let made = made.into_rgba8();
    Ok(Picture {
        name: name.into(),
        color: about.color,
        size: [made.width(), made.height()],
        pixels: made.into_raw(),
    })
}

fn stamp<'a>(folder: &Path, files: impl Iterator<Item = &'a String>) -> Vec<Option<SystemTime>> {
    let time = |name: &str| fs::metadata(folder.join(name)).ok()?.modified().ok();
    let own = SHIPPED.iter().map(|f| time(f.0));
    own.chain(files.map(|f| time(f))).collect()
}

impl Pack {
    /// What all packs start from.
    pub fn shipped() -> Self {
        BASE.clone()
    }
    /// One of Kestrel's own shaders.
    pub fn own(id: &str) -> Option<Self> {
        let (id, manifest, art) = OWN.iter().find(|o| o.0 == id)?;
        let mut files = BASE.files.clone();
        files.insert(MANIFEST.into(), (*manifest).into());
        if let Some(art) = art {
            files.insert("art.wgsl".into(), (*art).into());
        }
        Some(Self::parse((*id).into(), None, files).expect("Kestrel's own shaders are valid"))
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
            files.insert(name.to_string(), text);
        }
        let id = folder.file_name().unwrap_or_default().to_string_lossy();
        Self::parse(id.into(), Some(folder.into()), files)
    }
    /// Every usable pack in a folder of packs, after Kestrel's own.
    pub fn all(folder: &Path) -> (Vec<Self>, Vec<String>) {
        let own = OWN.iter().filter_map(|o| Self::own(o.0));
        let (mut packs, mut problems) = (own.collect::<Vec<_>>(), Vec::new());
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
                Ok(pack) if packs.iter().any(|p| p.id == pack.id) => problems.push(format!(
                    "Shader pack {}: its folder needs another name.",
                    path.display()
                )),
                Ok(pack) => packs.push(pack),
                Err(e) => problems.push(format!("Shader pack {}: {e}", path.display())),
            }
        }
        (packs, problems)
    }
    fn parse(
        id: String,
        folder: Option<PathBuf>,
        mut files: BTreeMap<String, String>,
    ) -> Result<Self, String> {
        let manifest: Manifest =
            serde_json::from_str(&files[MANIFEST]).map_err(|e| format!("{MANIFEST}: {e}"))?;
        manifest.check().map_err(|e| format!("{MANIFEST}: {e}"))?;
        let mut pictures = Vec::new();
        let mut stamps = Vec::new();
        if let Some(folder) = &folder {
            stamps = stamp(folder, manifest.files());
            for p in &manifest.passes {
                let bytes = read(&folder.join(&p.file)).map_err(|e| format!("{}: {e}", p.file))?;
                let text = String::from_utf8(bytes).map_err(|e| format!("{}: {e}", p.file))?;
                files.insert(p.file.clone(), text);
            }
            for (name, about) in &manifest.textures {
                let file = &about.file;
                let bytes = read(&folder.join(file)).map_err(|e| format!("{file}: {e}"))?;
                pictures.push(picture(name, about, &bytes)?);
            }
        }
        let mut settings = manifest.settings;
        borrow(&mut settings, !id.is_empty());
        let settings: Settings =
            serde_json::from_value(settings.into()).map_err(|e| format!("{MANIFEST}: {e}"))?;
        settings
            .validate()
            .map_err(|e| format!("{MANIFEST}: {e}"))?;
        if settings.presets.is_empty() {
            return Err(format!("{MANIFEST}: add at least one preset."));
        }
        for c in settings.pages.iter().flat_map(|p| &p.controls) {
            if !shader_name(&c.id) {
                return Err(format!("{MANIFEST}: {:?} can't be a shader name.", c.id));
            }
        }
        let wrong = |e: serde_json::Error| format!("{MATERIALS}: {e}");
        let all: BTreeMap<String, serde_json::Value> =
            serde_json::from_str(&files[MATERIALS]).map_err(wrong)?;
        let (mut materials, mut rules) = (BTreeMap::new(), Vec::new());
        for (name, about) in all {
            let named = |e| format!("{} ({name})", wrong(e));
            if let Ok(id) = name.parse::<u8>() {
                materials.insert(id, serde_json::from_value(about).map_err(named)?);
            } else {
                let rule: Rule = serde_json::from_value(about).map_err(named)?;
                rules.push((name, rule));
            }
        }
        Ok(Self {
            id,
            name: manifest.name,
            note: manifest.note,
            plain: manifest.plain,
            game: manifest.game,
            fixed: manifest.fixed,
            settings,
            materials,
            rules: Rules(rules),
            pictures,
            steps: manifest.passes,
            stamp: stamps,
            folder,
            files,
        })
    }
    /// The pack again if its files changed since it was read.
    pub fn changed(&self) -> Option<Result<Self, String>> {
        let folder = self.folder.as_deref()?;
        (self.now(folder) != self.stamp).then(|| Self::open(folder))
    }
    fn now(&self, folder: &Path) -> Vec<Option<SystemTime>> {
        let Ok(manifest) = serde_json::from_str::<Manifest>(&self.files[MANIFEST]) else {
            return Vec::new();
        };
        stamp(folder, manifest.files())
    }
    /// Remember the current files without using them, after a failed reload.
    pub fn skip(&mut self) {
        if let Some(folder) = &self.folder {
            self.stamp = self.now(folder);
        }
    }

    fn controls(&self) -> impl Iterator<Item = &Control> {
        self.settings.pages.iter().flat_map(|p| &p.controls)
    }
    /// Names of the pack's own pictures and passes that a file mentions.
    pub fn uses(&self, file: &str) -> Vec<&str> {
        let pictures = self.pictures.iter().map(|p| &*p.name);
        let steps = self.steps.iter().filter(|s| !s.replaces);
        let all = pictures.chain(steps.map(|s| &*s.name));
        all.filter(|n| has_word(&self.files[file], n)).collect()
    }
    /// The WGSL of one pass. Settings come first, as numbers. `rays` is for
    /// graphics cards that trace rays themselves.
    /// Whether a file has a shader of this name.
    pub fn has(&self, name: &str, entry: &str) -> bool {
        let start = format!("fn {entry}(");
        self.files.get(name).is_some_and(|f| f.contains(&start))
    }
    pub fn source(&self, name: &str, rays: bool) -> String {
        let mut text = if rays {
            "enable wgpu_ray_query;\n".to_string()
        } else {
            String::new()
        };
        text += "struct Settings {";
        for c in self.controls() {
            let _ = write!(text, " {}: f32,", c.id);
        }
        // Kestrel's own passes must still compile in a pack with few settings.
        for id in self.missing() {
            let _ = write!(text, " {id}: f32,");
        }
        text += " }\n";
        for (i, name) in self.uses(name).iter().enumerate() {
            let _ = writeln!(text, "@group(2) @binding({i}) var {name}: texture_2d<f32>;");
        }
        if let Some(step) = self.steps.iter().find(|s| s.file == name) {
            for (i, read) in step.reads.iter().enumerate() {
                let kind = if read == "depth" {
                    "depth_2d"
                } else {
                    "2d<f32>"
                };
                let _ = writeln!(text, "@group(1) @binding({i}) var {read}: texture_{kind};");
            }
        }
        text += &self.files["common.wgsl"];
        text += &self.files["art.wgsl"];
        text += if rays {
            &self.files["rays.wgsl"]
        } else {
            WITHOUT
        };
        text += &self.files["fluids.wgsl"];
        // Older packs don't know that corners of fluids carry more than light.
        let own = self.files[name].replace("f32(level / 16u)", "f32((level >> 4u) & 15u)");
        text + "\n" + &own
    }
    fn missing(&self) -> Vec<String> {
        if self.id.is_empty() {
            return Vec::new();
        }
        let ids = BASE.controls().map(|c| c.id.clone());
        ids.filter(|id| self.settings.control(id).is_none())
            .collect()
    }
    /// The numbers for the same settings, in the same order.
    pub fn numbers(&self, values: &Values) -> Vec<f32> {
        let number = |c| number(c, values);
        let mut out: Vec<f32> = self.controls().map(number).collect();
        for id in self.missing() {
            let usual = BASE.settings.control(&id);
            out.extend(usual.map(|c| self::number(c, &self.fixed)));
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
    BASE.settings
        .control(id)
        .map_or(0., |c| number(c, &pack.fixed))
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
        let mine = &packs[OWN.len()];
        assert_eq!((packs.len(), &*mine.name), (OWN.len() + 1, "Mine"));
        assert!(
            mine.source("light.wgsl", false)
                .contains("scale: f32, fov: f32,")
        );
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
