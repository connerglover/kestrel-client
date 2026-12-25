//! Which profile to use for which server or world. The launcher edits these
//! rules and the game follows them.
use crate::Kept;
use serde::{Deserialize, Serialize};
use std::path::Path;

pub const FILE: &str = "rules.json";
const MOST: usize = 100;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Rule {
    pub id: u64,
    /// Empty for any world of the player's own.
    #[serde(default)]
    pub server: String,
    /// The folder of one world of the player's own, and what it was called.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub world: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    pub profile: u64,
}
/// Where the player is, or where a rule counts.
#[derive(Clone, Copy, Debug)]
pub enum At<'a> {
    Server(&'a str),
    World { folder: &'a str, name: &'a str },
    Worlds,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Rules {
    pub on: bool,
    pub list: Vec<Rule>,
}
impl Default for Rules {
    fn default() -> Self {
        Self {
            on: true,
            list: Vec::new(),
        }
    }
}

/// An address without its port, the way rules compare them.
pub fn plain(address: &str) -> String {
    let address = address.trim().trim_end_matches('.').to_lowercase();
    // An IPv6 address has several colons and its port behind a bracket.
    let host = match address.strip_prefix('[').and_then(|a| a.split_once(']')) {
        Some((host, _)) => host,
        None if address.matches(':').count() == 1 => address.split(':').next().unwrap_or(""),
        None => &address,
    };
    host.trim_end_matches('.').into()
}

impl Rules {
    pub fn open(home: &Path) -> (Kept<Self>, Option<String>) {
        Kept::open(&home.join(FILE), "Your rules for profiles")
    }
    /// The first rule that fits. One for a single world goes before one for all.
    pub fn pick(&self, at: At, known: impl Fn(u64) -> bool) -> Option<u64> {
        let usable = |r: &&Rule| self.on && known(r.profile);
        let found = match at {
            At::Server(address) => {
                let here = plain(address);
                self.list.iter().filter(usable).find(|r| {
                    let under = here.strip_suffix(&r.server);
                    !r.server.is_empty() && under.is_some_and(|u| u.is_empty() || u.ends_with('.'))
                })
            }
            At::World { folder, .. } => {
                let own = |r: &&Rule| r.server.is_empty() && r.world == folder;
                let one = self.list.iter().filter(usable).find(own);
                return one
                    .map(|r| r.profile)
                    .or_else(|| self.pick(At::Worlds, known));
            }
            At::Worlds => {
                let any = |r: &&Rule| r.server.is_empty() && r.world.is_empty();
                self.list.iter().filter(usable).find(any)
            }
        };
        found.map(|r| r.profile)
    }
    /// The rule that is about exactly this place.
    pub fn about(&self, at: At) -> Option<&Rule> {
        let (server, world) = match at {
            At::Server(address) => (plain(address), ""),
            At::World { folder, .. } => (String::new(), folder),
            At::Worlds => (String::new(), ""),
        };
        let mut all = self.list.iter();
        all.find(|r| r.server == server && r.world == world)
    }
    /// Add a rule, or change the one with this id.
    pub fn put(&mut self, id: u64, at: At, profile: u64) -> Result<(), String> {
        let (server, world, name) = match at {
            At::Server(address) => (Some(plain(address)), "", ""),
            At::World { folder, name } => (None, folder, name),
            At::Worlds => (None, "", ""),
        };
        let server = match server {
            None => String::new(),
            Some(s) if s.is_empty() || s.len() > 253 || s.contains([' ', '/', '\\', '\t']) => {
                return Err("Enter the server's address, such as summit.example.".into());
            }
            Some(s) => s,
        };
        let twin = self
            .list
            .iter()
            .any(|r| r.id != id && r.server == server && r.world == world && r.profile == profile);
        if twin {
            return Err("There is already a rule like this.".into());
        }
        if let Some(rule) = self.list.iter_mut().find(|r| r.id == id) {
            *rule = Rule {
                id,
                server,
                world: world.into(),
                name: name.into(),
                profile,
            };
            return Ok(());
        }
        if self.list.len() >= MOST {
            return Err("There is no room for more rules.".into());
        }
        let id = self.list.iter().map(|r| r.id).max().unwrap_or(0) + 1;
        self.list.push(Rule {
            id,
            server,
            world: world.into(),
            name: name.into(),
            profile,
        });
        Ok(())
    }
    pub fn remove(&mut self, id: u64) {
        self.list.retain(|r| r.id != id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_rule_that_fits_counts() {
        let mut r = Rules::default();
        let summit = At::Server("summit.example");
        r.put(0, At::Server(" Bed.Summit.example:25565 "), 2)
            .unwrap();
        r.put(0, summit, 1).unwrap();
        r.put(0, At::Worlds, 3).unwrap();
        let pick = |r: &Rules, s: Option<&str>| {
            let at = s.map_or(At::Worlds, At::Server);
            r.pick(at, |id| id != 9)
        };
        // One world can have a rule of its own, wherever it is in the list.
        let world = |folder| At::World { folder, name: "" };
        r.put(0, world("Valley"), 4).unwrap();
        assert_eq!(r.pick(world("Valley"), |_| true), Some(4));
        assert_eq!(r.pick(world("Valley"), |id| id != 4), Some(3));
        assert_eq!(r.pick(world("Hills"), |_| true), Some(3));
        assert_eq!(r.about(world("Valley")).map(|r| r.id), Some(4));
        assert!(r.about(world("Hills")).is_none());
        assert_eq!(pick(&r, Some("bed.summit.example")), Some(2));
        assert_eq!(pick(&r, Some("PLAY.summit.example.:25570")), Some(1));
        assert_eq!(pick(&r, Some("notsummit.example")), None);
        assert_eq!(pick(&r, None), Some(3));
        assert!(r.put(0, summit, 1).is_err());
        assert!(r.put(0, At::Server("a b"), 1).is_err() && r.put(0, At::Server(""), 1).is_err());
        // One whose profile is gone doesn't stop the next.
        r.put(1, At::Server("bed.summit.example"), 9).unwrap();
        assert_eq!(pick(&r, Some("bed.summit.example")), Some(1));
        r.remove(3);
        assert_eq!(pick(&r, None), None);
        r.on = false;
        assert_eq!(pick(&r, Some("summit.example")), None);
        assert_eq!(plain("[2001:db8::1]:25565"), "2001:db8::1");
        assert_eq!(plain("2001:db8::1"), "2001:db8::1");
        let old: Rules = serde_json::from_str("{}").unwrap();
        assert!(old.on && old.list.is_empty());
    }
}
