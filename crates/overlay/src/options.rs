//! Game options and shader choices. Both use the same declarative pages, so
//! the menu never needs to know what a setting means.
use crate::style::Hud;
use kestrel_interface::Value;
use kestrel_render::Pack;
use kestrel_scene::shader::settings::{Control, Kind, Settings, Values};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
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
    /// Changes to the looks that aren't in use, by look.
    looks: BTreeMap<String, Values>,
    own: Vec<Own>,
    /// What the quick menu shows first, by id.
    favorites: Vec<String>,
    /// What is in the pause menu, in order: each id and its size.
    widgets: Vec<(String, String)>,
    /// What the player changed last, newest first.
    recent: Vec<String>,
    hud: Hud,
}
/// A look the player saved.
#[derive(Clone, Debug, Serialize, Deserialize)]
struct Own {
    id: String,
    label: String,
    /// The pack's preset it started from.
    from: String,
    values: Values,
}
impl Default for Saved {
    fn default() -> Self {
        Self {
            schema: 1,
            game: Values::new(),
            pack: String::new(),
            preset: ORIGINAL.into(),
            shader: Values::new(),
            looks: BTreeMap::new(),
            own: Vec::new(),
            favorites: ["fov", "view", "s_master"].map(Into::into).into(),
            widgets: [
                ("media", "large"),
                ("clock", "small"),
                ("session", "small"),
                ("computer", "wide"),
            ]
            .map(|(id, size)| (id.into(), size.into()))
            .into(),
            recent: Vec::new(),
            hud: Hud::default(),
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
    /// What adaptive quality changes for a while, and the look with that.
    eased: (Values, Values),
    /// Goes up with every change.
    pub revision: u64,
    /// Settings that belong to the game this runs in.
    known: BTreeSet<String>,
    /// What the player changed since the game last asked.
    changed: Values,
    /// Why the last typed value came out different.
    limit: Option<(String, String)>,
    /// What keeps settings from doing anything, by setting.
    pub blocked: std::collections::BTreeMap<&'static str, String>,
}

/// These work without the game's help, so they are always shown.
const BASIC: &[&str] = &[
    "fullscreen",
    "vsync",
    "sensitivity",
    "invert",
    "calm",
    "menu_size",
    "creative_view",
    "adaptive",
    "adaptive_fps",
    "adaptive_may",
    "skip_hidden",
    "speed_panel",
];
/// Camera settings are the player's own. Every look shares them.
pub const YOURS: &[&str] = &["fov", "bobbing", "distance", "shoulder", "hand", "hand_fov"];
/// What Kestrel can also do to the picture that Minecraft draws.
pub const EFFECTS: &[&str] = &["fullbright", "blur"];
const OWN_LOOKS: usize = 24;
const FAVORITES: usize = 40;
const RECENT: usize = 12;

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
        // Shader packs sit in a folder beside the options.
        Self::open_with(path, &path.with_file_name("shaders"), fov)
    }
    /// The same with shader packs from another folder.
    pub fn open_with(path: &Path, shaders: &Path, fov: f32) -> Result<(Self, Option<String>)> {
        let game: Settings = serde_json::from_str(GAME).map_err(|e| e.to_string())?;
        game.validate()?;
        let (packs, problems) = Pack::all(shaders);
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
        // This was a setting before the HUD had themes. Otherwise it follows the menus.
        if let Some(look) = saved.game.remove("hud_look") {
            let _ = saved.hud.act(
                "hud_theme",
                &[look.as_str().unwrap_or_default().into()],
                false,
            );
        }
        saved.hud.settle();
        accept(&game, &mut saved.game);
        let known = packs.iter().find(|p| p.id == saved.pack);
        let shader = &known.unwrap_or(&packs[0]).settings;
        if known.is_none() {
            saved.pack.clear();
        }
        accept(shader, &mut saved.shader);
        saved.looks.values_mut().for_each(|v| accept(shader, v));
        let has = |id: &str| shader.presets.iter().any(|p| p.id == id);
        saved.own.retain(|o| has(&o.from));
        saved
            .own
            .iter_mut()
            .for_each(|o| accept(shader, &mut o.values));
        if !has(&saved.preset) && !saved.own.iter().any(|o| o.id == saved.preset) {
            saved.preset = ORIGINAL.into();
        }
        let mut options = Self {
            path: path.into(),
            saved,
            game,
            packs,
            now: Default::default(),
            eased: Default::default(),
            revision: 0,
            known: BTreeSet::new(),
            changed: Values::new(),
            limit: None,
            blocked: Default::default(),
        };
        options.resolve();
        Ok((options, notice))
    }

    pub fn favorites(&self) -> &[String] {
        &self.saved.favorites
    }
    pub fn widgets(&self) -> &Vec<(String, String)> {
        &self.saved.widgets
    }
    /// The same to change them. They are saved with everything else.
    pub fn widgets_mut(&mut self) -> &mut Vec<(String, String)> {
        &mut self.saved.widgets
    }
    pub fn recent(&self) -> &[String] {
        &self.saved.recent
    }
    /// Add something to the favorites, or take it out again.
    pub fn favorite(&mut self, id: &str) {
        let list = &mut self.saved.favorites;
        if let Some(at) = list.iter().position(|f| f == id) {
            list.remove(at);
        } else if list.len() < FAVORITES && !id.is_empty() {
            list.push(id.into());
        }
    }
    /// Remember that the player changed something.
    pub fn used(&mut self, id: &str) {
        let list = &mut self.saved.recent;
        if list.first().is_none_or(|f| f != id) {
            list.retain(|f| f != id);
            list.insert(0, id.into());
            list.truncate(RECENT);
        }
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
        self.eased.1 = self.now[1].clone();
        self.eased.1.extend(self.eased.0.clone());
    }
    fn mine(&self) -> Option<&Own> {
        self.saved.own.iter().find(|o| o.id == self.saved.preset)
    }
    fn resolved(&self, shader: bool) -> Values {
        self.resolved_with(shader, true)
    }
    /// `changes` leaves out what the player changed about the look.
    fn resolved_with(&self, shader: bool, changes: bool) -> Values {
        let mut look = self.mine().map(|o| o.values.clone()).unwrap_or_default();
        let wanted = |id: &String| changes || YOURS.contains(&&**id);
        let edits = self.saved.shader.iter().filter(|e| wanted(e.0));
        look.extend(edits.map(|(k, v)| (k.clone(), v.clone())));
        let (settings, preset, own) = if shader {
            let settings = &self.pack().settings;
            let from = self.mine().map_or(&self.saved.preset, |o| &o.from);
            let chosen = settings.presets.iter().find(|p| p.id == *from);
            // The original picture still uses the pack's camera settings.
            let preset = chosen.map_or("balanced", |p| &*p.id);
            let first = &*settings.presets[0].id;
            let known = settings.presets.iter().any(|p| p.id == preset);
            (settings, if known { preset } else { first }, &look)
        } else {
            (&self.game, "default", &self.saved.game)
        };
        settings.resolve(preset, own).unwrap_or_default()
    }
    pub fn num(&self, id: &str) -> f32 {
        let values = self.values(false);
        values.get(id).and_then(|v| v.as_f64()).unwrap_or(0.) as f32
    }
    pub fn text(&self, id: &str) -> &str {
        let values = self.values(false);
        values.get(id).and_then(|v| v.as_str()).unwrap_or_default()
    }
    /// Kestrel's colors and what else the menus and the HUD have in common. Themes
    /// from before the HUD had its own take their colors from here.
    pub fn style(&self) -> Value {
        let color = |hex: &str| kestrel_plugins::panel::shade(&hex.into());
        Value::map([
            ("accent", color("#f2e6cf")),
            ("base", color("#1a222c")),
            ("deep", color("#0f141b")),
            ("creative", self.text("creative_view").into()),
            ("classic", self.classic().into()),
        ])
    }
    /// Whether the hotbar, chat and the rest of the game's own HUD look like Minecraft's.
    pub fn classic(&self) -> bool {
        self.saved.hud.classic(self.on("mc_menus"))
    }
    /// How each plugin on the HUD looks. See `style::Hud::looks`.
    pub fn looks(&self) -> BTreeMap<String, Value> {
        self.saved.hud.looks(self.on("mc_menus"))
    }
    /// Take over looks that plugins had before the HUD had themes, and the
    /// effects that were plugins.
    pub fn adopt_looks(&mut self, mut old: BTreeMap<String, BTreeMap<String, serde_json::Value>>) {
        for id in EFFECTS {
            let Some(set) = old.remove(*id) else { continue };
            let amount = set.get("amount").and_then(|v| v.as_f64()).unwrap_or(0.) / 100.;
            self.set(id, amount.into());
            // The plugins also worked while Minecraft draws the picture.
            if self.shaders() {
                let original = self.saved.looks.entry(ORIGINAL.into()).or_default();
                original.insert((*id).into(), amount.into());
            }
        }
        let familiar = self.on("mc_menus");
        self.saved.hud.adopt(old, familiar);
        self.revision += 1;
    }
    /// What the player chose about the look of the HUD, to put it back later.
    pub fn hud(&self) -> &crate::style::Hud {
        &self.saved.hud
    }
    pub fn set_hud(&mut self, hud: crate::style::Hud) {
        self.saved.hud = hud;
        self.revision += 1;
    }
    /// What the menus and the editor show about it.
    pub fn hud_data(&self) -> Value {
        self.saved.hud.data(self.on("mc_menus"))
    }
    /// Carry out an action about the look of the HUD. False if it isn't one.
    pub fn hud_act(&mut self, action: &str, args: &[Value]) -> bool {
        let familiar = self.on("mc_menus");
        let done = self.saved.hud.act(action, args, familiar);
        self.revision += u64::from(done);
        done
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
    /// The look as it is drawn right now.
    pub fn look(&self) -> &Values {
        &self.eased.1
    }
    /// The look as the player chose it.
    pub fn plain_look(&self) -> &Values {
        self.values(true)
    }
    /// Draw with other values for a while. They are never saved or shown.
    pub fn ease(&mut self, values: Values) {
        if self.eased.0 != values {
            self.eased.0 = values;
            self.revision += 1;
            self.resolve();
        }
    }
    /// Change a setting to a value it can have. Answers whether that worked.
    pub fn set(&mut self, id: &str, value: serde_json::Value) -> bool {
        let Some((shader, _)) = self.find(id) else {
            return false;
        };
        let settings = if shader {
            &self.pack().settings
        } else {
            &self.game
        };
        let mut one = Values::from([(id.to_string(), value)]);
        accept(settings, &mut one);
        let Some((_, value)) = one.pop_first() else {
            return false;
        };
        self.put(shader, id, value);
        true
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
            self.saved.shader.retain(|id, _| YOURS.contains(&&**id));
            self.saved.looks.clear();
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
        self.limit = None;
        if own.get(id) != Some(&value) {
            own.insert(id.into(), value.clone());
            if !shader || id == "fov" {
                self.changed.insert(id.into(), value);
            }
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
    /// Take over the game's own values, as near as each control allows.
    pub fn adopt(&mut self, values: &serde_json::Map<String, serde_json::Value>) {
        for (id, value) in values {
            let Some((shader, c)) = self.find(id) else {
                continue;
            };
            let near = match (value.as_f64(), c.min, c.max, c.step) {
                (Some(n), Some(min), Some(max), Some(step)) => {
                    let steps = ((n.clamp(min, max) - min) / step).round();
                    Some((((min + steps * step).min(max) * 1e6).round() / 1e6).into())
                }
                (None, None, ..) => Some(value.clone()),
                _ => None,
            };
            let mut one: Values = near.into_iter().map(|v| (id.clone(), v)).collect();
            let settings = if shader {
                &self.pack().settings
            } else {
                &self.game
            };
            accept(settings, &mut one);
            self.known.insert(id.clone());
            if shader {
                self.saved.shader.extend(one);
            } else {
                self.saved.game.extend(one);
            }
        }
        self.resolve();
    }
    /// The game this runs in can do what a setting says.
    pub fn knows(&mut self, id: &str) {
        self.known.insert(id.into());
    }
    /// Settings the game has to apply, since the last call.
    pub fn take_changed(&mut self) -> Values {
        std::mem::take(&mut self.changed)
    }

    /// The number a player typed, in the way the menu shows numbers.
    pub fn type_in(&mut self, id: &str, text: &str) {
        let Some((shader, c)) = self.find(id) else {
            return;
        };
        let (Some(min), Some(max), Some(step)) = (c.min, c.max, c.step) else {
            return;
        };
        let clean = text.trim().replace(',', ".");
        let digits: String = clean
            .chars()
            .skip_while(|c| !c.is_ascii_digit() && !matches!(c, '-' | '.'))
            .take_while(|c| c.is_ascii_digit() || matches!(c, '-' | '.'))
            .collect();
        let word = |w: &Option<String>| w.as_ref().is_some_and(|w| w.eq_ignore_ascii_case(&clean));
        let typed = match digits.parse::<f64>() {
            _ if word(&c.low) => min,
            _ if word(&c.high) => max,
            Ok(n) if fraction(c) => n / 100.,
            Ok(n) => n,
            Err(_) => {
                self.limit = Some((id.into(), "Type a number".into()));
                return;
            }
        };
        let value = min + ((typed.clamp(min, max) - min) / step).round() * step;
        let value = (value.min(max) * 1e6).round() / 1e6;
        let as_shown = |n: f64| shown(c, &n.into());
        let limit = if typed > max {
            Some(format!("The most is {}", as_shown(max)))
        } else if typed < min {
            Some(format!("The least is {}", as_shown(min)))
        } else if (value - typed).abs() > 1e-6 {
            Some(format!("The nearest is {}", as_shown(value)))
        } else {
            None
        };
        let limit = limit.map(|l| (id.to_string(), l));
        self.put(shader, id, value.into());
        self.limit = limit;
    }
    /// Put one setting back to how it came.
    pub fn reset_one(&mut self, id: &str) {
        let Some((shader, c)) = self.find(id) else {
            return;
        };
        let first = if shader && !YOURS.contains(&id) {
            self.saved.shader.remove(id);
            self.revision += 1;
            self.resolve();
            return;
        } else {
            c.default.clone()
        };
        self.put(shader, id, first);
    }

    /// Whether the player changed anything about the look in use.
    pub fn edited(&self) -> bool {
        let plain = self.resolved_with(true, false);
        plain != self.now[1]
    }
    /// Take the player's changes to the look out of the current settings.
    fn lift(&mut self) -> Values {
        let all = std::mem::take(&mut self.saved.shader);
        let (yours, look) = all.into_iter().partition(|(id, _)| YOURS.contains(&&**id));
        self.saved.shader = yours;
        look
    }
    /// Use a look, with whatever the player changed about it earlier.
    pub fn preset(&mut self, id: &str) {
        let known = self.pack().settings.presets.iter().any(|p| p.id == id)
            || self.saved.own.iter().any(|o| o.id == id);
        if known || id == ORIGINAL {
            let edits = self.lift();
            let before = std::mem::replace(&mut self.saved.preset, id.into());
            if !edits.is_empty() {
                self.saved.looks.insert(before, edits);
            }
            let earlier = self.saved.looks.remove(id).unwrap_or_default();
            self.saved.shader.extend(earlier);
            self.revision += 1;
            self.resolve();
        }
    }
    /// Undo every change to the look in use.
    pub fn look_undo(&mut self) {
        self.lift();
        self.revision += 1;
        self.resolve();
    }
    /// Keep the changes, in the player's own look or as a new one.
    pub fn look_save(&mut self, new: bool) {
        let edits = self.lift();
        let label = self.label();
        if let Some(at) = self
            .saved
            .own
            .iter()
            .position(|o| !new && o.id == self.saved.preset)
        {
            self.saved.own[at].values.extend(edits);
        } else if self.shaders() && self.saved.own.len() < OWN_LOOKS {
            let (from, mut values) = match self.mine() {
                Some(o) => (o.from.clone(), o.values.clone()),
                None => (self.saved.preset.clone(), Values::new()),
            };
            values.extend(edits);
            let free = |n: &usize| self.saved.own.iter().all(|o| o.id != format!("own-{n}"));
            let id = format!("own-{}", (1..).find(free).unwrap_or(0));
            let label = self.free_label(&format!("My {}", label.to_lowercase()));
            self.saved.own.push(Own {
                id: id.clone(),
                label,
                from,
                values,
            });
            self.saved.preset = id;
        } else {
            self.saved.shader.extend(edits);
        }
        self.revision += 1;
        self.resolve();
    }
    /// The id of the look in use.
    pub fn look_id(&self) -> &str {
        &self.saved.preset
    }
    /// The name of the look in use.
    pub fn label(&self) -> String {
        let presets = &self.pack().settings.presets;
        let shipped = presets.iter().find(|p| p.id == self.saved.preset);
        let own = self.mine().map(|o| o.label.clone());
        own.or(shipped.map(|p| p.label.clone()))
            .unwrap_or_else(|| "Original".into())
    }
    /// Two looks with one name can't be told apart.
    fn free_label(&self, wanted: &str) -> String {
        let wanted: String = wanted.trim().chars().take(24).collect();
        let own = self.saved.own.iter();
        let own = own.filter(|o| o.id != self.saved.preset).map(|o| &o.label);
        let taken: Vec<_> = own
            .chain(self.pack().settings.presets.iter().map(|p| &p.label))
            .map(|l| l.to_lowercase())
            .chain(["original".to_string()])
            .collect();
        let mut label = wanted.clone();
        for n in 2.. {
            if !taken.contains(&label.to_lowercase()) {
                break;
            }
            label = format!("{wanted} {n}");
        }
        label
    }
    pub fn look_rename(&mut self, name: &str) {
        let label = self.free_label(name);
        let id = &self.saved.preset;
        if !name.trim().is_empty()
            && let Some(own) = self.saved.own.iter_mut().find(|o| o.id == *id)
        {
            own.label = label;
        }
    }
    /// Delete the player's own look that is in use.
    pub fn look_delete(&mut self) {
        if let Some(own) = self.mine().cloned() {
            self.preset(&own.from);
            self.saved.own.retain(|o| o.id != own.id);
            self.saved.looks.remove(&own.id);
        }
    }
    pub fn reset(&mut self) {
        let ids: Vec<_> = self.game.pages.iter().flat_map(|p| &p.controls).collect();
        let ids: Vec<_> = ids
            .iter()
            .filter(|c| self.known.contains(&c.id) || BASIC.contains(&&*c.id))
            .map(|c| c.id.clone())
            .collect();
        for id in ids {
            self.reset_one(&id);
        }
        for id in YOURS {
            self.reset_one(id);
        }
        self.saved.pack.clear();
        self.saved.shader.clear();
        self.saved.looks.clear();
        self.preset(ORIGINAL);
    }

    /// Everything the menu shows.
    pub fn data(&self) -> [(String, Value); 4] {
        let pages = |shader: bool| -> Value {
            let settings = if shader {
                &self.pack().settings
            } else {
                &self.game
            };
            let values = self.values(shader);
            let plain = self.resolved_with(true, false);
            let control = |c: &Control| {
                let value = values.get(&c.id).cloned().unwrap_or_default();
                let first = if shader && !YOURS.contains(&&*c.id) {
                    plain.get(&c.id).cloned().unwrap_or_default()
                } else {
                    c.default.clone()
                };
                let same = match (value.as_f64(), first.as_f64()) {
                    (Some(a), Some(b)) => (a - b).abs() < 1e-6,
                    _ => value == first,
                };
                let limit = self.limit.as_ref().filter(|l| l.0 == c.id);
                let blocked = self.blocked.get(&*c.id).filter(|_| shader);
                let warn = limit.map(|l| &l.1).or(blocked).map_or("", |t| t);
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
                    ("note", c.note.as_deref().unwrap_or_default().into()),
                    ("warn", warn.into()),
                    ("changed", (!same).into()),
                    ("find", also(&c.id).into()),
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
                // Without shaders only these apply.
                let used = |c: &&Control| {
                    if shader {
                        self.shaders()
                            || matches!(&*c.id, "fov" | "bobbing")
                            || EFFECTS.contains(&&*c.id)
                    } else {
                        BASIC.contains(&&*c.id) || self.known.contains(&c.id)
                    }
                };
                let on = p.controls.iter().filter(used);
                let on = on.filter(|c| settings.enabled(&c.id, values));
                let on: Vec<Value> = on.map(control).collect();
                let changed = on.iter().filter(|c| c.field("changed").truthy());
                Value::map([
                    ("id", p.id.as_str().into()),
                    ("label", p.label.as_str().into()),
                    ("changed", (changed.count() as f64).into()),
                    ("controls", on.into_iter().collect()),
                ])
            };
            settings.pages.iter().map(page).collect()
        };
        let item = |id: &str, label: &str, on: bool| {
            let kept = self.saved.looks.contains_key(id);
            Value::map([
                ("own", false.into()),
                ("changed", (kept || (on && self.edited())).into()),
                ("id", id.into()),
                ("label", label.into()),
                ("on", on.into()),
            ])
        };
        let presets = self.pack().settings.presets.iter();
        let presets = std::iter::once((ORIGINAL, "Original"))
            .chain(presets.map(|p| (&*p.id, &*p.label)))
            .map(|(id, label)| item(id, label, id == self.saved.preset));
        let own = self.saved.own.iter().map(|o| {
            Value::map([
                ("own", true.into()),
                (
                    "changed",
                    (o.id == self.saved.preset && self.edited()).into(),
                ),
                ("id", o.id.as_str().into()),
                ("label", o.label.as_str().into()),
                ("on", (o.id == self.saved.preset).into()),
            ])
        });
        let presets = presets.chain(own);
        let packs = self.packs.iter();
        let packs = packs.map(|p| item(&p.id, &p.name, p.id == self.pack().id));
        let shader = Value::map([
            ("on", self.shaders().into()),
            ("packs", packs.collect()),
            ("changed", self.edited().into()),
            ("own", self.mine().is_some().into()),
            ("label", self.label().as_str().into()),
            ("preset", self.saved.preset.as_str().into()),
            ("presets", presets.collect()),
            ("pages", pages(true)),
        ]);
        let calm = self.on("calm");
        [
            ("options".into(), pages(false)),
            ("shader".into(), shader),
            ("calm".into(), calm.into()),
            ("hud".into(), self.hud_data()),
        ]
    }
}

/// Other words people search for.
fn also(id: &str) -> &'static str {
    match id {
        "fov" => "fov zoom",
        "scale" => "render lag slow fps",
        "max_fps" => "cap framerate max fps lag",
        "mc_menus" => "vanilla original minecraft classic default style theme hud",
        "vsync" => "vsync tearing fps lag",
        "adaptive" | "adaptive_fps" | "adaptive_may" => "dynamic resolution fps lag slow",
        "skip_hidden" => "culling occlusion fps lag",
        "speed_panel" => "measure frame time fps graph",
        "gui" => "gui scale",
        "s_master" => "master volume mute",
        "bright" => "gamma dark darker brighter",
        "calm" => "animation accessibility",
        "creative_view" => "items blocks search split side by side survival inventory",
        "view" => "chunks lag slow fps",
        "fullbright" => "gamma night dark darker brighter bright",
        "night" => "dark",
        "exposure" => "dark darker bright brighter",
        "blur" => "motion",
        "sensitivity" => "speed dpi",
        "shadows" | "particles" => "lag slow fps",
        _ => "",
    }
}

/// Whether the menu shows a number between 0 and about 1 as a percentage.
fn fraction(c: &Control) -> bool {
    c.unit.is_none()
        && !matches!(&*c.id, "exposure" | "shoulder")
        && c.max.is_some_and(|m| m <= 4.)
        && c.step.is_some_and(|s| s < 1.)
}

fn shown(c: &Control, value: &serde_json::Value) -> String {
    let n = value.as_f64().unwrap_or(0.);
    if let Some(word) = &c.low
        && value.as_f64() == c.min
    {
        return word.clone();
    }
    if let Some(word) = &c.high
        && value.as_f64() == c.max
    {
        return word.clone();
    }
    if let Some(unit) = &c.unit {
        return format!("{n}{unit}");
    }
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
        _ if fraction(c) => format!("{:.0}%", n * 100.),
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
        assert!(o.num("sensitivity") > 0. && o.shaders() && o.edited());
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
    fn favorites_and_recent_settings_are_kept() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("o.json");
        // Files from before the quick menu start with the usual favorites.
        fs::write(&path, r#"{"schema":1}"#).unwrap();
        let (mut o, _) = Options::open(&path, 70.).unwrap();
        assert_eq!(o.favorites(), ["fov", "view", "s_master"]);
        o.favorite("view");
        o.favorite("plugin.fps");
        ["vsync", "fov", "vsync"].iter().for_each(|id| o.used(id));
        (0..RECENT).for_each(|n| o.used(&n.to_string()));
        o.used("vsync");
        o.save().unwrap();
        let (o, _) = Options::open(&path, 70.).unwrap();
        assert_eq!(o.favorites(), ["fov", "s_master", "plugin.fps"]);
        assert_eq!((o.recent().len(), &*o.recent()[0]), (RECENT, "vsync"));
    }

    #[test]
    fn a_setting_says_what_keeps_it_from_working() {
        let dir = tempfile::tempdir().unwrap();
        let (mut o, _) = Options::open(&dir.path().join("o.json"), 70.).unwrap();
        o.preset("balanced");
        let warns = |o: &Options| {
            let [_, (_, shader), ..] = o.data();
            let pages = shader.field("pages").list().to_vec();
            let all = pages
                .iter()
                .flat_map(|p| p.field("controls").list().to_vec());
            let mut said = all.map(|c| (c.field("id").text(), c.field("warn").text()));
            said.find(|(id, _)| **id == *"soak").map(|(_, warn)| warn)
        };
        assert_eq!(warns(&o).as_deref(), Some(""));
        o.blocked = [("soak", "A plugin hides the rain.".into())].into();
        assert_eq!(warns(&o).as_deref(), Some("A plugin hides the rain."));
    }
    #[test]
    fn the_game_and_the_menu_share_settings() {
        let dir = tempfile::tempdir().unwrap();
        let (mut o, _) = Options::open(&dir.path().join("o.json"), 70.).unwrap();
        let count = |o: &Options| {
            let [(_, pages), ..] = o.data();
            let pages = pages.list().iter();
            pages
                .map(|p| p.field("controls").list().len())
                .sum::<usize>()
        };
        // Two only show once adaptive quality is on.
        assert_eq!(count(&o), BASIC.len() - 2);
        let from_game = serde_json::json!({
            "view": 11.6, "particles": "Fewer", "s_music": 900, "gui": "Nonsense",
            "fov": 90, "unknown": 1, "chat_links": false
        });
        o.adopt(from_game.as_object().unwrap());
        assert_eq!((o.num("view"), o.lens("fov")), (12., 90.));
        assert_eq!((o.text("particles"), o.text("gui")), ("Fewer", "Auto"));
        assert_eq!(count(&o), BASIC.len() + 3);
        assert!(o.take_changed().is_empty());
        o.type_in("view", "99 chunks");
        assert_eq!(o.limit.as_ref().unwrap().1, "The most is 32 chunks");
        o.type_in("s_music", "off");
        assert!(o.limit.is_none());
        let changed = o.take_changed();
        assert_eq!(
            (&changed["view"], &changed["s_music"]),
            (&32.0.into(), &0.0.into())
        );
        o.reset();
        assert_eq!(
            (o.num("view"), o.take_changed().contains_key("view")),
            (12., true)
        );
    }

    #[test]
    fn looks_keep_their_changes_and_become_new_ones() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("o.json");
        let (mut o, _) = Options::open(&path, 70.).unwrap();
        o.preset("balanced");
        o.type_in("fov", "61");
        assert!(
            !o.edited(),
            "The camera belongs to the player, not to a look"
        );
        let before = o.lens("sunlight");
        o.type_in("sunlight", "35%");
        assert!((o.lens("sunlight") - 0.35).abs() < 1e-6 && o.edited());
        o.preset("cinematic");
        assert!(!o.edited() && o.lens("sunlight") != 0.35 && o.lens("fov") == 61.);
        o.preset("balanced");
        assert!((o.lens("sunlight") - 0.35).abs() < 1e-6);
        o.look_save(true);
        assert_eq!((o.label().as_str(), o.edited()), ("My balanced", false));
        o.look_rename("Cinematic");
        assert_eq!(o.label(), "Cinematic 2");
        o.type_in("sunlight", "50");
        o.look_undo();
        assert!((o.lens("sunlight") - 0.35).abs() < 1e-6);
        o.save().unwrap();
        let (mut o, _) = Options::open(&path, 70.).unwrap();
        assert_eq!(o.label(), "Cinematic 2");
        assert!((o.lens("sunlight") - 0.35).abs() < 1e-6);
        o.look_delete();
        assert_eq!(
            (o.label().as_str(), o.lens("sunlight")),
            ("Balanced", before)
        );
    }

    #[test]
    fn effects_that_were_plugins_become_settings() {
        let dir = tempfile::tempdir().unwrap();
        let (mut o, _) = Options::open(&dir.path().join("o.json"), 70.).unwrap();
        o.preset("balanced");
        let blur = BTreeMap::from([("amount".to_string(), 30.0.into())]);
        o.adopt_looks(BTreeMap::from([("blur".to_string(), blur)]));
        assert!((o.lens("blur") - 0.3).abs() < 1e-6 && o.lens("fullbright") == 0.);
        assert!(!o.looks().contains_key("blur"), "It is no look of the HUD");
        o.preset("cinematic");
        assert_eq!(o.lens("blur"), 0.);
        o.preset(ORIGINAL);
        assert!((o.lens("blur") - 0.3).abs() < 1e-6);
        let [_, (_, shader), ..] = o.data();
        let pages = shader.field("pages");
        let ids = pages.list().iter().flat_map(|p| {
            let all = p.field("controls");
            all.list()
                .iter()
                .map(|c| c.field("id").text().to_string())
                .collect::<Vec<_>>()
        });
        assert_eq!(
            ids.collect::<Vec<_>>(),
            ["fov", "bobbing", "fullbright", "blur"]
        );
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
            let [_, (_, shader), ..] = o.data();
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
