//! Which plugins are on and how they are set, for each profile. The launcher
//! and the game both change this file, so each change starts from what is there.
use crate::{About, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::BTreeMap,
    fs,
    io::{ErrorKind, Read},
    path::{Path, PathBuf},
};

pub const FILE: &str = "plugins.json";
const LIMIT: u64 = 1 << 20;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct One {
    on: BTreeMap<String, bool>,
    set: BTreeMap<String, BTreeMap<String, Value>>,
    /// Which of Kestrel's plugins existed when this was saved. See `settle`.
    age: u32,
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
        self.age = 2;
        self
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
        self.profile = id;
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
        let own = own.and_then(|v| setting.fit(v));
        own.unwrap_or_else(|| setting.default.clone())
    }
    /// All settings the way the plugin sees them.
    pub fn numbers(&self, about: &About) -> Vec<f32> {
        let all = about.settings.iter();
        all.map(|s| s.number(&self.value(about, &s.id))).collect()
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
        let Some(value) = about.setting(id).and_then(|s| s.fit(value)) else {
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
