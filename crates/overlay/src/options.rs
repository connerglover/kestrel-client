//! Game options and shader choices. Both use the same declarative pages, so
//! the menu never needs to know what a setting means.
use crate::style::Hud;
use kestrel_interface::Value;
use kestrel_render::Pack;
use kestrel_scene::shader::settings::{Control, Kind, Settings, Values};
use kestrel_store::{cosmetics, looks};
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

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
struct Saved {
    schema: u64,
    game: Values,
    /// Folder of the shader pack.
    pack: String,
    preset: String,
    /// The preset that each other pack had last.
    last: BTreeMap<String, String>,
    /// Classic has the values that Minecraft had before.
    taken: bool,
    shader: Values,
    /// Changes to the looks that aren't in use, by look.
    looks: BTreeMap<String, Values>,
    own: Vec<Own>,
    /// What the quick menu shows first, by id.
    favorites: Vec<String>,
    /// What is in the pause menu, in order: each id and its size.
    widgets: Vec<(String, String)>,
    /// The same for the main menu.
    home_widgets: Vec<(String, String)>,
    /// What the player changed last, newest first.
    recent: Vec<String>,
    hud: Hud,
    /// Buttons of a controller that do what a key of the game or of a plugin does.
    binds: BTreeMap<String, String>,
    /// Controllers with settings of their own, by their make.
    pads: BTreeMap<String, OwnPad>,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct OwnPad {
    values: Values,
    binds: BTreeMap<String, String>,
}
/// A look the player saved.
#[derive(Clone, Debug, Serialize, Deserialize)]
struct Own {
    id: String,
    label: String,
    #[serde(default)]
    pack: String,
    /// The pack's preset it started from.
    from: String,
    values: Values,
}
impl Default for Saved {
    fn default() -> Self {
        Self {
            schema: looks::SCHEMA,
            game: Values::new(),
            pack: looks::FIRST.0.into(),
            preset: looks::FIRST.1.into(),
            last: BTreeMap::new(),
            taken: false,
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
            home_widgets: [("clock", "wide"), ("media", "wide")]
                .map(|(id, size)| (id.into(), size.into()))
                .into(),
            recent: Vec::new(),
            hud: Hud::default(),
            binds: BTreeMap::new(),
            pads: BTreeMap::new(),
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
    /// The make of the controller in use, or "".
    pad: String,
    /// Goes up with every change.
    pub revision: u64,
    /// Settings that belong to the game this runs in.
    known: BTreeSet<String>,
    /// What the player changed since the game last asked.
    changed: Values,
    /// What the game has of the settings that belong to a shader.
    held: Values,
    /// Why the last typed value came out different.
    limit: Option<(String, String)>,
    /// What keeps settings from doing anything, by setting.
    pub blocked: std::collections::BTreeMap<&'static str, String>,
    /// Bought cosmetics, by id.
    owned: Vec<String>,
}

/// These work without the game's help, so they are always shown.
const BASIC: &[&str] = &[
    "fullscreen",
    "vsync",
    "sensitivity",
    "up_down",
    "invert",
    "calm",
    "leave_ask",
    "server_rules",
    "quick_items",
    "match_view",
    "music_yield",
    "keep_cursor",
    "away_volume",
    "color_eyes",
    "color_help",
    "pad",
    "pad_look",
    "pad_loose",
    "pad_invert",
    "pad_a",
    "pad_b",
    "pad_x",
    "pad_y",
    "pad_lt",
    "pad_rt",
    "pad_lb",
    "pad_rb",
    "pad_ls",
    "pad_rs",
    "pad_up",
    "pad_down",
    "pad_left",
    "pad_right",
    "pad_back",
    "pad_start",
    "pad_p1",
    "pad_p2",
    "pad_p3",
    "pad_p4",
    "pad_touch",
    "pad_more",
    "pad_high",
    "pad_measure",
    "pad_motion",
    "pad_motion_speed",
    "pad_flick",
    "pad_shake",
    "pad_shake_hurt",
    "pad_shake_dig",
    "pad_shake_boom",
    "pad_shake_item",
    "pad_shake_menu",
    "pad_guide",
    "pad_names",
    "pad_keys",
    "pad_snap",
    "pad_low",
    "pad_w0",
    "pad_w1",
    "pad_w2",
    "pad_w3",
    "pad_w4",
    "pad_w5",
    "pad_w6",
    "pad_w7",
    "read_menus",
    "read_chat",
    "read_speed",
    "menu_size",
    "creative_view",
    "home_sounds",
    "home_volume",
    "home_time",
    "home_bird",
    "adaptive",
    "adaptive_fps",
    "adaptive_may",
    "skip_hidden",
    "speed_panel",
];
/// Camera settings are the player's own. Every look shares them.
pub const YOURS: &[&str] = &["fov", "bobbing", "distance", "shoulder", "hand", "hand_fov"];
/// Settings of Minecraft's own drawing. Every shader has its values for them, and
/// the game applies them.
const MINECRAFT: &[&str] = &[
    "graphics",
    "smooth",
    "bright",
    "old_clouds",
    "entity_shadows",
    "alt_blocks",
    "mip",
    "mc_particles",
    "mc_fog",
    "mc_clear_water",
    "mc_sky",
    "mc_weather",
    "mc_vignette",
    "mc_moves",
    "mc_connected",
    "mc_leaves",
    "mc_layers",
];
const OWN_LOOKS: usize = 24;
const FAVORITES: usize = 40;
const RECENT: usize = 12;

/// The preset a pack starts with: the one that changes nothing, or its first.
fn usual(pack: &Pack) -> &str {
    let all = &pack.settings.presets;
    let plain = all.iter().find(|p| p.values.is_empty());
    &plain.unwrap_or(&all[0]).id
}
fn has(pack: &Pack, own: &[Own], look: &str) -> bool {
    pack.settings.presets.iter().any(|p| p.id == look)
        || own.iter().any(|o| o.id == look && o.pack == pack.id)
}
/// Keep what a pack offers, and the camera for when another one does.
fn offered(pack: &Pack, values: &mut Values) {
    let camera = values.iter().filter(|(id, _)| YOURS.contains(&&***id));
    let mut camera: Values = camera.map(|(k, v)| (k.clone(), v.clone())).collect();
    accept(&Pack::shipped().settings, &mut camera);
    accept(&pack.settings, values);
    values.extend(camera);
}
/// Whether each controller can have its own value.
fn of_pad(id: &str) -> bool {
    id.starts_with("pad_")
}
/// Numbers are the same however they are written.
fn same(a: &serde_json::Value, b: &serde_json::Value) -> bool {
    match (a.as_f64(), b.as_f64()) {
        (Some(a), Some(b)) => (a - b).abs() < 1e-6,
        _ => a == b,
    }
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
                if let Err(e) = looks::keep_old(path) {
                    notice = Some(format!("Could not keep a copy of your older options. {e}"));
                }
                let read = |bytes| -> serde_json::Result<Saved> {
                    let mut all = serde_json::from_slice(bytes)?;
                    looks::renew(&mut all);
                    serde_json::from_value(all.into())
                };
                read(&bytes).unwrap_or_else(|_| {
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
        // And this was only a bird, or none.
        match saved.game.get("home_bird") {
            Some(serde_json::Value::Bool(false)) => {
                let nobody = cosmetics::NOBODY.into();
                saved.game.insert("home_bird".into(), nobody);
            }
            Some(serde_json::Value::Bool(true)) => _ = saved.game.remove("home_bird"),
            _ => {}
        }
        saved.hud.settle();
        accept(&game, &mut saved.game);
        for pad in saved.pads.values_mut() {
            accept(&game, &mut pad.values);
        }
        // Looks of a pack that is gone wait for its return.
        for own in &mut saved.own {
            if let Some(pack) = packs.iter().find(|p| p.id == own.pack) {
                accept(&pack.settings, &mut own.values);
                if !pack.settings.presets.iter().any(|p| p.id == own.from) {
                    own.from = usual(pack).into();
                }
            }
        }
        match packs.iter().find(|p| p.id == saved.pack) {
            Some(pack) if !has(pack, &saved.own, &saved.preset) => {
                saved.preset = usual(pack).into();
            }
            Some(_) => {}
            None => {
                let (pack, preset) = looks::FIRST;
                (saved.pack, saved.preset) = (pack.into(), preset.into());
            }
        }
        let now = packs.iter().find(|p| p.id == saved.pack);
        offered(now.unwrap_or(&packs[0]), &mut saved.shader);
        let mut options = Self {
            path: path.into(),
            saved,
            game,
            packs,
            now: Default::default(),
            eased: Default::default(),
            pad: String::new(),
            revision: 0,
            known: BTreeSet::new(),
            changed: Values::new(),
            held: Values::new(),
            limit: None,
            blocked: Default::default(),
            owned: Vec::new(),
        };
        options.resolve();
        Ok((options, notice))
    }

    pub fn favorites(&self) -> &[String] {
        &self.saved.favorites
    }
    /// The widgets of the pause menu, or with `home` those of the main menu.
    pub fn widgets(&self, home: bool) -> &Vec<(String, String)> {
        if home {
            &self.saved.home_widgets
        } else {
            &self.saved.widgets
        }
    }
    /// The same to change them. They are saved with everything else.
    pub fn widgets_mut(&mut self, home: bool) -> &mut Vec<(String, String)> {
        if home {
            &mut self.saved.home_widgets
        } else {
            &mut self.saved.widgets
        }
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
        kestrel_store::write_whole(&self.path, &bytes).map_err(|e| error(&e))
    }

    fn values(&self, shader: bool) -> &Values {
        &self.now[usize::from(shader)]
    }
    fn resolve(&mut self) {
        self.now = [self.resolved(false), self.resolved(true)];
        self.eased.1 = self.now[1].clone();
        self.eased.1.extend(self.eased.0.clone());
        self.sync();
    }
    /// Have the game draw the way the shader wants it to.
    fn sync(&mut self) {
        if !self.saved.taken {
            return;
        }
        let own = self.now[1].iter();
        let own = own.filter(|(id, _)| MINECRAFT.contains(&&***id));
        let mut wanted = self.pack().game.clone();
        wanted.extend(own.map(|(id, v)| (id.clone(), v.clone())));
        for (id, value) in wanted {
            if self.held.get(&id).is_none_or(|had| !same(had, &value)) {
                self.held.insert(id.clone(), value.clone());
                self.changed.insert(id, value);
            }
        }
    }
    /// Classic starts with what the player had set in Minecraft.
    fn take_over(&mut self) {
        let Some(classic) = self.packs.iter().find(|p| p.id == looks::FIRST.0) else {
            return;
        };
        let fast = self.held.get("graphics") == Some(&"Fast".into());
        let preset = if fast { "fast" } else { looks::FIRST.1 };
        let plain = classic.settings.resolve(preset, &Values::new());
        let plain = plain.unwrap_or_default();
        let mut values = self.held.clone();
        accept(&classic.settings, &mut values);
        values.retain(|id, v| plain.get(id).is_some_and(|p| !same(p, v)));
        self.saved.taken = true;
        if self.saved.pack == classic.id && self.mine().is_none() {
            self.saved.preset = preset.into();
            values.extend(std::mem::take(&mut self.saved.shader));
            self.saved.shader = values;
        } else {
            self.saved.last.insert(looks::FIRST.0.into(), preset.into());
            let kept = self.saved.looks.entry(preset.into()).or_default();
            values.extend(std::mem::take(kept));
            *kept = values;
        }
        self.revision += 1;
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
        // Not every pack offers the camera.
        look.retain(|id, _| self.pack().settings.control(id).is_some());
        let (settings, preset, own) = if shader {
            let settings = &self.pack().settings;
            let from = self.mine().map_or(&self.saved.preset, |o| &o.from);
            let chosen = settings.presets.iter().find(|p| p.id == *from);
            let preset = chosen.map_or_else(|| usual(self.pack()), |p| &p.id);
            (settings, preset, &look)
        } else {
            look = self.saved.game.clone();
            if let Some(pad) = self.saved.pads.get(&self.pad) {
                look.retain(|id, _| !of_pad(id));
                look.extend(pad.values.clone());
            }
            (&self.game, "default", &look)
        };
        settings.resolve(preset, own).unwrap_or_default()
    }
    /// Another controller is in use. It may have settings of its own.
    pub fn pad_is(&mut self, make: &str) {
        if self.pad != make {
            self.pad = make.into();
            self.revision += 1;
            self.resolve();
        }
    }
    pub fn pad_own(&self) -> bool {
        self.saved.pads.contains_key(&self.pad)
    }
    /// Its own settings start as those of all the others.
    pub fn set_pad_own(&mut self, own: bool) {
        if self.pad.is_empty() || own == self.pad_own() {
            return;
        }
        if own {
            let values = self.saved.game.iter().filter(|(id, _)| of_pad(id));
            let values = values.map(|(k, v)| (k.clone(), v.clone())).collect();
            let binds = self.saved.binds.clone();
            self.saved
                .pads
                .insert(self.pad.clone(), OwnPad { values, binds });
        } else {
            self.saved.pads.remove(&self.pad);
        }
        self.revision += 1;
        self.resolve();
    }
    /// What a button of the controller or a part of the radial menu does: one of
    /// `pads::ACTIONS`, or the id of a key of the game or of a plugin.
    pub fn bound(&self, id: &str) -> &str {
        let pad = self.saved.pads.get(&self.pad);
        let binds = pad.map_or(&self.saved.binds, |p| &p.binds);
        binds.get(id).map_or_else(|| self.text(id), |s| s)
    }
    pub fn bind(&mut self, id: &str, what: &str) {
        let known =
            |id: &str| crate::pads::BUTTONS.contains(&id) || crate::pads::WHEEL.contains(&id);
        if !known(id) || !what.contains('.') && !self.offers(id, what) {
            return;
        }
        let pad = self.saved.pads.get_mut(&self.pad);
        let binds = pad.map_or(&mut self.saved.binds, |p| &mut p.binds);
        if what.contains('.') {
            binds.insert(id.into(), what.into());
        } else {
            binds.remove(id);
            self.choose(id, what);
        }
        self.revision += 1;
    }
    fn offers(&self, id: &str, value: &str) -> bool {
        let control = self.game.control(id);
        control.is_some_and(|c| self.choices(c).any(|v| v == value))
    }
    /// Without the menu pets that the player doesn't have.
    fn choices<'a>(&'a self, c: &'a Control) -> impl Iterator<Item = &'a String> {
        let all = c.choices.iter().flatten();
        all.filter(|v| {
            let pet = (c.id == "home_bird").then_some(v);
            let pet = pet.and_then(|v| cosmetics::pet(v));
            pet.is_none_or(|p| self.owned.contains(&p.id))
        })
    }
    /// What belongs to the player, by id.
    pub fn owns(&mut self, ids: Vec<String>) {
        if self.owned != ids {
            self.owned = ids;
            self.revision += 1;
        }
    }
    /// Who is beside the player on the main menu: a pet of theirs or, without one, the bird.
    pub fn pet(&self) -> Option<&'static cosmetics::Cosmetic> {
        cosmetics::chosen(self.text("home_bird"), &self.owned)
    }
    pub fn num(&self, id: &str) -> f32 {
        let values = self.values(false);
        values.get(id).and_then(|v| v.as_f64()).unwrap_or(0.) as f32
    }
    pub fn text(&self, id: &str) -> &str {
        let values = self.values(false);
        values.get(id).and_then(|v| v.as_str()).unwrap_or_default()
    }
    /// Sparrow's colors and what else the menus and the HUD have in common. Themes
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
        for id in ["fullbright", "blur"] {
            if let Some(set) = old.remove(id) {
                let amount = set.get("amount").and_then(|v| v.as_f64()).unwrap_or(0.) / 100.;
                // Only shaders that have the effect take it.
                self.set(id, amount.into());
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
    /// Whether the world has Sparrow's light. Otherwise it looks like Minecraft's.
    pub fn shaders(&self) -> bool {
        !self.pack().plain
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
                offered(pack, &mut self.saved.shader);
                self.revision += 1;
                self.resolve();
                Ok(true)
            }
        }
    }
    pub fn choose_pack(&mut self, id: &str) {
        if id != self.saved.pack
            && let Some(pack) = self.packs.iter().find(|p| p.id == id)
        {
            let last = self.saved.last.get(id);
            let last = last.filter(|look| has(pack, &self.saved.own, look));
            let look = last.map_or_else(|| usual(pack), |l| l).to_string();
            self.go(id.to_string(), look);
        }
    }
    /// Use a look, with whatever the player changed about it earlier.
    fn go(&mut self, pack: String, look: String) {
        let edits = self.lift();
        let old = std::mem::replace(&mut self.saved.pack, pack);
        let before = std::mem::replace(&mut self.saved.preset, look);
        if !edits.is_empty() {
            self.saved.looks.insert(looks::key(&old, &before), edits);
        }
        self.saved.last.insert(old, before);
        let key = looks::key(&self.saved.pack, &self.saved.preset);
        let earlier = self.saved.looks.remove(&key).unwrap_or_default();
        self.saved.shader.extend(earlier);
        let mut values = std::mem::take(&mut self.saved.shader);
        offered(self.pack(), &mut values);
        self.saved.shader = values;
        self.eased.0.clear();
        self.revision += 1;
        self.resolve();
    }

    fn find(&self, id: &str) -> Option<(bool, &Control)> {
        let game = self.game.control(id).map(|c| (false, c));
        game.or_else(|| self.pack().settings.control(id).map(|c| (true, c)))
    }
    fn put(&mut self, shader: bool, id: &str, value: serde_json::Value) {
        let own = if shader {
            &mut self.saved.shader
        } else {
            match self.saved.pads.get_mut(&self.pad).filter(|_| of_pad(id)) {
                Some(pad) => &mut pad.values,
                None => &mut self.saved.game,
            }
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
            (Kind::Choice, Some(_)) => {
                let list: Vec<_> = self.choices(c).collect();
                let at = list
                    .iter()
                    .position(|v| now.as_ref() == Some(&(&***v).into()));
                (&**list[(at.unwrap_or(0) + 1) % list.len()]).into()
            }
            _ => return,
        };
        self.put(shader, id, next);
    }
    pub fn choose(&mut self, id: &str, value: &str) {
        if let Some((shader, c)) = self.find(id)
            && self.choices(c).any(|v| v == value)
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
            // Classic has all of Minecraft's, except what only makes sense in another look.
            let classic = self.packs.iter().find(|p| p.id == looks::FIRST.0);
            let classic = classic.filter(|_| MINECRAFT.contains(&&**id));
            let found = match classic {
                Some(pack) => pack.settings.control(id).map(|c| (&pack.settings, true, c)),
                None => self.find(id).map(|(shader, c)| {
                    let settings = if shader {
                        &self.pack().settings
                    } else {
                        &self.game
                    };
                    (settings, shader, c)
                }),
            };
            let Some((settings, shader, c)) = found else {
                if MINECRAFT.contains(&&**id) {
                    self.known.insert(id.clone());
                    self.held.insert(id.clone(), value.clone());
                }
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
            accept(settings, &mut one);
            self.known.insert(id.clone());
            if MINECRAFT.contains(&&**id) {
                self.held.extend(one);
            } else if shader {
                self.saved.shader.extend(one);
            } else {
                self.saved.game.extend(one);
            }
        }
        if !self.saved.taken && self.held.contains_key("graphics") {
            self.take_over();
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
    /// Use one of the shader's presets, one of the player's own looks, or a preset
    /// of another one of Sparrow's shaders.
    pub fn preset(&mut self, id: &str) {
        let own = self.saved.own.iter().find(|o| o.id == id);
        let pack = own.map(|o| o.pack.clone()).unwrap_or_else(|| {
            let here = has(self.pack(), &[], id);
            let other = looks::pack_of(id).filter(|_| !here).map(|p| p.0.into());
            other.unwrap_or_else(|| self.pack().id.clone())
        });
        let found = self.packs.iter().find(|p| p.id == pack);
        if found.is_some_and(|p| has(p, &self.saved.own, id)) && id != self.saved.preset {
            self.go(pack, id.into());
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
        } else if self.saved.own.len() < OWN_LOOKS {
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
                pack: self.saved.pack.clone(),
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
        let (pack, id) = (self.pack(), &self.saved.preset);
        let shipped = pack.settings.presets.iter().find(|p| p.id == *id);
        match (self.mine(), looks::pack_of(id), shipped) {
            (Some(own), ..) => own.label.clone(),
            (_, Some((of, _)), _) if of == pack.id => looks::name(id),
            (_, _, Some(p)) if pack.settings.presets.len() > 1 => {
                format!("{}, {}", pack.name, p.label)
            }
            _ => pack.name.clone(),
        }
    }
    /// Two looks with one name can't be told apart.
    fn free_label(&self, wanted: &str) -> String {
        let wanted: String = wanted.trim().chars().take(24).collect();
        let own = self.saved.own.iter();
        let own = own.filter(|o| o.id != self.saved.preset).map(|o| &o.label);
        let taken: Vec<_> = own
            .chain(self.pack().settings.presets.iter().map(|p| &p.label))
            .chain(self.packs.iter().map(|p| &p.name))
            .map(|l| l.to_lowercase())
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
        self.saved.binds.clear();
        if let Some(pad) = self.saved.pads.get_mut(&self.pad) {
            pad.binds.clear();
        }
        self.saved.looks.clear();
        self.lift();
        let (pack, look) = looks::FIRST;
        self.go(pack.into(), look.into());
        self.saved.looks.clear();
        self.saved.last.clear();
    }

    /// Everything the menu shows.
    pub fn data(&self) -> [(String, Value); 5] {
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
                let choices = self.choices(c);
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
                // Not every game can do what its settings say.
                let used = |c: &&Control| {
                    let games = MINECRAFT.contains(&&*c.id) || !shader;
                    !games || BASIC.contains(&&*c.id) || self.known.contains(&c.id)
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
            let key = looks::key(&self.saved.pack, id);
            let kept = self.saved.looks.contains_key(&key);
            Value::map([
                ("own", false.into()),
                ("changed", (kept || (on && self.edited())).into()),
                ("id", id.into()),
                ("label", label.into()),
                ("on", on.into()),
            ])
        };
        let presets = self.pack().settings.presets.iter();
        let presets = presets.map(|p| item(&p.id, &p.label, p.id == self.saved.preset));
        let own = self.saved.own.iter().filter(|o| o.pack == self.saved.pack);
        let own = own.map(|o| {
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
        let packs = packs.map(|p| {
            Value::map([
                ("id", p.id.as_str().into()),
                ("label", p.name.as_str().into()),
                ("note", p.note.as_str().into()),
                ("plain", p.plain.into()),
                ("on", (p.id == self.saved.pack).into()),
            ])
        });
        let shader = Value::map([
            ("on", self.shaders().into()),
            ("pack", self.saved.pack.as_str().into()),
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
            ("leave_ask".into(), self.on("leave_ask").into()),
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
        "gui" => "gui scale hud interface size",
        "s_master" => "master volume mute",
        "bright" => "gamma dark darker brighter",
        "calm" => "animation accessibility",
        "color_eyes" | "color_help" => "colour blind colorblind daltonism vision filter",
        id if id.starts_with("pad") => "controller gamepad joystick xbox playstation button",
        "read_menus" | "read_chat" | "read_speed" => "narrator voice speak screen reader blind",
        "music_yield" => "media music spotify youtube mute pause",
        "quick_items" => "mouse tweaks inventory shift wheel",
        "leave_ask" => "confirm disconnect quit",
        "server_rules" => "banned blocked disabled forbidden cheat allow hypixel mods plugins",
        "creative_view" => "items blocks search split side by side survival inventory",
        "view" => "view chunks lag slow fps",
        "match_view" => "view chunks lag slow fps multiplayer automatic",
        "fullbright" => "gamma night dark darker brighter bright",
        "night" => "dark",
        "exposure" => "dark darker bright brighter",
        "blur" => "motion",
        "sensitivity" => "speed dpi",
        "keep_cursor" => "mouse centre center inventory gui",
        "away_volume" => "background unfocused quiet mute alt tab",
        "up_down" => "vertical sensitivity y axis",
        "raw_mouse" => "acceleration dpi polling",
        "shadows" | "particles" | "mc_particles" => "lag slow fps",
        "fullscreen" => "full screen borderless window f11",
        "s_records" => "discs noteblocks",
        "s_hostile" => "mobs monsters",
        "s_friendly" => "mobs animals passive",
        "s_ambient" => "ambient ambience cave environment",
        "invert" => "inverted y axis",
        "touch" => "touch tablet",
        "chat_opacity" => "transparent transparency",
        "chat_scale" | "menu_size" => "size font bigger larger smaller",
        "chat_links" | "chat_ask" => "url web",
        "chat_colors" => "colour",
        "debug_less" => "reduced debug info f3",
        "unicode" => "force letters text",
        id if id.starts_with("sk_") => "skin layers outer overlay",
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
        o.preset("enhanced3");
        o.slide("fov", 1.);
        o.slide("fog", 0.333);
        o.choose("shadow_detail", "1024");
        o.choose("shadow_detail", "Impossible");
        o.save().unwrap();
        let (o, _) = Options::open(&path, 70.).unwrap();
        assert_eq!((o.lens("fov"), o.on("invert")), (120., true));
        assert!(o.num("sensitivity") > 0. && o.shaders() && o.edited());
        assert_eq!((o.lens("fog"), o.lens("shadow_detail")), (0.65, 0.));
        assert_eq!(o.label(), "Enhanced 3");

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
    fn only_menu_pets_of_the_player_can_be_chosen() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("options.json");
        fs::write(&path, r#"{"schema": 1, "game": {"home_bird": false}}"#).unwrap();
        let (mut o, problem) = Options::open(&path, 70.).unwrap();
        assert_eq!((problem, o.text("home_bird")), (None, cosmetics::NOBODY));
        // The setting knows all of them, by their names.
        let all = o
            .game
            .control("home_bird")
            .unwrap()
            .choices
            .clone()
            .unwrap();
        let pets = cosmetics::all().iter().filter(|c| c.kind == "Menu pet");
        let pets = pets.map(|c| c.name.as_str());
        let named = std::iter::once(cosmetics::BIRD).chain(pets);
        assert!(all.iter().eq(named.chain([cosmetics::NOBODY])));
        o.choose("home_bird", "Bat");
        assert_eq!(o.text("home_bird"), cosmetics::NOBODY);
        o.press("home_bird");
        assert_eq!(o.text("home_bird"), cosmetics::BIRD);
        o.owns(vec!["menu_pet_bat".into()]);
        o.press("home_bird");
        assert_eq!(o.pet().unwrap().name, "Bat");
        // Refunded, and bought again.
        o.owns(Vec::new());
        assert!(o.pet().is_none());
        o.owns(vec!["menu_pet_bat".into()]);
        assert!(o.pet().is_some());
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
        o.preset("photoreal2");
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
    fn every_setting_can_be_seen() {
        let news = include_str!("../../../mod/src/kestrel/News.java");
        let dir = tempfile::tempdir().unwrap();
        let (o, _) = Options::open(&dir.path().join("o.json"), 70.).unwrap();
        for c in o.game.pages.iter().flat_map(|p| &p.controls) {
            let id = &*c.id;
            // The bridge says by itself whether these two are there.
            let bridge = ["mc_menus", "raw_mouse"].contains(&id);
            let sent = news.contains(&format!("\"{id}\""));
            assert!(bridge || sent || BASIC.contains(&id), "{id}");
        }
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
        // Two only show once adaptive quality is on, and one without measured dead zones.
        assert_eq!(count(&o), BASIC.len() - 3);
        let from_game = serde_json::json!({
            "view": 11.6, "debug_less": true, "s_music": 900, "gui": "Nonsense",
            "fov": 90, "unknown": 1, "chat_links": false
        });
        o.adopt(from_game.as_object().unwrap());
        assert_eq!((o.num("view"), o.lens("fov")), (12., 90.));
        assert_eq!((o.on("debug_less"), o.text("gui")), (true, "Auto"));
        assert_eq!(count(&o), BASIC.len() + 2);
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
        o.preset("enhanced2");
        o.type_in("fov", "61");
        assert!(
            !o.edited(),
            "The camera belongs to the player, not to a look"
        );
        let before = o.lens("lamps");
        o.type_in("lamps", "35%");
        assert!((o.lens("lamps") - 0.35).abs() < 1e-6 && o.edited());
        o.preset("enhanced3");
        assert!(!o.edited() && o.lens("lamps") != 0.35 && o.lens("fov") == 61.);
        o.preset("enhanced2");
        assert!((o.lens("lamps") - 0.35).abs() < 1e-6);
        o.look_save(true);
        assert_eq!((o.label().as_str(), o.edited()), ("My enhanced 2", false));
        o.look_rename("Enhanced");
        assert_eq!(o.label(), "Enhanced 2");
        o.type_in("lamps", "50");
        o.look_undo();
        assert!((o.lens("lamps") - 0.35).abs() < 1e-6);
        o.save().unwrap();
        let (mut o, _) = Options::open(&path, 70.).unwrap();
        assert_eq!(o.label(), "Enhanced 2");
        assert!((o.lens("lamps") - 0.35).abs() < 1e-6);
        o.look_delete();
        assert_eq!(
            (o.label().as_str(), o.lens("lamps")),
            ("Enhanced 2", before)
        );
    }

    #[test]
    fn effects_that_were_plugins_become_settings() {
        let dir = tempfile::tempdir().unwrap();
        let (mut o, _) = Options::open(&dir.path().join("o.json"), 70.).unwrap();
        o.preset("enhanced2");
        let set = |n: f64| BTreeMap::from([("amount".to_string(), n.into())]);
        let old = [("blur", set(30.)), ("fullbright", set(100.))];
        o.adopt_looks(old.map(|(id, v)| (id.to_string(), v)).into());
        // Enhanced has no fullbright.
        assert!((o.lens("blur") - 0.3).abs() < 1e-6 && o.lens("fullbright") == 0.);
        assert!(!o.looks().contains_key("blur"), "It is no look of the HUD");
        o.preset("fancy");
        assert_eq!(o.lens("blur"), 0.);
    }

    #[test]
    fn minecraft_draws_the_way_the_shader_says() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("o.json");
        let (mut o, _) = Options::open(&path, 70.).unwrap();
        let from_game = serde_json::json!({
            "graphics": "Fast", "smooth": "Full", "bright": 80, "old_clouds": "Fast",
            "mc_particles": "All", "entity_shadows": true, "mip": 4, "alt_blocks": true,
            "mc_fog": true, "mc_clear_water": false, "mc_sky": true, "mc_weather": true,
            "mc_vignette": true, "mc_moves": true, "mc_connected": true, "mc_leaves": false,
            "mc_layers": false
        });
        let game = from_game.as_object().unwrap();
        o.adopt(game);
        // Nothing changes for somebody who had set up Minecraft their way.
        assert!(o.take_changed().is_empty());
        assert_eq!((o.label().as_str(), o.edited()), ("Classic fast", true));
        assert_eq!(o.look()["bright"], 80.);
        o.preset("fantasy2");
        let changed = o.take_changed();
        assert_eq!(
            (&changed["graphics"], &changed["old_clouds"]),
            (&"Fancy".into(), &"Off".into())
        );
        assert!(!changed.contains_key("smooth"));
        // Numbers of the game's that a slider can't have don't come back as changes.
        o.choose_pack("classic");
        assert_eq!(o.label(), "Classic fast");
        let changed = o.take_changed();
        assert_eq!(
            (&changed["graphics"], changed.contains_key("bright")),
            (&"Fast".into(), false)
        );
        o.save().unwrap();
        // A new game hears all of it at once.
        let (mut o, _) = Options::open(&path, 70.).unwrap();
        assert_eq!(o.take_changed()["bright"], 80.);
        o.adopt(game);
        assert!(o.take_changed().is_empty());
        // Fast leaves have no holes in Classic, whatever Competitive was set to.
        o.preset("competitive");
        let [_, (_, shader), ..] = o.data();
        let pages = shader.field("pages").list().to_vec();
        let mut all = pages
            .iter()
            .flat_map(|p| p.field("controls").list().to_vec());
        assert!(
            all.any(|c| *c.field("id").text() == *"mc_leaves"),
            "The menu hides it"
        );
        o.set("mc_leaves", true.into());
        assert_eq!(o.take_changed()["mc_leaves"], true);
        o.choose_pack("classic");
        assert_eq!(o.take_changed()["mc_leaves"], false);
        o.preset("competitive");
        o.reset();
        assert_eq!(o.label(), "Classic fancy");
    }

    #[test]
    fn options_from_before_the_five_shaders_come_along() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("o.json");
        let old = r##"{"schema":1,"game":{"invert":true,"bright":60,"particles":"Fewer"},
            "pack":"","preset":"own-1","shader":{"fov":95,"bloom":0.7},
            "looks":{"original":{"fullbright":1,"blur":0.4}},
            "own":[{"id":"own-1","label":"Dusk","from":"cinematic","values":{"warmth":0.5,"lava":"Realistic"}}]}"##;
        fs::write(&path, old).unwrap();
        let (mut o, notice) = Options::open(&path, 70.).unwrap();
        assert!(notice.is_none(), "{notice:?}");
        assert_eq!((o.label().as_str(), &*o.pack().id), ("Dusk", "enhanced"));
        assert_eq!((o.lens("fov"), o.lens("warmth")), (95., 0.5));
        assert!(o.edited() && o.on("invert"));
        assert_eq!(
            fs::read_to_string(path.with_extension("before-shaders.json")).unwrap(),
            old
        );
        o.adopt(
            serde_json::json!({"graphics": "Fancy", "bright": 60})
                .as_object()
                .unwrap(),
        );
        o.preset("fancy");
        assert_eq!(
            (o.lens("fullbright"), &o.look()["bright"]),
            (1., &60.0.into())
        );
        o.preset("own-1");
        assert_eq!((o.pack().name.as_str(), o.lens("bloom")), ("Enhanced", 0.7));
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
        assert_eq!(shown(&o), (6, 2, 3));
        o.choose_pack("tiny");
        assert_eq!(shown(&o), (6, 1, 1));
        assert!(o.shaders() && o.lens("scale") == 0.5 && o.lens("fov") == 70.);
        o.save().unwrap();
        assert_eq!(Options::open(&path, 70.).unwrap().0.pack().name, "Tiny");
        // Without its pack it is Minecraft's look again.
        fs::remove_dir_all(&folder).unwrap();
        assert!(!Options::open(&path, 70.).unwrap().0.shaders());
    }
}
