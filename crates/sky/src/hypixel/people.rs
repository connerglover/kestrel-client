//! The party, friends and requests, as the server's messages tell of them.
use crate::text::like;

#[derive(Clone, Debug, PartialEq)]
pub struct Friend {
    pub name: String,
    pub place: String,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Asks {
    pub name: String,
    /// Into a party, and not to be friends.
    pub party: bool,
    /// When it is too late to answer.
    pub until: f64,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct People {
    /// Everyone in it, with the player.
    pub party: Vec<String>,
    pub lead: String,
    pub friends: Vec<Friend>,
    /// The player asked for the list of friends.
    pub listed: bool,
    pub asks: Vec<Asks>,
}
/// How many requests and friends are kept.
const MOST: usize = 100;

pub fn is_name(text: &str) -> bool {
    (1..=16).contains(&text.len()) && text.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}
/// A name without the rank in front of it.
pub fn who(text: &str) -> Option<&str> {
    let mut text = text.trim();
    while let Some(rest) = text.strip_prefix('[') {
        text = rest.split_once(']')?.1.trim_start();
    }
    is_name(text).then_some(text)
}

impl People {
    fn add(&mut self, name: &str, me: &str) {
        if self.party.is_empty() {
            self.lead = me.into();
            self.party.push(me.into());
        }
        if self.party.len() < MOST && !self.party.iter().any(|p| p == name) {
            self.party.push(name.into());
        }
    }
    fn gone(&mut self, name: &str) {
        self.party.retain(|p| p != name);
        if self.party.len() < 2 {
            self.none();
        }
    }
    fn none(&mut self) {
        self.party.clear();
        self.lead.clear();
    }
    fn ask(&mut self, name: &str, party: bool, until: f64) {
        self.asks.retain(|a| a.name != name || a.party != party);
        if self.asks.len() < MOST {
            self.asks.push(Asks {
                name: name.into(),
                party,
                until,
            });
        }
    }
    pub fn answered(&mut self, name: &str, party: bool) {
        self.asks.retain(|a| a.name != name || a.party != party);
    }

    /// One line that the server wrote. True if it was about people.
    pub fn hear(&mut self, line: &str, me: &str, now: f64) -> bool {
        let one = |form: &str| like(line, form).and_then(|l| who(l.first()?));
        let members = |list: &str| -> Vec<String> {
            let all = list.split(['●', ',']).filter_map(who);
            all.map(String::from).collect()
        };
        if let Some(name) = one("* has invited you to join their party!") {
            self.ask(name, true, now + 60.);
        } else if let Some(name) = one("You have joined *'s party!") {
            self.none();
            self.add(name, name);
            self.add(me, name);
            self.answered(name, true);
        } else if let Some(list) = line.strip_prefix("You'll be partying with: ") {
            for name in members(&list.replace(" and ", ", ")) {
                self.add(&name, me);
            }
        } else if let Some(name) = one("* joined the party.") {
            self.add(name, me);
        } else if let Some(name) =
            one("* has left the party.").or_else(|| one("* has been removed from the party."))
        {
            self.gone(name);
        } else if line == "You left the party."
            || line.starts_with("The party was disbanded")
            || line.ends_with(" has disbanded the party!")
            || line.starts_with("You have been kicked from the party")
            || line.starts_with("You are not currently in a party")
            || line.starts_with("You are not in a party")
        {
            self.none();
        } else if let Some(all) = like(line, "The party was transferred to * by *") {
            self.lead = who(all[0]).unwrap_or_default().into();
        } else if let Some(all) = like(line, "The party was transferred to * because * left") {
            self.lead = who(all[0]).unwrap_or_default().into();
            self.gone(who(all[1]).unwrap_or_default());
        } else if let Some(all) = like(line, "* has promoted * to Party Leader") {
            self.lead = who(all[1]).unwrap_or_default().into();
        } else if line.starts_with("Party Members (") {
            self.none();
        } else if let Some(list) = line.strip_prefix("Party Leader: ") {
            let name = members(list).pop().unwrap_or_default();
            self.party = vec![name.clone()];
            self.lead = name;
        } else if let Some((_, list)) = { line.split_once(": ") }
            .filter(|l| ["Party Members", "Party Moderators"].contains(&l.0))
        {
            for name in members(list) {
                self.add(&name, me);
            }
        } else if let Some(name) = one("Friend request from *") {
            self.ask(name, false, now + 300.);
        } else if let Some(name) = one("You are now friends with *") {
            self.answered(name, false);
        } else if line.contains("Friends (Page ") {
            if line.contains("Page 1 ") {
                self.friends.clear();
            }
            self.listed = true;
        } else if let Some(all) = like(line, "* is in *")
            && self.listed
            && let Some(name) = who(all[0])
        {
            self.friends.retain(|f| f.name != name);
            if self.friends.len() < MOST {
                self.friends.push(Friend {
                    name: name.into(),
                    place: all[1].trim_start_matches("a ").into(),
                });
            }
        } else {
            return false;
        }
        true
    }
}
