//! What stays when the game closes: counted things, locked slots, what lies in chests and so on.
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

/// Seconds without anything new before the clock of a tally stops.
const PAUSE: f64 = 60.;
/// Seconds between two times that the file is written.
const PACE: f64 = 30.;

/// What the player got while doing something.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Tally {
    pub items: BTreeMap<String, i64>,
    pub times: BTreeMap<String, i64>,
    pub coins: f64,
    /// How long the player was at it.
    pub seconds: f64,
    #[serde(skip)]
    last: f64,
}
impl Tally {
    pub fn empty(&self) -> bool {
        self.items.is_empty() && self.times.is_empty() && self.coins == 0.
    }
    fn pass(&mut self, now: f64) {
        let passed = now - self.last;
        if self.last > 0. && (0. ..PAUSE).contains(&passed) {
            self.seconds += passed;
        }
        self.last = now;
    }
}
/// One SkyBlock profile.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct Own {
    /// By plugin.
    kept: BTreeMap<String, Value>,
    tallies: BTreeMap<String, Tally>,
}
#[derive(Default)]
pub struct Keep {
    file: PathBuf,
    all: BTreeMap<String, Own>,
    /// The name of the profile that is open now.
    here: String,
    /// Since the game started.
    session: BTreeMap<String, Tally>,
    old: bool,
    saved: f64,
}
impl Keep {
    pub fn open(file: &Path) -> Self {
        let bytes = std::fs::read(file).unwrap_or_default();
        let all = serde_json::from_slice(&bytes).unwrap_or_else(|_| {
            if !bytes.is_empty() {
                // Better a second file than lost numbers.
                let _ = std::fs::rename(file, file.with_extension("json.damaged"));
            }
            BTreeMap::new()
        });
        Self {
            file: file.into(),
            all,
            ..Self::default()
        }
    }
    /// Until the list of players names the profile, everything belongs to the last one.
    pub fn profile(&mut self, name: &str) {
        let name = name.trim_matches(|c: char| !c.is_alphanumeric());
        if !name.is_empty() && self.here != name {
            self.here = name.into();
        }
    }
    fn own(&mut self) -> &mut Own {
        self.all.entry(self.here.clone()).or_default()
    }
    pub fn of(&mut self, id: &str) -> &mut Value {
        self.old = true;
        self.own().kept.entry(id.into()).or_default()
    }
    pub fn read(&self, id: &str) -> &Value {
        const NONE: &Value = &Value::Null;
        self.all
            .get(&self.here)
            .and_then(|o| o.kept.get(id))
            .unwrap_or(NONE)
    }
    pub fn tally(&mut self, id: &str) -> &mut Tally {
        self.old = true;
        self.own().tallies.entry(id.into()).or_default()
    }
    pub fn tally_of(&self, id: &str, whole: bool) -> Tally {
        let one = if whole {
            self.all.get(&self.here).and_then(|o| o.tallies.get(id))
        } else {
            self.session.get(id)
        };
        one.cloned().unwrap_or_default()
    }
    fn both(&mut self, id: &str, now: f64, mut work: impl FnMut(&mut Tally)) {
        let session = self.session.entry(id.into()).or_default();
        session.pass(now);
        work(session);
        let whole = self.tally(id);
        whole.pass(now);
        work(whole);
    }
    pub fn count(&mut self, id: &str, item: &str, n: i64, now: f64) {
        self.both(id, now, |t| *t.items.entry(item.into()).or_default() += n);
    }
    pub fn times(&mut self, id: &str, what: &str, now: f64) {
        self.both(id, now, |t| *t.times.entry(what.into()).or_default() += 1);
    }
    pub fn coins(&mut self, id: &str, coins: f64, now: f64) {
        self.both(id, now, |t| t.coins += coins);
    }
    pub fn forget(&mut self, id: &str) {
        self.session.remove(id);
        self.own().tallies.remove(id);
        self.old = true;
    }
    pub fn save(&mut self, at_once: bool, now: f64) {
        if !self.old || !at_once && now - self.saved < PACE {
            return;
        }
        self.saved = now;
        let bytes = serde_json::to_vec(&self.all).unwrap_or_default();
        // It is tried again with the next change, and playing goes on without it.
        self.old = kestrel_store::write_whole(&self.file, &bytes).is_err();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_was_counted_belongs_to_a_profile_and_stays() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("skyblock.json");
        let mut keep = Keep::open(&file);
        keep.profile("Apple ♲");
        keep.count("fishing", "RAW_FISH", 2, 10.);
        keep.count("fishing", "RAW_FISH", 3, 20.);
        // A long pause doesn't count as fishing.
        keep.times("fishing", "Squid", 500.);
        *keep.of("guard") = serde_json::json!({"slots": [3]});
        keep.profile("");
        assert_eq!(keep.tally_of("fishing", false).items["RAW_FISH"], 5);
        keep.profile("Pear");
        assert!(keep.tally_of("fishing", true).empty() && keep.read("guard").is_null());
        keep.save(true, 0.);

        let mut keep = Keep::open(&file);
        keep.profile("Apple");
        let tally = keep.tally_of("fishing", true);
        assert_eq!((tally.seconds, tally.times["Squid"]), (10., 1));
        assert_eq!(keep.read("guard")["slots"][0], 3);
        assert!(keep.tally_of("fishing", false).empty());
        keep.forget("fishing");
        assert!(keep.tally_of("fishing", true).empty());
        std::fs::write(&file, "{").unwrap();
        Keep::open(&file);
        assert!(folder.path().join("skyblock.json.damaged").is_file());
    }
}
