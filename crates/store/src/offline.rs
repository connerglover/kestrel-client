//! Installation-local player preferences. These names carry no identity or
//! authentication authority. Only an explicit edit creates files.

use crate::{Error, Result, disk};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

const FILE: &str = "offline-accounts.json";
const LOCK: &str = "offline-accounts.lock";
const LIMIT: usize = 16 * 1024;
const MAX_SAVED: usize = 32;
const SCHEMA: u8 = 1;
const GUEST: &str = "Guest";

#[derive(Clone, Serialize)]
pub struct OfflinePlayer {
    name: String,
    fov: Option<u8>,
}

impl OfflinePlayer {
    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn fov(&self) -> Option<u8> {
        self.fov
    }
}

// Require named fields, including inside the list. A plain derived struct
// also accepts positional arrays.
#[derive(Deserialize, Serialize)]
#[serde(untagged, deny_unknown_fields)]
enum Record<P> {
    Fields {
        schema: u8,
        selected: String,
        players: P,
    },
}

#[derive(Deserialize)]
#[serde(untagged, deny_unknown_fields)]
enum Saved {
    Player { name: String, fov: Option<u8> },
}

pub struct OfflineAccounts {
    root: PathBuf,
    snapshot: Option<Vec<u8>>,
    players: Vec<OfflinePlayer>,
    selected: usize,
}

impl OfflineAccounts {
    /// The caller chooses an existing, stable local directory. An absent
    /// file starts with Guest. A damaged file never falls back silently.
    pub fn open(root: &Path) -> Result<Self> {
        let root = disk::selected_directory(root)?;
        let snapshot = disk::snapshot_bytes(&root.join(FILE), LIMIT)?;
        let mut players = vec![OfflinePlayer {
            name: GUEST.into(),
            fov: None,
        }];
        let mut selected = 0;
        if let Some(bytes) = &snapshot {
            let Record::Fields {
                schema,
                selected: name,
                players: saved,
            } = serde_json::from_slice::<Record<Vec<Saved>>>(bytes)
                .map_err(|_| Error::Invalid("Invalid offline account data."))?;
            if schema != SCHEMA {
                return Err(Error::UnsupportedSchema);
            }
            if saved.len() > MAX_SAVED {
                return Err(Error::TooLarge);
            }
            for Saved::Player { name, fov } in saved {
                check_new(&players, &name)?;
                check_fov(fov)?;
                players.push(OfflinePlayer { name, fov });
            }
            selected = find(&players, &name)?;
        }
        Ok(Self {
            root,
            snapshot,
            players,
            selected,
        })
    }

    pub fn selected(&self) -> &OfflinePlayer {
        &self.players[self.selected]
    }

    /// The built-in Guest always precedes the saved players.
    pub fn players(&self) -> &[OfflinePlayer] {
        &self.players
    }

    pub fn add(&mut self, name: &str) -> Result<()> {
        check_new(&self.players, name)?;
        let mut players = self.players.clone();
        players.push(OfflinePlayer {
            name: name.into(),
            fov: None,
        });
        self.save(players, self.players.len())
    }

    pub fn select(&mut self, name: &str) -> Result<()> {
        let selected = find(&self.players, name)?;
        self.save(self.players.clone(), selected)
    }

    pub fn remove(&mut self, name: &str) -> Result<()> {
        let index = find(&self.players, name)?;
        if index == 0 {
            return Err(Error::Invalid("The built-in player cannot be removed."));
        }
        let mut players = self.players.clone();
        players.remove(index);
        let selected = if index == self.selected {
            0
        } else {
            find(&players, self.selected().name())?
        };
        self.save(players, selected)
    }

    pub fn set_fov(&mut self, degrees: Option<u8>) -> Result<()> {
        if self.selected == 0 {
            return Err(Error::Invalid(
                "Select a saved player to change field of view.",
            ));
        }
        check_fov(degrees)?;
        let mut players = self.players.clone();
        players[self.selected].fov = degrees;
        self.save(players, self.selected)
    }

    // Commit the new list and selection together. A failed or stale write
    // leaves both the current view and its original snapshot intact.
    fn save(&mut self, players: Vec<OfflinePlayer>, selected: usize) -> Result<()> {
        let root = disk::selected_directory(&self.root)?;
        let record = Record::Fields {
            schema: SCHEMA,
            selected: players[selected].name.clone(),
            players: &players[1..],
        };
        let bytes = disk::encode(&record, LIMIT)?;
        disk::publish_bytes(&root, FILE, LOCK, &bytes, self.snapshot.as_deref(), LIMIT)?;
        self.snapshot = Some(bytes);
        self.players = players;
        self.selected = selected;
        Ok(())
    }
}

fn find(players: &[OfflinePlayer], name: &str) -> Result<usize> {
    players
        .iter()
        .position(|player| player.name.eq_ignore_ascii_case(name))
        .ok_or(Error::Invalid("Offline player not found."))
}

fn check_new(players: &[OfflinePlayer], name: &str) -> Result<()> {
    if !(1..=16).contains(&name.len())
        || !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
    {
        return Err(Error::Invalid(
            "Use 1 to 16 ASCII letters, numbers or underscores.",
        ));
    }
    if find(players, name).is_ok() {
        return Err(Error::Invalid("This player name is already in use."));
    }
    if players.len() > MAX_SAVED {
        return Err(Error::Invalid("At most 32 offline players can be saved."));
    }
    Ok(())
}

fn check_fov(degrees: Option<u8>) -> Result<()> {
    if degrees.is_some_and(|value| !(30..=100).contains(&value)) {
        return Err(Error::Invalid("Field of view must be 30 to 100 degrees."));
    }
    Ok(())
}
