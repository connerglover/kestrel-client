//! Remembers the last game, so a launcher that was closed meanwhile still finds
//! out that it crashed. While the game runs, the add-on keeps `game.lock` locked
//! and writes in it how the game is doing, see `Life.java`.
use crate::library::{Result, write_whole};
use kestrel_store::own::now;
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs::{self, File, OpenOptions, TryLockError},
    path::Path,
};

const FILE: &str = "last-game.json";
const LOCK: &str = "game.lock";
/// How long Java may take until the add-on is there.
const PATIENCE: u64 = 20;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Last {
    pub profile: u64,
    pub build: u64,
    /// Whether it ran without plugins.
    pub safe: bool,
    pub started: u64,
    pub ended: bool,
    /// Plugins that were on when a game last closed the normal way.
    pub good: Option<Vec<String>>,
    /// Seconds of play since Kestrel counts, by the profile each game started with.
    pub played: BTreeMap<u64, u64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Now {
    /// No game, and nothing to say about the last one.
    Quiet,
    Open,
    Closed,
    Crashed,
}

/// Whether a game holds the lock, and what the last one wrote.
fn lock(root: &Path) -> (bool, String) {
    let Ok(file) = File::open(root.join(LOCK)) else {
        return (false, String::new());
    };
    if matches!(file.try_lock(), Err(TryLockError::WouldBlock)) {
        return (true, String::new());
    }
    drop(file);
    let text = fs::read_to_string(root.join(LOCK));
    (false, text.unwrap_or_default())
}
pub fn open(root: &Path) -> bool {
    lock(root).0
}

impl Last {
    /// A damaged file only means that there is nothing to say.
    pub fn read(root: &Path) -> Self {
        let bytes = fs::read(root.join(FILE)).unwrap_or_default();
        serde_json::from_slice(&bytes).unwrap_or_default()
    }
    fn write(&self, root: &Path) -> Result<()> {
        let bytes = serde_json::to_vec_pretty(self).map_err(|e| e.to_string())?;
        write_whole(&root.join(FILE), &bytes)
            .map_err(|e| format!("Could not note that the game started. {e}"))
    }
    /// The original game is about to start.
    pub fn begin(root: &Path, profile: u64, build: u64, safe: bool) -> Result<()> {
        let mut before = Self::read(root);
        before.count(&root.join(LOCK));
        let last = Self {
            profile,
            build,
            safe,
            started: now(),
            ended: false,
            good: before.good,
            played: before.played,
        };
        // Nothing from the game before may count for this one.
        let empty = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .open(root.join(LOCK));
        empty.map_err(|e| format!("Could not prepare the launch. {e}"))?;
        last.write(root)
    }
    pub fn now(&self, root: &Path) -> Now {
        let (open, wrote) = lock(root);
        match &*wrote {
            _ if open => Now::Open,
            _ if self.ended || self.started == 0 => Now::Quiet,
            "closed" => Now::Closed,
            "" if now().saturating_sub(self.started) < PATIENCE => Now::Open,
            _ => Now::Crashed,
        }
    }
    /// How long it ran, going by when it last wrote in its log.
    pub fn minutes(&self, log: &Path) -> u64 {
        self.seconds(log) / 60
    }
    fn seconds(&self, file: &Path) -> u64 {
        let wrote = fs::metadata(file).and_then(|m| m.modified()).ok();
        let wrote = wrote.and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok());
        wrote.map_or(0, |t| t.as_secs().saturating_sub(self.started))
    }
    /// Add the time of a game that is over, once.
    fn count(&mut self, file: &Path) {
        if !self.ended && self.started != 0 {
            let time = self.seconds(file);
            *self.played.entry(self.profile).or_default() += time;
        }
    }
    /// The game is over. After a normal end, its plugins count as working.
    pub fn end(&mut self, root: &Path, log: &Path, plugins: Option<Vec<String>>) -> Result<()> {
        // The add-on writes its last word when the game closes. After a crash only the log
        // tells.
        let lock = root.join(LOCK);
        self.count(if plugins.is_some() { &lock } else { log });
        self.ended = true;
        if plugins.is_some() && !self.safe {
            self.good = plugins;
        }
        self.write(root)
    }
}

#[test]
fn a_closed_launcher_still_learns_how_the_game_ended() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    assert_eq!(Last::read(root).now(root), Now::Quiet);
    let start = || {
        Last::begin(root, 1, 2, false).unwrap();
        Last::read(root)
    };
    let mut last = start();
    // Java is still starting, and then it isn't.
    assert_eq!(last.now(root), Now::Open);
    last.started -= PATIENCE;
    assert_eq!(last.now(root), Now::Crashed);
    let last = start();
    fs::write(root.join(LOCK), "open").unwrap();
    let game = File::open(root.join(LOCK)).unwrap();
    game.lock().unwrap();
    assert_eq!(last.now(root), Now::Open);
    drop(game);
    assert_eq!(last.now(root), Now::Crashed);
    fs::write(root.join(LOCK), "closed").unwrap();
    assert_eq!(last.now(root), Now::Closed);
    let mut last = Last::read(root);
    last.started -= 600;
    let log = root.join("log");
    last.end(root, &log, Some(vec!["fps".into()])).unwrap();
    let time = last.played[&1];
    assert!((600..700).contains(&time), "{time}");
    // It ends only once.
    last.end(root, &log, Some(vec!["fps".into()])).unwrap();
    assert_eq!(Last::read(root).played[&1], time);
    assert_eq!(Last::read(root).now(root), Now::Quiet);
    // The next game remembers which plugins worked.
    assert_eq!(start().good, Some(vec!["fps".into()]));
}
