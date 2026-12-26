//! Which plugins are on and how they are set, for each profile. The launcher
//! and the game both change this file, so each change starts from what is there.
use crate::{About, Kind, Result, Setting, sketch::Stroke};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::BTreeMap,
    fs,
    io::{ErrorKind, Read},
    path::{Path, PathBuf},
};

/// What a color setting has while it follows the HUD's text.
pub const THEME: &str = "theme";
pub const FILE: &str = "plugins.json";
const LIMIT: u64 = 1 << 20;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct One {
    on: BTreeMap<String, bool>,
    set: BTreeMap<String, BTreeMap<String, Value>>,
    /// Which of Kestrel's plugins existed when this was saved. See `settle`.
    age: u32,
    /// Looks that plugins had before the HUD had themes, until the game made
    /// them into looks of their own. See `take_looks`.
    looks: BTreeMap<String, BTreeMap<String, Value>>,
}
/// These changed how the game draws something before they drew it themselves.
/// Off meant that the game's own version shows, and now it would show nothing.
const GREW: [&str; 3] = ["chat", "scoreboard", "tablist"];
impl One {
    fn settle(mut self) -> Self {
        if self.age == 0 {
            self.on.retain(|id, on| *on || !GREW.contains(&id.as_str()));
        }
        if self.age < 2 {
            self.join_crosshairs();
        }
        if self.age < 3 {
            self.lift_looks();
            self.lift_effects();
        }
        if self.age < 4 {
            self.part_units();
        }
        self.age = 4;
        self
    }
    /// Plugins had their own colors. Those belong to the theme of the HUD now.
    fn lift_looks(&mut self) {
        for (id, set) in &mut self.set {
            let mut look = BTreeMap::new();
            // What someone never changed follows the theme.
            let mut old = |name: &str, usual: Value| set.remove(name).filter(|v| *v != usual);
            if let Some(back) = old("look_back", 60.0.into()) {
                look.insert("alpha".into(), back);
            }
            if let Some(color) = old("look_color", "#f6f6f6".into()) {
                look.insert("text".into(), color.clone());
                look.insert("words".into(), color);
            }
            if let Some(shadow) = old("look_shadow", false.into()) {
                look.insert("shadow".into(), shadow);
            }
            let word = old("look_word", "After".into());
            if word == Some("Before".into()) {
                look.insert("word".into(), "Before".into());
            }
            if id == "keystrokes" {
                if let Some(round) = old("round", 6.0.into()) {
                    let square = round.as_f64() == Some(0.);
                    let corners = if square { "Square" } else { "Round" };
                    look.insert("corners".into(), corners.into());
                    look.insert("radius".into(), round);
                }
                for (name, usual) in [("pressed", "#ffffff"), ("pressed_text", "#161616")] {
                    if let Some(color) = old(name, usual.into()) {
                        look.insert(name.into(), color);
                    }
                }
            }
            if word == Some("Hidden".into()) {
                set.insert("look_label".into(), false.into());
            }
            // Everything is about twice as large now.
            if let Some(size) = set.get("look_size").and_then(Value::as_f64)
                && size > 1.
            {
                set.insert("look_size".into(), (size / 2.).max(1.).into());
            }
            if !look.is_empty() {
                self.looks.insert(id.clone(), look);
            }
        }
    }
    /// Some plugins had their unit where others have their name.
    fn part_units(&mut self) {
        for (id, set) in &mut self.set {
            let hidden = |v: Option<&Value>| v == Some(&Value::from(false));
            if matches!(&**id, "fps" | "cps" | "speed" | "reach") && hidden(set.get("look_label")) {
                set.insert("look_unit".into(), false.into());
                if id != "reach" {
                    set.remove("look_label");
                }
            }
            if id == "ping" && hidden(set.remove("unit").as_ref()) {
                set.insert("look_unit".into(), false.into());
            }
        }
    }
    /// These were plugins and are settings of the picture now, which the game
    /// takes over together with the looks.
    fn lift_effects(&mut self) {
        for (id, usual) in [("fullbright", 100.), ("blur", 40.)] {
            let set = self.set.remove(id).unwrap_or_default();
            if self.on.remove(id) == Some(true) {
                let amount = set.get("amount").cloned().unwrap_or(usual.into());
                self.looks
                    .insert(id.into(), [("amount".into(), amount)].into());
            }
        }
    }
    /// The crosshair and its reactions were two plugins.
    fn join_crosshairs(&mut self) {
        let old = self.set.remove("reactive_crosshair").unwrap_or_default();
        if self.on.remove("reactive_crosshair") != Some(true) {
            return;
        }
        let shown = self.on.insert("crosshair".into(), true) == Some(true);
        let set = self.set.entry("crosshair".into()).or_default();
        if !shown {
            set.insert("shape".into(), "Minecraft".into());
        }
        for (was, id, usual) in [
            ("player", "player", Value::from("Both")),
            ("color", "tint", "#ff4d4d".into()),
            ("moving", "moving", "Stay".into()),
            ("hit", "hit", true.into()),
        ] {
            set.insert(id.into(), old.get(was).cloned().unwrap_or(usual));
        }
    }
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Saved {
    schema: u32,
    profiles: BTreeMap<u64, One>,
}

#[derive(Clone, Debug)]
pub struct Choices {
    path: PathBuf,
    profile: u64,
    saved: Saved,
    /// The color of the HUD's text, as #rrggbb.
    ink: String,
    /// Whether the stroke in a drawing draws or wipes.
    pub(crate) brush: bool,
    /// The line or circle that is being drawn.
    pub(crate) stroke: Option<Stroke>,
    /// Drawings from before each change, by the setting they belong to.
    pub(crate) drawings: Vec<(String, Value)>,
}

/// The nearest value a plugin's setting allows. Its colors can follow the theme.
fn fit(setting: &Setting, value: &Value) -> Option<Value> {
    if setting.kind == Kind::Color && value == THEME {
        return Some(THEME.into());
    }
    setting.fit(value)
}

fn from_backup(choices: &Value) -> Result<One> {
    serde_json::from_value(choices.clone())
        .map(One::settle)
        .map_err(|_| "The plugin choices in this backup are damaged.".into())
}

impl Choices {
    pub fn open(path: &Path, profile: u64) -> (Self, Option<String>) {
        let (saved, problem) = match read(path) {
            Ok(saved) => (saved, None),
            Err(e) => {
                let _ = fs::rename(path, path.with_extension("json.damaged"));
                (Saved::default(), Some(e))
            }
        };
        let path = path.into();
        (
            Self {
                path,
                profile,
                saved,
                ink: "#f2e6cf".into(),
                brush: true,
                stroke: None,
                drawings: Vec::new(),
            },
            problem,
        )
    }
    /// Take over what someone else saved. Returns whether anything is different.
    pub fn refresh(&mut self) -> bool {
        match read(&self.path) {
            Ok(new) if new != self.saved => {
                self.saved = new;
                true
            }
            _ => false,
        }
    }
    pub fn profile(&mut self, id: u64) {
        self.drawings.clear();
        self.profile = id;
    }
    /// The profile that everything here is about.
    pub fn at(&self) -> u64 {
        self.profile
    }
    fn one(&self) -> Option<&One> {
        self.saved.profiles.get(&self.profile)
    }
    /// Whether the player ever chose plugins for this profile.
    pub fn begun(&self) -> bool {
        self.one().is_some()
    }
    pub fn on(&self, about: &About) -> bool {
        let chosen = self.one().and_then(|o| o.on.get(&about.id));
        chosen.copied().unwrap_or(about.on)
    }
    pub fn value(&self, about: &About, id: &str) -> Value {
        let Some(setting) = about.setting(id) else {
            return Value::Null;
        };
        let own = self.one().and_then(|o| o.set.get(&about.id)?.get(id));
        let own = own.and_then(|v| fit(setting, v));
        own.unwrap_or_else(|| setting.default.clone())
    }
    /// The same with the color that shows, for one that follows the theme.
    pub fn seen(&self, about: &About, id: &str) -> Value {
        match self.value(about, id) {
            v if v == THEME => self.ink.as_str().into(),
            v => v,
        }
    }
    /// Take over the color of the HUD's text. Returns whether it is another one.
    pub fn follow(&mut self, ink: String) -> bool {
        std::mem::replace(&mut self.ink, ink) != self.ink
    }
    /// All settings the way the plugin sees them.
    pub fn numbers(&self, about: &About) -> Vec<f32> {
        let all = about.settings.iter();
        all.map(|s| s.number(&self.seen(about, &s.id))).collect()
    }

    fn change(&mut self, edit: impl FnOnce(&mut One)) -> Result<()> {
        self.refresh();
        let one = self.saved.profiles.entry(self.profile);
        edit(one.or_insert_with(|| One::default().settle()));
        self.write()
    }
    fn write(&mut self) -> Result<()> {
        self.saved.schema = 1;
        let failed = |e: &dyn std::fmt::Display| format!("Could not save your plugins. {e}");
        let bytes = serde_json::to_vec_pretty(&self.saved).map_err(|e| failed(&e))?;
        let next = self
            .path
            .with_extension(format!("json.{}", std::process::id()));
        fs::write(&next, bytes).map_err(|e| failed(&e))?;
        fs::rename(&next, &self.path).map_err(|e| failed(&e))
    }
    pub fn switch(&mut self, id: &str, on: bool) -> Result<()> {
        self.change(|o| {
            o.on.insert(id.into(), on);
        })
    }
    /// Values that don't fit the setting are ignored.
    pub fn set(&mut self, about: &About, id: &str, value: &Value) -> Result<()> {
        let Some(value) = about.setting(id).and_then(|s| fit(s, value)) else {
            return Ok(());
        };
        if value == self.value(about, id) {
            return Ok(());
        }
        self.change(|o| {
            o.set
                .entry(about.id.clone())
                .or_default()
                .insert(id.into(), value);
        })
    }
    /// Put a plugin's settings back to how it came.
    pub fn reset(&mut self, id: &str) -> Result<()> {
        self.change(|o| {
            o.set.remove(id);
        })
    }
    /// Looks from before the HUD had themes. Call `drop_looks` once they are kept elsewhere.
    pub fn looks(&self) -> BTreeMap<String, BTreeMap<String, Value>> {
        self.one().map(|o| o.looks.clone()).unwrap_or_default()
    }
    pub fn drop_looks(&mut self) -> Result<()> {
        self.change(|o| o.looks.clear())
    }
    /// Leave a plugin off in every profile until the player decides again.
    pub fn rest(&mut self, id: &str) -> Result<()> {
        self.refresh();
        for one in self.saved.profiles.values_mut() {
            one.on.remove(id);
        }
        self.write()
    }
    /// All of a profile's choices, for a backup.
    pub fn export(&self, id: u64) -> Value {
        let one = self.saved.profiles.get(&id);
        one.map_or(Value::Null, |o| serde_json::to_value(o).unwrap_or_default())
    }
    /// Put choices from a backup in the place of a profile's own.
    pub fn import(&mut self, id: u64, choices: &Value) -> Result<()> {
        if choices.is_null() {
            return self.forget(id);
        }
        let one = from_backup(choices)?;
        self.refresh();
        self.saved.profiles.insert(id, one);
        self.write()
    }
    /// The same without saving, to look at what a backup has.
    pub fn preview(&mut self, id: u64, choices: &Value) -> Result<()> {
        self.profile = id;
        if choices.is_null() {
            self.saved.profiles.remove(&id);
        } else {
            self.saved.profiles.insert(id, from_backup(choices)?);
        }
        Ok(())
    }
    /// Remove a profile's choices, so plugins are how they came.
    pub fn forget(&mut self, id: u64) -> Result<()> {
        self.refresh();
        if self.saved.profiles.remove(&id).is_none() {
            return Ok(());
        }
        self.write()
    }
    /// Give a new profile the choices of another.
    pub fn copy(&mut self, from: u64, to: u64) -> Result<()> {
        let Some(one) = self.saved.profiles.get(&from).cloned() else {
            return Ok(());
        };
        let before = std::mem::replace(&mut self.profile, to);
        let done = self.change(|o| *o = one);
        self.profile = before;
        done
    }
}

fn read(path: &Path) -> Result<Saved> {
    let file = match fs::File::open(path) {
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(Saved::default()),
        file => file.map_err(|e| format!("Could not read your plugin choices. {e}"))?,
    };
    let mut bytes = Vec::new();
    let _ = file.take(LIMIT).read_to_end(&mut bytes);
    let mut saved: Saved = serde_json::from_slice(&bytes).map_err(|_| {
        String::from("Your plugin choices were damaged, so plugins are back to their defaults.")
    })?;
    for one in saved.profiles.values_mut() {
        *one = std::mem::take(one).settle();
    }
    Ok(saved)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parts_that_grew_come_back_once() {
        let old = r#"{"on": {"chat": false, "tablist": false, "scoreboard": true, "fps": false}}"#;
        let one = serde_json::from_str::<One>(old).unwrap().settle();
        let left: Vec<_> = one.on.iter().map(|(id, on)| (id.as_str(), *on)).collect();
        assert_eq!(left, [("fps", false), ("scoreboard", true)]);
        // Turning one off afterwards stays that way.
        let mut one = one;
        one.on.insert("chat".into(), false);
        assert_eq!(one.settle().on.get("chat"), Some(&false));
    }

    #[test]
    fn effects_that_were_plugins_wait_for_the_settings() {
        let old = r#"{"age": 2, "on": {"fullbright": true, "blur": false, "fps": true}, "set": {"blur": {"amount": 60.0}}}"#;
        let one = serde_json::from_str::<One>(old).unwrap().settle();
        assert_eq!(one.on.keys().collect::<Vec<_>>(), ["fps"]);
        assert!(one.set.is_empty() && one.looks.len() == 1);
        assert_eq!(one.looks["fullbright"]["amount"], Value::from(100.));
    }

    #[test]
    fn old_looks_wait_for_the_theme_of_the_hud() {
        let old = r##"{"age": 2, "set": {
            "fps": {"look_back": 60.0, "look_color": "#ff0000", "look_word": "Hidden", "look_size": 1.5, "low": true},
            "keystrokes": {"round": 0.0, "pressed": "#00ff00", "gap": 4.0, "look_size": 0.8},
            "ping": {"look_shadow": false}}}"##;
        let one = serde_json::from_str::<One>(old).unwrap().settle();
        let left = serde_json::json!({
            "fps": {"look_unit": false, "look_size": 1.0, "low": true},
            "keystrokes": {"gap": 4.0, "look_size": 0.8}, "ping": {}});
        assert_eq!(serde_json::to_value(&one.set).unwrap(), left);
        let looks = serde_json::json!({
            "fps": {"text": "#ff0000", "words": "#ff0000"},
            "keystrokes": {"corners": "Square", "radius": 0.0, "pressed": "#00ff00"}});
        assert_eq!(serde_json::to_value(&one.looks).unwrap(), looks);
        assert_eq!(one.clone().settle(), one, "Only once");
    }

    #[test]
    fn hidden_words_that_were_units_stay_hidden() {
        let old = r#"{"age": 3, "set": {"fps": {"look_label": false}, "reach": {"look_label": false},
            "ping": {"unit": false, "look_label": false}, "memory": {"look_label": false}}}"#;
        let one = serde_json::from_str::<One>(old).unwrap().settle();
        let left = serde_json::json!({"fps": {"look_unit": false},
            "reach": {"look_label": false, "look_unit": false},
            "ping": {"look_label": false, "look_unit": false}, "memory": {"look_label": false}});
        assert_eq!(serde_json::to_value(&one.set).unwrap(), left);
    }

    #[test]
    fn the_two_crosshairs_become_one() {
        let join = |old: &str| serde_json::from_str::<One>(old).unwrap().settle();
        let alone = join(
            r##"{"age": 1, "on": {"reactive_crosshair": true}, "set": {"reactive_crosshair": {"color": "#00ff00"}}}"##,
        );
        let set = &alone.set["crosshair"];
        assert!(alone.on["crosshair"] && !alone.on.contains_key("reactive_crosshair"));
        assert_eq!(
            (&set["shape"], &set["tint"]),
            (&"Minecraft".into(), &"#00ff00".into())
        );
        assert_eq!(
            (&set["player"], &set["hit"]),
            (&"Both".into(), &true.into())
        );
        // With a crosshair of one's own, its shape stays.
        let both = join(
            r#"{"age": 1, "on": {"reactive_crosshair": true, "crosshair": true}, "set": {"crosshair": {"shape": "Dot"}}}"#,
        );
        assert_eq!(both.set["crosshair"]["shape"], "Dot");
        let off = join(r#"{"age": 1, "on": {"reactive_crosshair": false, "crosshair": true}}"#);
        assert!(off.on["crosshair"] && off.set.is_empty());
    }
}
