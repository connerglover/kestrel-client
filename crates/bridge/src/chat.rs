//! The messages of this session, for searching and copying, and the words and
//! players whose messages the player doesn't want to see.
use kestrel_interface::Value;
use kestrel_store::Kept;
use serde::{Deserialize, Serialize};
use serde_json::Value as Json;
use std::{collections::VecDeque, path::Path};

const FILE: &str = "chat.json";
const MOST: usize = 1000;
const SHOWN: usize = 80;
const FILTERS: usize = 200;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Hide {
    words: Vec<String>,
    players: Vec<String>,
    /// How many messages were hidden, and on which day.
    count: u32,
    day: String,
}
struct Line {
    time: String,
    text: String,
    by: String,
    mention: bool,
}
pub struct Chat {
    kept: Kept<Hide>,
    lines: VecDeque<Line>,
    /// What the player looks for, and in which messages.
    find: String,
    kind: String,
    /// Whether the list for the theme is out of date.
    pub stale: bool,
}

/// Whether a name stands on its own in a text.
fn names(text: &str, name: &str) -> bool {
    let part = |c: char| c.is_alphanumeric() || c == '_';
    let (text, name) = (text.to_lowercase(), name.to_lowercase());
    !name.is_empty()
        && text.match_indices(&name).any(|(at, _)| {
            let before = text[..at].chars().next_back();
            let after = text[at + name.len()..].chars().next();
            !before.is_some_and(part) && !after.is_some_and(part)
        })
}

impl Chat {
    pub fn open(home: &Path) -> (Self, Option<String>) {
        let (kept, problem) = Kept::open(&home.join(FILE), "Your chat filters");
        let chat = Self {
            kept,
            lines: VecDeque::new(),
            find: String::new(),
            kind: "All".into(),
            stale: true,
        };
        (chat, problem)
    }
    pub fn save(&mut self) -> Result<(), String> {
        self.kept.save()
    }
    /// Another server. Its messages have nothing to do with the last one's.
    pub fn moved(&mut self) {
        self.lines.clear();
        self.stale = true;
    }
    fn hides(&self, text: &str, by: &str) -> bool {
        let hide = &self.kept.value;
        let text = text.to_lowercase();
        hide.words.iter().any(|w| text.contains(&w.to_lowercase()))
            || hide.players.iter().any(|p| p.eq_ignore_ascii_case(by))
    }
    /// A message arrived. Answers whether to leave it out of the game's chat.
    pub fn take(&mut self, message: &Json, me: &str, today: &str) -> bool {
        let word = |name: &str| message[name].as_str().unwrap_or_default().to_string();
        let (text, by) = (word("text"), word("by"));
        // What the player wrote and what the game itself says always shows.
        let own = message["own"] == true || by.eq_ignore_ascii_case(me);
        if !own && self.hides(&text, &by) {
            let hide = &mut self.kept.value;
            if hide.day != today {
                (hide.day, hide.count) = (today.into(), 0);
            }
            hide.count += 1;
            self.kept.changed = true;
            self.stale = true;
            return true;
        }
        let mention = !own && !by.is_empty() && names(&text, me);
        self.lines.push_back(Line {
            time: word("time"),
            mention,
            text,
            by,
        });
        while self.lines.len() > MOST {
            self.lines.pop_front();
        }
        self.stale = true;
        false
    }
    pub fn look_for(&mut self, find: &str, kind: &str) {
        (self.find, self.kind) = (find.into(), kind.into());
        self.stale = true;
    }
    pub fn hide(&mut self, kind: &str, what: &str) -> Result<String, String> {
        let what = what.trim();
        let short = if kind == "player" { 1 } else { 2 };
        if what.chars().count() < short || what.len() > 60 {
            return Err("Enter a word with at least two letters.".into());
        }
        let hide = &mut self.kept.value;
        let (list, said) = if kind == "player" {
            (
                &mut hide.players,
                format!("Messages from {what} are hidden."),
            )
        } else {
            (
                &mut hide.words,
                format!("Messages with “{what}” are hidden."),
            )
        };
        if list.len() >= FILTERS {
            return Err("There is no room for more. Remove one first.".into());
        }
        if !list.iter().any(|w| w.eq_ignore_ascii_case(what)) {
            list.push(what.into());
        }
        (self.kept.changed, self.stale) = (true, true);
        Ok(said)
    }
    pub fn show(&mut self, kind: &str, what: &str) {
        let hide = &mut self.kept.value;
        let list = if kind == "player" {
            &mut hide.players
        } else {
            &mut hide.words
        };
        list.retain(|w| w != what);
        (self.kept.changed, self.stale) = (true, true);
    }
    pub fn data(&mut self, today: &str) -> Value {
        self.stale = false;
        let find = self.find.trim().to_lowercase();
        let fits = |l: &&Line| {
            let kind = match &*self.kind {
                "Players" => !l.by.is_empty(),
                "Server" => l.by.is_empty(),
                "Mentions" => l.mention,
                _ => true,
            };
            kind && l.text.to_lowercase().contains(&find)
        };
        let all: Vec<_> = self.lines.iter().rev().filter(fits).take(SHOWN).collect();
        let lines = all.into_iter().rev().map(|l| {
            Value::map([
                ("time", l.time.as_str().into()),
                ("text", l.text.as_str().into()),
                ("by", l.by.as_str().into()),
                ("mention", l.mention.into()),
            ])
        });
        let lines: Value = lines.collect();
        let hide = &self.kept.value;
        let list = |all: &[String]| all.iter().map(|w| Value::from(w.as_str())).collect();
        let hidden = if hide.day == today { hide.count } else { 0 };
        Value::map([
            ("lines", lines),
            ("words", list(&hide.words)),
            ("players", list(&hide.players)),
            ("hidden", f64::from(hidden).into()),
        ])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn messages_are_found_and_hidden() {
        let dir = tempfile::tempdir().unwrap();
        let (mut c, _) = Chat::open(dir.path());
        let day = "2026-12-23";
        let say = |c: &mut Chat, by: &str, text: &str| {
            let m = json!({"time": "14:01", "by": by, "text": text});
            c.take(&m, "Robin", day)
        };
        say(&mut c, "", "The game starts in 10 seconds");
        say(&mut c, "Alex", "Alex: Robin, bed is open");
        say(&mut c, "Alex", "Alex: Robinson left");
        say(&mut c, "Robin", "Robin: on my way");
        let count = |c: &mut Chat, find: &str, kind: &str| {
            c.look_for(find, kind);
            c.data(day).field("lines").list().len()
        };
        assert_eq!(count(&mut c, "", "All"), 4);
        assert_eq!(count(&mut c, "", "Players"), 3);
        assert_eq!(count(&mut c, "", "Server"), 1);
        assert_eq!(count(&mut c, "", "Mentions"), 1);
        assert_eq!(count(&mut c, "BED", "All"), 1);

        assert!(c.hide("word", "x").is_err());
        c.hide("word", "Free Gems").unwrap();
        c.hide("player", "Spammer").unwrap();
        assert!(say(&mut c, "Alex", "Alex: free gems at..."));
        assert!(say(&mut c, "spammer", "spammer: hi"));
        assert!(!say(&mut c, "Robin", "Robin: no free gems please"));
        c.save().unwrap();
        let (mut c, _) = Chat::open(dir.path());
        assert_eq!(c.data(day).field("hidden").num(), Some(2.));
        assert_eq!(c.data("2026-12-24").field("hidden").num(), Some(0.));
        c.show("player", "Spammer");
        assert!(!say(&mut c, "Spammer", "Spammer: hi"));
    }
}
