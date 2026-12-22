//! Game options and shader choices. Both use the same declarative pages, so
//! the menu never needs to know what a setting means.
use kestrel_interface::Value;
use kestrel_render::Pack;
use kestrel_scene::shader::settings::{Control, Kind, Settings, Values};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
};

pub type Result<T> = std::result::Result<T, String>;
const LIMIT: u64 = 1 << 20;
const GAME: &str = include_str!("game.json");
/// The choice that leaves drawing to the game itself. It is also the safe fallback.
pub const ORIGINAL: &str = "original";

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
struct Saved {
    schema: u32,
    game: Values,
    /// Folder of the shader pack, or empty for Kestrel's.
    pack: String,
    preset: String,
    shader: Values,
}
impl Default for Saved {
    fn default() -> Self {
        Self {
            schema: 1,
            game: Values::new(),
            pack: String::new(),
            preset: ORIGINAL.into(),
            shader: Values::new(),
        }
    }
}

pub struct Options {
    path: PathBuf,
    saved: Saved,
    game: Settings,
    packs: Vec<Pack>,
    /// Resolved values, kept ready because the game reads them constantly.
    now: [Values; 2],
    /// Goes up with every change.
    pub revision: u64,
}

fn accept(settings: &Settings, values: &mut Values) {
    let preset = settings.presets[0].id.clone();
    values.retain(|id, v| {
        let one = Values::from([(id.clone(), v.clone())]);
        settings.resolve(&preset, &one).is_ok()
    });
}

impl Options {
    /// Read saved options. Unusable entries fall back to their defaults.
    pub fn open(path: &Path, fov: f32) -> Result<(Self, Option<String>)> {
        let game: Settings = serde_json::from_str(GAME).map_err(|e| e.to_string())?;
        game.validate()?;
        // Shader packs sit in a folder beside the options.
        let (packs, problems) = Pack::all(&path.with_file_name("shaders"));
        let mut notice = problems.into_iter().next();
        let mut saved = match fs::File::open(path) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                let mut saved = Saved::default();
                let fov = f64::from(fov.round().clamp(30., 120.));
                saved.shader.insert("fov".into(), fov.into());
                saved
            }
            Err(e) => {
                notice = Some(format!("Could not read your options. {e}"));
                Saved::default()
            }
            Ok(file) => {
                let mut bytes = Vec::new();
                // A failed or partial read ends up in the damaged branch below.
                let _ = file.take(LIMIT).read_to_end(&mut bytes);
                serde_json::from_slice(&bytes).unwrap_or_else(|_| {
                    let _ = fs::rename(path, path.with_extension("json.damaged"));
                    notice = Some(
                        "Your options file was damaged, so options are back to their defaults."
                            .into(),
                    );
                    Saved::default()
                })
            }
        };
        accept(&game, &mut saved.game);
        let known = packs.iter().find(|p| p.id == saved.pack);
        let shader = &known.unwrap_or(&packs[0]).settings;
        if known.is_none() {
            saved.pack.clear();
        }
        accept(shader, &mut saved.shader);
        if !shader.presets.iter().any(|p| p.id == saved.preset) {
            saved.preset = ORIGINAL.into();
        }
        let mut options = Self {
            path: path.into(),
            saved,
            game,
            packs,
            now: Default::default(),
            revision: 0,
        };
        options.resolve();
        Ok((options, notice))
    }

    pub fn save(&self) -> Result<()> {
        let error = |e: &dyn std::fmt::Display| format!("Could not save your options. {e}");
        let bytes = serde_json::to_vec_pretty(&self.saved).map_err(|e| error(&e))?;
        let next = self.path.with_extension("json.new");
        fs::write(&next, bytes).map_err(|e| error(&e))?;
        fs::rename(&next, &self.path).map_err(|e| error(&e))
    }

    fn values(&self, shader: bool) -> &Values {
        &self.now[usize::from(shader)]
    }
    fn resolve(&mut self) {
        self.now = [self.resolved(false), self.resolved(true)];
    }
    fn resolved(&self, shader: bool) -> Values {
        let (settings, preset, own) = if shader {
            let settings = &self.pack().settings;
            let chosen = settings.presets.iter().find(|p| p.id == self.saved.preset);
            // The original picture still uses the pack's camera settings.
            let preset = chosen.map_or("balanced", |p| &*p.id);
            let first = &*settings.presets[0].id;
            let known = settings.presets.iter().any(|p| p.id == preset);
            (
                settings,
                if known { preset } else { first },
                &self.saved.shader,
            )
        } else {
            (&self.game, "default", &self.saved.game)
        };
        settings.resolve(preset, own).unwrap_or_default()
    }
    pub fn num(&self, id: &str) -> f32 {
        let values = self.values(false);
        values.get(id).and_then(|v| v.as_f64()).unwrap_or(0.) as f32
    }
    pub fn on(&self, id: &str) -> bool {
        self.values(false).get(id).and_then(|v| v.as_bool()) == Some(true)
    }
    /// The shader pack in use.
    pub fn pack(&self) -> &Pack {
        let found = self.packs.iter().find(|p| p.id == self.saved.pack);
        found.unwrap_or(&self.packs[0])
    }
    /// Whether Kestrel draws the world. Otherwise the game does it on its own.
    pub fn shaders(&self) -> bool {
        self.saved.preset != ORIGINAL
    }
    pub fn look(&self) -> &Values {
        self.values(true)
    }
    /// One of the pack's settings as a number.
    pub fn lens(&self, id: &str) -> f32 {
        kestrel_render::pack::value(self.pack(), self.values(true), id)
    }
    /// Use a pack's edited files. Returns whether there was something new.
    pub fn refresh(&mut self) -> Result<bool> {
        let id = self.pack().id.clone();
        let Some(pack) = self.packs.iter_mut().find(|p| p.id == id) else {
            return Ok(false);
        };
        match pack.changed() {
            None => Ok(false),
            Some(Err(e)) => {
                pack.skip();
                Err(e)
            }
            Some(Ok(new)) => {
                *pack = new;
                accept(&pack.settings, &mut self.saved.shader);
                self.revision += 1;
                self.resolve();
                Ok(true)
            }
        }
    }
    pub fn choose_pack(&mut self, id: &str) {
        if let Some(pack) = self.packs.iter().find(|p| p.id == id) {
            let own = pack.settings.presets.iter().map(|p| &p.id);
            let default = own
                .clone()
                .find(|p| *p == "balanced")
                .or(own.clone().next());
            self.saved.preset = default.cloned().unwrap_or_else(|| ORIGINAL.into());
            self.saved.pack = id.into();
            self.saved.shader.clear();
            self.revision += 1;
            self.resolve();
        }
    }

    fn find(&self, id: &str) -> Option<(bool, &Control)> {
        let game = self.game.control(id).map(|c| (false, c));
        game.or_else(|| self.pack().settings.control(id).map(|c| (true, c)))
    }
    fn put(&mut self, shader: bool, id: &str, value: serde_json::Value) {
        let own = if shader {
            &mut self.saved.shader
        } else {
            &mut self.saved.game
        };
        if own.get(id) != Some(&value) {
            own.insert(id.into(), value);
            self.revision += 1;
            self.resolve();
        }
    }

    /// Flip a toggle or move a choice to its next value.
    pub fn press(&mut self, id: &str) {
        let Some((shader, c)) = self.find(id) else {
            return;
        };
        let now = self.values(shader).get(id).cloned();
        let next = match (c.kind, &c.choices) {
            (Kind::Toggle, _) => serde_json::Value::Bool(now != Some(true.into())),
            (Kind::Choice, Some(list)) => {
                let at = list
                    .iter()
                    .position(|v| now.as_ref() == Some(&(&**v).into()));
                (&*list[(at.unwrap_or(0) + 1) % list.len()]).into()
            }
            _ => return,
        };
        self.put(shader, id, next);
    }
    pub fn choose(&mut self, id: &str, value: &str) {
        if let Some((shader, c)) = self.find(id)
            && c.choices.iter().flatten().any(|v| v == value)
        {
            self.put(shader, id, value.into());
        }
    }
    /// Move a slider. `at` runs from 0 to 1 and lands on the nearest step.
    pub fn slide(&mut self, id: &str, at: f64) {
        if let Some((shader, c)) = self.find(id)
            && let (Some(min), Some(max), Some(step)) = (c.min, c.max, c.step)
        {
            let steps = ((max - min) * at.clamp(0., 1.) / step).round();
            // Trim the noise that decimal steps leave behind.
            let value = ((min + steps * step).min(max) * 1e6).round() / 1e6;
            self.put(shader, id, value.into());
        }
    }
    /// Take over a number from the game, as near as the slider allows.
    pub fn set_num(&mut self, id: &str, value: f64) {
        if let Some((_, c)) = self.find(id)
            && let (Some(min), Some(max)) = (c.min, c.max)
        {
            self.slide(id, (value - min) / (max - min));
        }
    }
    /// Use a preset as it was designed.
    pub fn preset(&mut self, id: &str) {
        let known = self.pack().settings.presets.iter().any(|p| p.id == id);
        if known || id == ORIGINAL {
            self.saved.preset = id.into();
            self.saved.shader.clear();
            self.revision += 1;
            self.resolve();
        }
    }
    pub fn reset(&mut self) {
        self.saved.game.clear();
        self.saved.pack.clear();
        self.preset(ORIGINAL);
    }

    /// Everything the menu shows.
    pub fn data(&self) -> [(String, Value); 3] {
        let pages = |shader: bool| -> Value {
            let settings = if shader {
                &self.pack().settings
            } else {
                &self.game
            };
            let values = self.values(shader);
            let control = |c: &Control| {
                let value = values.get(&c.id).cloned().unwrap_or_default();
                let n = value.as_f64().unwrap_or(0.);
                let (min, max) = (c.min.unwrap_or(0.), c.max.unwrap_or(1.));
                let kind = match c.kind {
                    Kind::Toggle => "toggle",
                    Kind::Choice => "choice",
                    Kind::Slider | Kind::Number => "slider",
                };
                let choices = c.choices.iter().flatten();
                Value::map([
                    ("id", c.id.as_str().into()),
                    ("label", c.label.as_str().into()),
                    ("kind", kind.into()),
                    ("on", (value == true).into()),
                    ("text", shown(c, &value).as_str().into()),
                    ("at", ((n - min) / (max - min)).into()),
                    ("step", (c.step.unwrap_or(1.) / (max - min)).into()),
                    (
                        "choices",
                        choices.map(|v| Value::from(v.as_str())).collect(),
                    ),
                ])
            };
            let page = |p: &kestrel_scene::shader::settings::Page| {
                // Without shaders only the camera's field of view and movement apply.
                let used =
                    |c: &&Control| !shader || self.shaders() || matches!(&*c.id, "fov" | "bobbing");
                let on = p.controls.iter().filter(used);
                let on = on.filter(|c| settings.enabled(&c.id, values));
                Value::map([
                    ("id", p.id.as_str().into()),
                    ("label", p.label.as_str().into()),
                    ("controls", on.map(control).collect()),
                ])
            };
            settings.pages.iter().map(page).collect()
        };
        let item = |id: &str, label: &str, on: bool| {
            Value::map([
                ("id", id.into()),
                ("label", label.into()),
                ("on", on.into()),
            ])
        };
        let presets = self.pack().settings.presets.iter();
        let presets = std::iter::once((ORIGINAL, "Original"))
            .chain(presets.map(|p| (&*p.id, &*p.label)))
            .map(|(id, label)| item(id, label, id == self.saved.preset));
        let packs = self.packs.iter();
        let packs = packs.map(|p| item(&p.id, &p.name, p.id == self.pack().id));
        let shader = Value::map([
            ("on", self.shaders().into()),
            ("packs", packs.collect()),
            ("changed", (!self.saved.shader.is_empty()).into()),
            ("preset", self.saved.preset.as_str().into()),
            ("presets", presets.collect()),
            ("pages", pages(true)),
        ]);
        let calm = self.on("calm");
        [
            ("options".into(), pages(false)),
            ("shader".into(), shader),
            ("calm".into(), calm.into()),
        ]
    }
}

fn shown(c: &Control, value: &serde_json::Value) -> String {
    let n = value.as_f64().unwrap_or(0.);
    match (&*c.id, c.kind) {
        (_, Kind::Toggle) => if value == true { "On" } else { "Off" }.into(),
        (_, Kind::Choice) => value.as_str().unwrap_or_default().into(),
        ("fov", _) => format!("{n:.0}°"),
        ("hand_fov", _) => format!("{n:.0}°"),
        ("shadow_range", _) => format!("{n:.0} blocks"),
        ("distance", _) => format!("{n:.1} blocks"),
        ("shoulder", _) => format!("{n:+.1} blocks"),
        ("exposure", _) => format!("{n:+.1}"),
        ("warmth", _) => format!("{:+.0}%", n * 100.),
        _ if c.max.is_some_and(|m| m <= 4.) => format!("{:.0}%", n * 100.),
        _ => format!("{n:.0}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn choices_survive_a_restart_and_damage_is_kept_aside() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("options.json");
        let (mut o, notice) = Options::open(&path, 82.).unwrap();
        assert!(notice.is_none() && !o.shaders());
        assert_eq!(o.lens("fov"), 82.);
        o.slide("sensitivity", 0.);
        o.press("invert");
        o.preset("cinematic");
        o.slide("fov", 1.);
        o.slide("fog", 0.333);
        o.choose("shadow_detail", "1024");
        o.choose("shadow_detail", "Impossible");
        o.save().unwrap();
        let (o, _) = Options::open(&path, 70.).unwrap();
        assert_eq!((o.lens("fov"), o.on("invert")), (120., true));
        assert!(o.num("sensitivity") > 0. && o.shaders());
        assert_eq!((o.lens("fog"), o.lens("shadow_detail")), (0.65, 0.));

        fs::write(&path, "{").unwrap();
        let (o, notice) = Options::open(&path, 70.).unwrap();
        assert!(notice.is_some() && !o.shaders());
        assert!(path.with_extension("json.damaged").exists());
        // One bad value never costs the others.
        let text = r#"{"game":{"invert":true},"shader":{"fov":900},"preset":"gone"}"#;
        fs::write(&path, text).unwrap();
        let (o, _) = Options::open(&path, 70.).unwrap();
        assert_eq!((o.lens("fov"), o.on("invert")), (70., true));
        assert!(!o.shaders());
    }

    #[test]
    fn a_pack_brings_its_own_page_and_presets() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("shaders/tiny");
        fs::create_dir_all(&folder).unwrap();
        let text = r#"{"name":"Tiny","pages":[{"id":"p","label":"Only page","controls":[
            {"id":"scale","label":"Resolution","kind":"slider","min":0.5,"max":1,"step":0.5,"default":0.5}]}],
            "presets":[{"id":"plain","label":"Plain","values":{}}]}"#;
        fs::write(folder.join("pack.json"), text).unwrap();
        let path = dir.path().join("o.json");
        let (mut o, _) = Options::open(&path, 70.).unwrap();
        let shown = |o: &Options| {
            let [_, (_, shader), _] = o.data();
            let count = |id| shader.field(id).list().len();
            (count("packs"), count("presets"), count("pages"))
        };
        assert_eq!(shown(&o), (2, 6, 5));
        o.choose_pack("tiny");
        assert_eq!(shown(&o), (2, 2, 1));
        assert!(o.shaders() && o.lens("scale") == 0.5 && o.lens("fov") == 70.);
        o.save().unwrap();
        assert_eq!(Options::open(&path, 70.).unwrap().0.pack().name, "Tiny");
        // A removed pack falls back to the original picture.
        fs::remove_dir_all(&folder).unwrap();
        assert!(!Options::open(&path, 70.).unwrap().0.shaders());
    }
}
