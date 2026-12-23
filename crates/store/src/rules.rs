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
    pub profile: u64,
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
    /// The first rule that fits. `server` is nothing for a world of the player's own.
    pub fn pick(&self, server: Option<&str>, known: impl Fn(u64) -> bool) -> Option<u64> {
        let here = server.map(plain);
        let fits = |r: &&Rule| match &here {
            None => r.server.is_empty(),
            Some(here) => {
                let under = here.strip_suffix(&r.server);
                !r.server.is_empty() && under.is_some_and(|u| u.is_empty() || u.ends_with('.'))
            }
        };
        let mut all = self.list.iter().filter(|r| self.on && known(r.profile));
        all.find(fits).map(|r| r.profile)
    }
    /// Add a rule, or change the one with this id.
    pub fn put(&mut self, id: u64, server: Option<&str>, profile: u64) -> Result<(), String> {
        let server = match server.map(plain) {
            None => String::new(),
            Some(s) if s.is_empty() || s.len() > 253 || s.contains([' ', '/', '\\', '\t']) => {
                return Err("Enter the server's address, such as summit.example.".into());
            }
            Some(s) => s,
        };
        let twin = self
            .list
            .iter()
            .any(|r| r.id != id && r.server == server && r.profile == profile);
        if twin {
            return Err("There is already a rule like this.".into());
        }
        if let Some(rule) = self.list.iter_mut().find(|r| r.id == id) {
            (rule.server, rule.profile) = (server, profile);
            return Ok(());
        }
        if self.list.len() >= MOST {
            return Err("There is no room for more rules.".into());
        }
        let id = self.list.iter().map(|r| r.id).max().unwrap_or(0) + 1;
        self.list.push(Rule {
            id,
            server,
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
        r.put(0, Some(" Bed.Summit.example:25565 "), 2).unwrap();
        r.put(0, Some("summit.example"), 1).unwrap();
        r.put(0, None, 3).unwrap();
        let pick = |r: &Rules, s: Option<&str>| r.pick(s, |id| id != 9);
        assert_eq!(pick(&r, Some("bed.summit.example")), Some(2));
        assert_eq!(pick(&r, Some("PLAY.summit.example.:25570")), Some(1));
        assert_eq!(pick(&r, Some("notsummit.example")), None);
        assert_eq!(pick(&r, None), Some(3));
        assert!(r.put(0, Some("summit.example"), 1).is_err());
        assert!(r.put(0, Some("a b"), 1).is_err() && r.put(0, Some(""), 1).is_err());
        // One whose profile is gone doesn't stop the next.
        r.put(1, Some("bed.summit.example"), 9).unwrap();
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
