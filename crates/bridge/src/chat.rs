//! The messages of this session, as Sparrow shows them, and the words and
//! players whose messages the player doesn't want to see.
use kestrel_interface::Value;
use kestrel_overlay::menu::value;
use kestrel_store::Kept;
use serde::{Deserialize, Serialize};
use serde_json::Value as Json;
use std::{collections::VecDeque, path::Path};

const FILE: &str = "chat.json";
const MOST: usize = 1000;
/// With the setting that keeps far more.
const LONG: usize = 5000;
const SHOWN: usize = 100;
/// How many show while playing, and for how many seconds.
const NEW: usize = 24;
/// How many while the player holds the key for more.
const PEEK: usize = 60;
const FILTERS: usize = 200;
/// The same message this much later is a new one.
const SAME: f64 = 60.;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Hide {
    words: Vec<String>,
    players: Vec<String>,
    /// How many messages were hidden, and on which day.
    count: u32,
    day: String,
}
/// The runs of a message for a theme: the brackets around the name left out, and
/// without the plain white, so that the theme can choose. Every run keeps its
/// place, because the game finds links by it.
fn dressed(l: &Line) -> Value {
    let head = format!("<{}> ", l.by);
    // Only where the name stands apart from the message.
    let mut ends = 0;
    let mut end = |r: &Value| {
        ends += r.field("text").text().len();
        ends
    };
    let split = !l.by.is_empty()
        && l.text.starts_with(&head)
        && l.runs.list().iter().any(|r| end(r) == head.len());
    let mut at = 0;
    let run = |r: &Value| {
        let words = r.field("text").text();
        let name = split && at < head.len();
        at += words.len();
        let words = if name {
            words.replace('<', "").replace("> ", "  ")
        } else {
            words.to_string()
        };
        let color = r.field("color");
        let plain = color.color() == Some([1.; 4]);
        Value::map([
            ("text", words.as_str().into()),
            ("name", name.into()),
            ("color", if plain { Value::Null } else { color }),
            ("bold", r.field("bold")),
            ("struck", r.field("struck")),
            ("under", r.field("under")),
            ("slanted", r.field("slanted")),
        ])
    };
    l.runs.list().iter().map(run).collect()
}
struct Line {
    id: f64,
    time: String,
    text: String,
    by: String,
    mention: bool,
    /// The number of the writer's head, or -1.
    face: f64,
    /// The player wrote it.
    own: bool,
    /// Its parts with their colors, ready for the theme.
    runs: Value,
    came: f64,
    /// How often it came.
    times: u32,
    /// Another part of the screen says it, so only the open chat shows it.
    quiet: bool,
}
/// How many messages a picture of the chat has.
const PICTURED: usize = 20;
/// How the player wants to see messages. The sizes are the game's own.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Look {
    pub width: f32,
    pub closed: f32,
    pub open: f32,
    pub scale: f32,
    pub opacity: f32,
    pub hidden: bool,
    pub times: bool,
    pub clear: bool,
    pub long: bool,
    /// The kinds of messages stay above the open chat.
    pub tabs: bool,
    pub faces: bool,
    /// Leave out who joins and leaves, and achievements.
    pub joins: bool,
    pub awards: bool,
    /// The player holds the key to see more.
    pub peek: bool,
    /// The same message again joins the last one.
    pub compact: bool,
    /// How many seconds a new message stays on the HUD. 0 never hides the newest.
    pub stay: f64,
}
pub struct Chat {
    /// When a player last wrote the player's name.
    pub called: f64,
    kept: Kept<Hide>,
    lines: VecDeque<Line>,
    /// What the player looks for, and in which messages.
    find: String,
    kind: String,
    /// How many the player went back to.
    shown: usize,
    pub look: Look,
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

/// Someone joined or left, in the game's words and those of the largest servers.
fn moves(text: &str) -> bool {
    let known = [
        " joined the game",
        " left the game",
        " joined the lobby",
        " has joined",
        " has left",
        " has quit",
    ];
    known.iter().any(|w| text.contains(w)) && text.split_whitespace().count() <= 8
}
/// Only for the player: whispers, and what servers write as "From" and "To".
fn private(text: &str) -> bool {
    let start = text.split(':').next().unwrap_or_default();
    text.contains(':')
        && (start.starts_with("From ")
            || start.starts_with("To ")
            || start.ends_with(" whispers to you")
            || start.starts_with("You whisper to "))
}

impl Chat {
    pub fn open(home: &Path) -> (Self, Option<String>) {
        let (kept, problem) = Kept::open(&home.join(FILE), "Your chat filters");
        let chat = Self {
            called: f64::NEG_INFINITY,
            kept,
            lines: VecDeque::new(),
            find: String::new(),
            kind: "All".into(),
            shown: SHOWN,
            look: Look::default(),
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
    pub fn take(&mut self, message: &Json, me: &str, today: &str, now: f64) -> bool {
        let word = |name: &str| message[name].as_str().unwrap_or_default().to_string();
        let (text, by) = (word("text"), word("by"));
        // What the player wrote and what the game itself says always shows.
        let own = message["own"] == true || by.eq_ignore_ascii_case(me);
        let plain = by.is_empty()
            && (self.look.joins && moves(&text)
                || self.look.awards && text.contains(" has just earned the achievement "));
        if !own && plain {
            return true;
        }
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
        let mut runs = value(&message["runs"]);
        let mut times = 1;
        let same = |l: &&mut Line| l.text == text && l.by == by && now - l.came < SAME;
        if self.look.compact
            && let Some(old) = self.lines.back_mut().filter(same)
        {
            times += old.times;
            self.lines.pop_back();
            let count = Value::map([
                ("text", format!(" ({times})").as_str().into()),
                ("color", Value::Color([0.67, 0.67, 0.67, 1.])),
            ]);
            // At the end, because the game finds links by the place of a run.
            runs = runs.list().iter().cloned().chain([count]).collect();
        }
        if mention && times == 1 {
            self.called = now;
        }
        self.lines.push_back(Line {
            id: message["id"].as_f64().unwrap_or(0.),
            time: word("time"),
            mention,
            face: message["face"].as_f64().unwrap_or(-1.),
            own: by.eq_ignore_ascii_case(me),
            text,
            by,
            runs,
            came: now,
            times,
            quiet: false,
        });
        while self.lines.len() > if self.look.long { LONG } else { MOST } {
            self.lines.pop_front();
        }
        self.stale = true;
        false
    }
    /// Keep the message that just came out of the short list on the screen.
    pub fn quiet(&mut self) {
        if let Some(last) = self.lines.back_mut() {
            last.quiet = true;
        }
    }
    pub fn look_for(&mut self, find: &str, kind: &str) {
        (self.find, self.kind) = (find.into(), kind.into());
        (self.shown, self.stale) = (SHOWN, true);
    }
    pub fn older(&mut self) {
        self.shown += SHOWN;
        self.stale = true;
    }
    /// What a theme needs to show messages the way the player chose. The
    /// theme's letters are smaller than the game's, so more of them fit.
    pub fn look(&self) -> [(&'static str, Value); 14] {
        let l = &self.look;
        let n = |n: f32| Value::from(f64::from(n));
        [
            ("size", n((14. * l.scale).max(6.))),
            ("width", n(l.width * l.scale * 1.5)),
            ("closed", n(l.closed * 2.)),
            ("open", n(l.open * 2.)),
            ("opacity", n(l.opacity)),
            // The same in the game's own pixels, for a chat that looks like its.
            ("scale", n(l.scale)),
            ("wide", n(l.width.floor())),
            ("rows", n((l.closed / 9.).floor())),
            ("tall", n((l.open / 9.).floor())),
            ("times", l.times.into()),
            ("clear", l.clear.into()),
            ("tabs", l.tabs.into()),
            ("faces", l.faces.into()),
            ("peek", l.peek.into()),
        ]
    }
    /// The newest messages, which fade before they go.
    pub fn new_lines(&self, now: f64) -> Value {
        if self.look.hidden {
            return Value::Null;
        }
        let stays = match self.look.stay {
            _ if self.look.peek => f64::INFINITY,
            0. => f64::INFINITY,
            some => some,
        };
        let most = if self.look.peek { PEEK } else { NEW };
        let new = { self.lines.iter().rev() }.filter(|l| !l.quiet).take(most);
        let new: Vec<_> = new.take_while(|l| now - l.came < stays).collect();
        let line = |l: &Line| {
            // Steps, so that the HUD rests in between.
            let left = ((stays - now + l.came).clamp(0., 1.) * 20.).ceil() / 20.;
            Value::map([
                ("id", l.id.into()),
                ("time", l.time.as_str().into()),
                ("runs", l.runs.clone()),
                ("mention", l.mention.into()),
                ("left", (left * left).into()),
                (
                    "fresh",
                    (((now - l.came) / 0.15).clamp(0., 1.) * 8.).ceil().into(),
                ),
                ("face", l.face.into()),
            ])
        };
        new.into_iter().rev().map(line).collect()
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
    /// The messages that fit the search, the newest first.
    fn found(&self) -> impl Iterator<Item = &Line> {
        let find = self.find.trim().to_lowercase();
        self.lines.iter().rev().filter(move |l| {
            let kind = match &*self.kind {
                "Players" => !l.by.is_empty(),
                "Server" => l.by.is_empty(),
                "Mentions" => l.mention,
                "Private" => private(&l.text),
                _ => true,
            };
            kind && l.text.to_lowercase().contains(&find)
        })
    }
    /// The newest of what shows, for a picture: a line each, with its colors and
    /// words in turn.
    pub fn picture(&self) -> Vec<String> {
        let part = |r: &Value| {
            let [r8, g, b, _] = r.field("color").color().unwrap_or([1.; 4]);
            let color = [r8, g, b].map(|n| format!("{:02x}", (n * 255.).round() as u8));
            [color.concat(), r.field("text").text().to_string()]
        };
        let line = |l: &Line| {
            let parts: Vec<_> = l.runs.list().iter().flat_map(part).collect();
            parts.join("\u{1f}")
        };
        let mut all: Vec<_> = self.found().take(PICTURED).map(line).collect();
        all.reverse();
        all
    }
    pub fn data(&mut self, today: &str) -> Value {
        self.stale = false;
        let mut all = self.found();
        let shown: Vec<_> = all.by_ref().take(self.shown).collect();
        let older = all.next().is_some();
        let lines = shown.into_iter().rev().map(|l| {
            Value::map([
                ("id", l.id.into()),
                ("runs", dressed(l)),
                ("time", l.time.as_str().into()),
                ("text", l.text.as_str().into()),
                ("by", l.by.as_str().into()),
                ("own", l.own.into()),
                ("mention", l.mention.into()),
                ("face", l.face.into()),
            ])
        });
        let lines: Value = lines.collect();
        let hide = &self.kept.value;
        let list = |all: &[String]| all.iter().map(|w| Value::from(w.as_str())).collect();
        let hidden = if hide.day == today { hide.count } else { 0 };
        Value::map([
            ("lines", lines),
            ("older", older.into()),
            ("words", list(&hide.words)),
            ("players", list(&hide.players)),
            ("hidden", f64::from(hidden).into()),
            ("kind", self.kind.as_str().into()),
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
            let runs = json!([{"text": text, "color": "#ff0000"}]);
            let m = json!({"time": "14:01", "by": by, "text": text, "runs": runs});
            c.take(&m, "Robin", day, 100.)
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
        c.look.stay = 0.;
        assert_eq!(c.new_lines(9999.).list().len(), 4);
        assert_eq!(c.called, 100.);
        c.look.stay = 10.;
        let left = |now: f64| {
            let new = c.new_lines(now);
            let left = new.list().iter().map(|l| l.field("left").num().unwrap());
            left.collect::<Vec<_>>()
        };
        assert_eq!(left(101.), [1.; 4]);
        assert!(left(109.5).iter().all(|l| *l > 0. && *l < 0.5));
        assert!(left(110.).is_empty());

        // The last one again joins it, and one from long ago doesn't.
        c.look.compact = true;
        say(&mut c, "Robin", "Robin: on my way");
        say(&mut c, "Robin", "Robin: on my way");
        assert_eq!(count(&mut c, "", "All"), 4);
        assert!(c.picture().iter().all(|l| l.starts_with("ff0000\u{1f}")));
        let runs = c.data(day).field("lines").list()[3].field("runs");
        assert_eq!(&*runs.list()[1].field("text").text(), " (3)");
        c.look.compact = false;

        assert!(c.hide("word", "x").is_err());
        c.hide("word", "Free Gems").unwrap();
        c.hide("player", "Spammer").unwrap();
        assert!(say(&mut c, "Alex", "Alex: free gems at..."));
        assert!(say(&mut c, "spammer", "spammer: hi"));
        assert!(!say(&mut c, "Robin", "Robin: no free gems please"));
        let runs = json!([
            {"text": "<", "color": "#ffffff"}, {"text": "Alex", "color": "#ffffff"},
            {"text": "> ", "color": "#ffffff"}, {"text": "<3", "color": "#ff0000"},
        ]);
        let m = json!({"time": "14:01", "by": "Alex", "text": "<Alex> <3", "runs": runs});
        c.take(&m, "Robin", day, 100.);
        c.look_for("", "All");
        let lines = c.data(day);
        let last = lines.field("lines").list().last().unwrap().field("runs");
        let words: Vec<_> = last.list().iter().map(|r| r.field("text").text()).collect();
        let words: Vec<&str> = words.iter().map(|w| &**w).collect();
        assert_eq!(words, ["", "Alex", "  ", "<3"]);

        // Said elsewhere on the screen: gone there, but still in the open chat.
        let shown = |c: &Chat| c.new_lines(100.).list().len();
        let before = (shown(&c), count(&mut c, "", "All"));
        say(&mut c, "", "Alex was slain by Robin.");
        c.quiet();
        assert_eq!((shown(&c), count(&mut c, "", "All") - 1), before);

        c.save().unwrap();
        let (mut c, _) = Chat::open(dir.path());
        assert_eq!(c.data(day).field("hidden").num(), Some(2.));
        assert_eq!(c.data("2026-12-24").field("hidden").num(), Some(0.));
        say(&mut c, "", "From [VIP] Alex: hello");
        say(&mut c, "", "To Alex: hi");
        say(&mut c, "Alex", "Alex: From: here");
        assert_eq!(count(&mut c, "", "Private"), 2);
        (c.look.joins, c.look.awards) = (true, true);
        assert!(say(&mut c, "", "Alex joined the game"));
        assert!(say(&mut c, "", "Alex left the game"));
        assert!(!say(&mut c, "Alex", "Alex: who left"));
        assert!(!say(
            &mut c,
            "",
            "There are ten beds in this game and only one of them is left"
        ));
        assert!(say(
            &mut c,
            "",
            "Alex has just earned the achievement [Taking Inventory]"
        ));
        c.show("player", "Spammer");
        assert!(!say(&mut c, "Spammer", "Spammer: hi"));
    }
}
