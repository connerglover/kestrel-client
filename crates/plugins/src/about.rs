//! A plugin's description, which sits in its file and can be read without running it.
use crate::{Result, live::SETTINGS};
use serde::Deserialize;
use serde_json::Value;
use std::{collections::BTreeSet, fs, io::Read, path::Path};
use wasmparser::{Parser, Payload};

pub const MODULE_LIMIT: u64 = 512 * 1024;
const ABOUT_LIMIT: usize = 16 * 1024;
/// Parts of the game a plugin can ask to see, and how the launcher says it.
pub const READS: &[(&str, &str)] = &[
    ("keys", "when you move, jump and click"),
    ("player", "your position and condition"),
    ("items", "your items and effects"),
    ("world", "the time, weather and place you are in"),
    ("server", "the server's address and your ping"),
    ("fight", "your own hits"),
    ("aim", "whether you aim at a player in reach"),
    ("frames", "how long frames take"),
    ("card", "how busy your graphics card is"),
    ("places", "the places you marked in your notes"),
    ("news", "short messages from Kestrel"),
    ("wheel", "when you turn the mouse wheel"),
];
/// Everything a plugin can change, and the lowest and highest value.
/// Nothing here moves, aims or acts for the player beyond holding the sprint
/// or sneak key, which the player switches themselves.
pub const CHANGES: &[(&str, f32, f32)] = &[
    ("zoom", 1., 50.),
    // How much slower the mouse gets with it, 1 being as much as the zoom.
    ("zoom_slow", 0., 1.),
    ("zoom_glide", 0., 1.),
    // The wheel is for the zoom, and not for the hotbar.
    ("zoom_wheel", 0., 1.),
    ("fov_steady", 0., 1.),
    ("bright", 0., 1.),
    ("time", 0., 24000.),
    ("rain", 0., 1.),
    ("look_around", 0., 1.),
    ("sprint", 0., 1.),
    ("sneak", 0., 1.),
    ("old_swing", 0., 1.),
    ("old_pose", 0., 1.),
    ("old_third", 0., 1.),
    // Which items those are about, one bit for each. See Old.java.
    ("old_items", 0., 127.),
    ("hurt_shake", 0., 1.),
    ("hurt_color", 0., 16777215.),
    ("hurt_strength", 0., 1.),
    ("fire_height", 0., 1.),
    ("blur", 0., 1.),
    ("outline_color", 0., 16777215.),
    ("outline_strength", 0., 1.),
    ("outline_width", 1., 10.),
    ("crosshair", 0., 6.),
    ("crosshair_color", 0., 16777215.),
    ("crosshair_size", 1., 20.),
    ("crosshair_gap", 0., 12.),
    ("crosshair_width", 1., 6.),
    ("crosshair_dot", 0., 1.),
    ("crosshair_outline", 0., 3.),
    ("crosshair_strength", 0., 1.),
    ("crosshair_blend", 0., 1.),
    ("crosshair_third", 0., 1.),
    ("particles", 0., 10.),
    ("hitboxes", 0., 1.),
    ("own_name", 0., 1.),
    ("name_size", 0.5, 2.),
    ("ping_numbers", 0., 1.),
    ("board_hidden", 0., 1.),
    ("board_numbers", 0., 1.),
    ("chat_times", 0., 1.),
    ("chat_clear", 0., 1.),
    ("chat_long", 0., 1.),
    ("hand_x", -50., 50.),
    ("hand_y", -50., 50.),
    ("hand_size", 0.4, 1.5),
    ("hand_swords", 0., 1.),
    ("crosshair_tint", 0., 16777215.),
    ("crosshair_grow", 1., 2.),
    ("crosshair_spread", 0., 12.),
    ("crosshair_mark", 0., 1.),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Toggle,
    Slider,
    Choice,
    /// Written as #rrggbb.
    Color,
    /// A key or mouse button, as the game numbers them. 0 is none.
    Key,
}
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Setting {
    pub id: String,
    pub label: String,
    pub kind: Kind,
    pub default: Value,
    /// A heading above it, for the first setting of a part.
    #[serde(default)]
    pub under: String,
    #[serde(default)]
    pub note: String,
    #[serde(default)]
    pub min: f64,
    #[serde(default)]
    pub max: f64,
    #[serde(default)]
    pub step: f64,
    #[serde(default)]
    pub unit: String,
    #[serde(default)]
    pub choices: Vec<String>,
}
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct About {
    pub id: String,
    pub name: String,
    /// One sentence.
    pub note: String,
    /// The heading it is listed under.
    pub group: String,
    #[serde(default)]
    pub reads: Vec<String>,
    #[serde(default)]
    pub changes: Vec<String>,
    #[serde(default)]
    pub settings: Vec<Setting>,
    /// Which of the settings in `LOOK` it has. All of them unless it says so.
    #[serde(default)]
    pub look: Option<Vec<String>>,
    /// How large it can be in the pause menu, its usual size first.
    #[serde(default)]
    pub sizes: Vec<String>,
    /// Whether it is on until the player decides.
    #[serde(default)]
    pub on: bool,
    /// Runs as often as plugins that use keys, for things that move with the view.
    #[serde(default)]
    pub quick: bool,
}

/// What every plugin on the HUD has after its own settings. Kestrel adds them and
/// hands them to the theme, and the plugin itself doesn't know about them.
const LOOK: &str = r##"[
    {"id": "look_size", "under": "Look", "label": "Size", "kind": "slider", "default": 1.0, "min": 0.5, "max": 2.5, "step": 0.05, "unit": "x"},
    {"id": "look_back", "label": "Background", "kind": "slider", "default": 60.0, "min": 0, "max": 100, "step": 5, "unit": "%"},
    {"id": "look_color", "label": "Text color", "kind": "color", "default": "#f6f6f6"},
    {"id": "look_shadow", "label": "Text shadow", "kind": "toggle", "default": false},
    {"id": "look_word", "label": "Its word", "note": "Such as FPS or Ping.", "kind": "choice", "default": "After", "choices": ["Before", "After", "Hidden"]}
]"##;
/// The group of plugins that show in the pause menu instead of on the HUD.
pub const PAUSE: &str = "Pause menu";
/// Sizes there: small, two beside each other, and two by two.
pub const SIZES: [&str; 3] = ["small", "wide", "large"];
const LOOKING: [&str; 2] = ["HUD", "Movement"];
pub(crate) fn look() -> Vec<Setting> {
    serde_json::from_str(LOOK).unwrap_or_default()
}

pub fn plain(text: &str, most: usize) -> bool {
    !text.trim().is_empty() && text.len() <= most && !text.chars().any(char::is_control)
}
fn name(text: &str) -> bool {
    let fits = |b: u8| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_';
    (1..=32).contains(&text.len()) && text.bytes().all(fits) && !text.as_bytes()[0].is_ascii_digit()
}
pub fn color(text: &str) -> Option<u32> {
    let digits = text.strip_prefix('#').filter(|d| d.len() == 6)?;
    let plain = digits.bytes().all(|b| b.is_ascii_hexdigit());
    plain.then(|| u32::from_str_radix(digits, 16).ok())?
}

impl Setting {
    /// The nearest value this setting allows, or nothing for the wrong kind of value.
    pub fn fit(&self, value: &Value) -> Option<Value> {
        match self.kind {
            Kind::Toggle => value.as_bool().map(Value::from),
            Kind::Slider => {
                let n = value.as_f64()?.clamp(self.min, self.max);
                let n = self.min + ((n - self.min) / self.step).round() * self.step;
                Some(((n.min(self.max) * 1e6).round() / 1e6).into())
            }
            Kind::Choice => {
                let text = value.as_str()?;
                let known = self.choices.iter().any(|c| c == text);
                known.then(|| text.into())
            }
            Kind::Color => {
                let n = color(value.as_str()?)?;
                Some(format!("#{n:06x}").into())
            }
            // Mouse buttons are negative.
            Kind::Key => {
                let n = value.as_i64()?;
                (-100..1000).contains(&n).then(|| n.into())
            }
        }
    }
    /// How the plugin itself sees a value.
    pub fn number(&self, value: &Value) -> f32 {
        match self.kind {
            Kind::Toggle => f32::from(value == &Value::Bool(true)),
            Kind::Slider | Kind::Key => value.as_f64().unwrap_or(0.) as f32,
            Kind::Choice => {
                let at = self.choices.iter().position(|c| value == c.as_str());
                at.unwrap_or(0) as f32
            }
            Kind::Color => value.as_str().and_then(color).unwrap_or(0) as f32,
        }
    }
    fn check(&self) -> Result<()> {
        let unique: BTreeSet<_> = self.choices.iter().collect();
        let sound = match self.kind {
            Kind::Slider => {
                let finite = [self.min, self.max, self.step]
                    .iter()
                    .all(|n| n.is_finite());
                finite && self.min < self.max && self.step > 0. && self.step <= self.max - self.min
            }
            Kind::Choice => {
                (2..=16).contains(&unique.len())
                    && unique.len() == self.choices.len()
                    && self.choices.iter().all(|c| plain(c, 32))
            }
            _ => true,
        };
        let text = plain(&self.label, 48)
            && (self.under.is_empty() || plain(&self.under, 32))
            && (self.note.is_empty() || plain(&self.note, 160))
            && self.unit.len() <= 12;
        if !sound
            || !text
            || !name(&self.id)
            || self.fit(&self.default).as_ref() != Some(&self.default)
        {
            return Err(format!("Its setting {} isn't written correctly.", self.id));
        }
        Ok(())
    }
}

/// Check the parts of a description that a list of plugins repeats.
pub fn listed(
    id: &str,
    title: &str,
    note: &str,
    reads: &[String],
    changes: &[String],
) -> Result<()> {
    if !name(id) || !plain(title, 32) || !plain(note, 160) {
        return Err("It needs an id, a name and a note.".into());
    }
    if let Some(what) = reads.iter().find(|r| !READS.iter().any(|k| k.0 == **r)) {
        return Err(format!("It wants to see {what}, which doesn't exist."));
    }
    if let Some(what) = changes.iter().find(|c| !CHANGES.iter().any(|k| k.0 == **c)) {
        return Err(format!("It wants to change {what}, which doesn't exist."));
    }
    Ok(())
}
/// What a plugin can see and do, in a sentence for the player.
pub fn sees(reads: &[String], changes: &[String]) -> String {
    let join = |all: &[&str]| match all.split_last() {
        Some((last, [])) => last.to_string(),
        Some((last, rest)) => format!("{} and {last}", rest.join(", ")),
        None => String::new(),
    };
    let known = READS.iter().filter(|r| reads.iter().any(|a| a == r.0));
    let seen = join(&known.map(|r| r.1).collect::<Vec<_>>());
    let holds = |c: &String| c == "sprint" || c == "sneak";
    let mut does = Vec::new();
    if changes.iter().any(|c| !holds(c)) {
        does.push("change how the game looks");
    }
    if changes.iter().any(holds) {
        does.push("hold sprint or sneak for you");
    }
    let mut out = String::new();
    if !seen.is_empty() {
        out = format!("It can see {seen}.");
    }
    if !does.is_empty() {
        let gap = if out.is_empty() { "" } else { " " };
        out = format!("{out}{gap}It can {}.", join(&does));
    }
    out
}

impl About {
    pub fn read(bytes: &[u8]) -> Result<Self> {
        let broken = |_| "This isn't a WebAssembly plugin.".to_string();
        let mut found = None;
        for part in Parser::new(0).parse_all(bytes) {
            if let Payload::CustomSection(s) = part.map_err(broken)?
                && s.name() == "kestrel"
                && found.replace(s.data()).is_some()
            {
                return Err("It describes itself twice.".into());
            }
        }
        let text = found.ok_or("It has no description, so it isn't a Kestrel plugin.")?;
        if text.len() > ABOUT_LIMIT {
            return Err("Its description is too long.".into());
        }
        let about: Self = serde_json::from_slice(text)
            .map_err(|e| format!("Its description isn't written correctly. {e}"))?;
        about.check()?;
        Ok(about)
    }
    fn check(&self) -> Result<()> {
        listed(&self.id, &self.name, &self.note, &self.reads, &self.changes)?;
        if !plain(&self.group, 24) {
            return Err("It needs a group.".into());
        }
        let ids: BTreeSet<_> = self.settings.iter().map(|s| &s.id).collect();
        if self.settings.len() > SETTINGS || ids.len() != self.settings.len() {
            return Err("It has too many settings, or two with one id.".into());
        }
        let known = look();
        let named = self.look.iter().flatten();
        if let Some(what) = named
            .into_iter()
            .find(|n| known.iter().all(|s| s.id[5..] != ***n))
        {
            return Err(format!(
                "It wants a look setting {what}, which doesn't exist."
            ));
        }
        if let Some(size) = self.sizes.iter().find(|s| !SIZES.contains(&&***s)) {
            return Err(format!("It wants the size {size}, which doesn't exist."));
        }
        self.settings.iter().try_for_each(Setting::check)
    }
    fn dress(&mut self) {
        if !LOOKING.contains(&&*self.group) {
            return;
        }
        let mut all = look();
        if let Some(some) = &self.look {
            all.retain(|s| some.iter().any(|n| *n == s.id[5..]));
        }
        all.retain(|s| self.setting(&s.id).is_none());
        if let Some(first) = all.first_mut() {
            first.under = "Look".into();
        }
        self.settings.append(&mut all);
    }
    pub fn setting(&self, id: &str) -> Option<&Setting> {
        self.settings.iter().find(|s| s.id == id)
    }
}

/// A plugin's bytes, if the file has a reasonable size.
pub fn load(path: &Path) -> Result<Vec<u8>> {
    let failed = |e: std::io::Error| format!("It could not be read. {e}");
    let file = fs::File::open(path).map_err(failed)?;
    let mut bytes = Vec::new();
    file.take(MODULE_LIMIT + 1)
        .read_to_end(&mut bytes)
        .map_err(failed)?;
    if bytes.len() as u64 > MODULE_LIMIT {
        return Err("It is too large.".into());
    }
    Ok(bytes)
}

/// Every plugin in some folders, by group and name. The first of two with one
/// id counts, so an added file can't replace one of Kestrel's.
pub fn folder(folders: &[&Path]) -> (Vec<(About, Vec<u8>)>, Vec<String>) {
    let (mut found, mut problems) = (Vec::<(About, Vec<u8>)>::new(), Vec::new());
    for folder in folders {
        let files = fs::read_dir(folder).into_iter().flatten().flatten();
        let mut files: Vec<_> = files.map(|f| f.path()).collect();
        files.retain(|f| f.extension().is_some_and(|e| e == "wasm"));
        files.sort();
        for file in files.into_iter().take(200) {
            match load(&file).and_then(|b| Ok((About::read(&b)?, b))) {
                Ok(new) if found.iter().any(|f| f.0.id == new.0.id) => {}
                Ok(new) => found.push(new),
                Err(e) => {
                    let name = file.file_stem().unwrap_or_default().to_string_lossy();
                    problems.push(format!("The plugin {name} can't be used. {e}"));
                }
            }
        }
    }
    found.iter_mut().for_each(|f| f.0.dress());
    found.sort_by(|a, b| (&a.0.group, &a.0.name).cmp(&(&b.0.group, &b.0.name)));
    (found, problems)
}

/// Kestrel's own plugins together with those the player added.
#[derive(Default)]
pub struct Found {
    pub all: Vec<(About, Vec<u8>)>,
    /// The ones the player added.
    pub added: BTreeSet<String>,
    pub problems: Vec<String>,
}
pub fn gather(own: &Path, added: &Path) -> Found {
    let (first, _) = folder(&[own]);
    let (mut all, problems) = folder(&[own, added]);
    let mut added = BTreeSet::new();
    for (about, _) in &mut all {
        if first.iter().all(|p| p.0.id != about.id) {
            // Only the player turns on what someone else made.
            about.on = false;
            added.insert(about.id.clone());
        }
    }
    Found {
        added,
        all,
        problems,
    }
}

/// Copy a plugin into the player's own folder, once it is known to work.
pub fn add(file: &Path, own: &[&About], folder: &Path) -> Result<About> {
    put(&load(file)?, own, folder)
}
/// The same for a plugin that isn't a file yet.
pub fn put(bytes: &[u8], own: &[&About], folder: &Path) -> Result<About> {
    let about = About::read(bytes)?;
    if own.iter().any(|a| a.id == about.id) {
        return Err(format!("{} already comes with Kestrel.", about.name));
    }
    crate::Guest::new(about.clone(), bytes)?;
    let failed = |e: std::io::Error| format!("It could not be saved. {e}");
    fs::create_dir_all(folder).map_err(failed)?;
    remove(&about.id, folder)?;
    fs::write(folder.join(format!("{}.wasm", about.id)), bytes).map_err(failed)?;
    Ok(about)
}
/// Delete a plugin from the player's own folder, whatever its file is called.
pub fn remove(id: &str, folder: &Path) -> Result<()> {
    for file in fs::read_dir(folder).into_iter().flatten().flatten() {
        let file = file.path();
        let plugin = file.extension().is_some_and(|e| e == "wasm");
        let same = |b: Vec<u8>| About::read(&b).is_ok_and(|a| a.id == id);
        if plugin && load(&file).is_ok_and(same) {
            fs::remove_file(&file).map_err(|e| format!("It could not be removed. {e}"))?;
        }
    }
    Ok(())
}
