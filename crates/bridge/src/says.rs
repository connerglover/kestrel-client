//! What Kestrel writes in the chat for the player: words when a match begins or
//! ends, messages on a key, tips, and answers to invites. Each belongs to a
//! plugin that is off until the player wants it. The words are always the player's own.
use kestrel_plugins::{About, Choices};
use serde_json::Value as Json;
use std::collections::BTreeSet;

/// Servers say who won more than once. This much later it is another match.
const AGAIN: f64 = 30.;
/// Between two messages, so that no server takes them for spam.
const GAP: f64 = 1.5;
const TIPS: f64 = 15. * 60.;
/// How long an invite can be answered with the key.
pub const ANSWER: f64 = 15.;

/// A server's words around the results of a match. They stand at the start of a line.
const ENDED: &[&str] = &[
    "1st killer",
    "1st place",
    "winner:",
    "winners:",
    "winner -",
    "winners -",
    "winning team",
    "top survivors",
    "reward summary",
    "last team standing",
];
const BEGINS: &[&str] = &[
    "the game starts in 1 second",
    "game starts in 1 second",
    "the match starts in 1 second",
];

struct Invite {
    yes: String,
    no: Option<String>,
    until: f64,
}
#[derive(Default)]
struct Wants {
    end: Option<String>,
    begin: Option<String>,
    wait: f64,
    tips: bool,
    /// Keys with what each says.
    quick: Vec<(i32, String)>,
    /// The keys that accept and decline.
    invites: Option<(i32, i32)>,
    /// Plays the same game again.
    again: Option<i32>,
    /// Keeps the last moments of the replay.
    clip: Option<i32>,
}
#[derive(Default)]
pub struct Says {
    wants: Wants,
    due: Vec<(f64, String)>,
    last: f64,
    ended: Option<f64>,
    begun: Option<f64>,
    tipped: Option<f64>,
    invite: Option<Invite>,
    /// The command with which the server offered another match.
    again: Option<String>,
    /// A key was pressed that has nothing to do, and why.
    pub notice: Option<&'static str>,
    pub clip: bool,
    down: BTreeSet<i32>,
}

/// Nothing that a chat message can't have.
fn clean(text: &str) -> Option<String> {
    let text: String = text
        .chars()
        .filter(|c| !c.is_control() && *c != '§')
        .take(100)
        .collect();
    let text = text.trim().to_string();
    (!text.is_empty()).then_some(text)
}
/// Whether a match begins with this message.
pub fn starts(text: &str) -> bool {
    begins(text, BEGINS)
}
/// Whether a line of the message begins with one of these, whatever stands around it.
fn begins(text: &str, with: &[&str]) -> bool {
    text.lines().any(|line| {
        let line = line.trim_start_matches(|c: char| !c.is_alphanumeric());
        let line = line.to_lowercase();
        with.iter().any(|w| line.starts_with(w))
    })
}

impl Says {
    /// Take over what the player wants from the plugins that are on.
    pub fn settle<'a>(&mut self, all: impl Iterator<Item = &'a About>, choices: &Choices) {
        let mut wants = Wants::default();
        for about in all.filter(|a| choices.on(a)) {
            let value = |id: &str| choices.value(about, id);
            let on = |id: &str| value(id) == true;
            let words = |id: &str| value(id).as_str().and_then(clean);
            let key = |id: &str| value(id).as_i64().unwrap_or(0) as i32;
            match &*about.id {
                "good_game" => {
                    wants.end = words("end").filter(|_| on("ends"));
                    wants.begin = words("begin").filter(|_| on("begins"));
                    wants.wait = value("wait").as_f64().unwrap_or(1.);
                    wants.tips = on("tips");
                }
                "quick_messages" => {
                    let all = (1..=5).filter_map(|n| {
                        Some((key(&format!("key_{n}")), words(&format!("text_{n}"))?))
                    });
                    wants.quick = all.filter(|q| q.0 != 0).collect();
                }
                "invites" => wants.invites = Some((key("accept"), key("decline"))),
                "play_again" => wants.again = Some(key("again")).filter(|k| *k != 0),
                "replays" => wants.clip = Some(key("clip")).filter(|k| *k != 0),
                _ => {}
            }
        }
        self.wants = wants;
    }
    /// Another world or server, where nothing from the last one counts.
    pub fn moved(&mut self, now: f64) {
        self.due.clear();
        (self.ended, self.begun, self.invite) = (None, None, None);
        self.again = None;
        // Not with the first messages after joining.
        self.tipped = Some(now - TIPS + 60.);
    }
    fn say(&mut self, when: f64, what: Option<String>) {
        if let Some(what) = what
            && self.due.len() < 4
        {
            self.due.push((when, what));
        }
    }
    /// A match is over.
    pub fn ended(&mut self, now: f64) {
        if self.ended.is_none_or(|t| now - t > AGAIN) {
            self.say(now + self.wants.wait, self.wants.end.clone());
        }
        self.ended = Some(now);
    }
    /// A message came from a server. Answers with what to tell the player about an invite.
    pub fn hear(&mut self, message: &Json, now: f64) -> Option<String> {
        let text = message["text"].as_str().unwrap_or_default();
        // What players write doesn't count, so nobody can set these off.
        if message["by"].as_str().is_some_and(|by| by.is_empty()) {
            if begins(text, ENDED) {
                self.ended(now);
            } else if begins(text, BEGINS) && self.begun.is_none_or(|t| now - t > AGAIN) {
                self.begun = Some(now);
                self.say(now + self.wants.wait, self.wants.begin.clone());
            }
            let all = message["commands"].as_array().into_iter().flatten();
            let mut all = all.filter_map(Json::as_str).filter_map(clean);
            if let Some(play) = all.find(|c| c.starts_with("/play ")) {
                self.again = Some(play);
            }
        }
        let (yes_key, no_key) = self.wants.invites.filter(|k| k.0 != 0)?;
        let all = message["commands"].as_array()?;
        let all: Vec<_> = all.iter().filter_map(Json::as_str).collect();
        let with = |words: &[&str]| {
            let has = |c: &&&str| {
                let mut parts = c.split(' ');
                parts.any(|p| words.contains(&&*p.to_lowercase()))
            };
            all.iter().find(has).map(|c| c.to_string())
        };
        let yes = with(&["accept"]).filter(|c| c.starts_with('/') && c.len() <= 100)?;
        let no = with(&["deny", "decline"]).filter(|c| c.starts_with('/') && no_key != 0);
        let lines = text.lines().map(str::trim);
        let line = { lines }
            .find(|l| l.chars().any(char::is_alphabetic))
            .unwrap_or(&yes);
        let line: String = line.chars().take(90).collect();
        let name = kestrel_plugins::panel::key_name;
        let dot = if line.ends_with(|c: char| c.is_alphanumeric()) {
            "."
        } else {
            ""
        };
        let decline = no.as_ref().map(|_| format!(", {} declines", name(no_key)));
        self.invite = Some(Invite {
            yes,
            no,
            until: now + ANSWER,
        });
        Some(format!(
            "{line}{dot} {} accepts{}.",
            name(yes_key),
            decline.unwrap_or_default()
        ))
    }
    /// The plugins' keys that are down. Answers whether an invite was answered.
    pub fn keys(&mut self, held: &[i32], now: f64) -> bool {
        let held: BTreeSet<_> = held.iter().copied().collect();
        let new: Vec<_> = held.difference(&self.down).copied().collect();
        self.down = held;
        self.invite = self.invite.take().filter(|i| now < i.until);
        let mut answered = false;
        for key in new {
            if let Some((yes, no)) = self.wants.invites
                && (key == yes || key == no)
                && let Some(invite) = self.invite.take()
            {
                let answer = if key == yes {
                    Some(invite.yes)
                } else {
                    invite.no
                };
                self.say(now, answer);
                answered = true;
                continue;
            }
            if self.wants.again == Some(key) {
                match self.again.clone() {
                    Some(play) => self.say(now, Some(play)),
                    None => {
                        self.notice = Some("No game to play again yet. Finish one here first.");
                    }
                }
            }
            self.clip |= self.wants.clip == Some(key);
            let quick = self.wants.quick.iter().find(|q| q.0 == key);
            let quick = quick.map(|q| q.1.clone());
            self.say(now, quick);
        }
        answered
    }
    /// What to write now, one at a time. `server` is where the player is.
    pub fn next(&mut self, now: f64, server: Option<&str>) -> Option<String> {
        if self.wants.tips
            && server.is_some_and(crate::book::hypixel)
            && self.tipped.is_none_or(|t| now - t > TIPS)
        {
            self.tipped = Some(now);
            self.say(now, Some("/tip all".into()));
        }
        if now - self.last < GAP {
            return None;
        }
        let at = self.due.iter().position(|d| d.0 <= now)?;
        self.last = now;
        Some(self.due.remove(at).1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn says() -> Says {
        Says {
            wants: Wants {
                end: Some("gg".into()),
                begin: Some("Good luck".into()),
                wait: 1.,
                tips: true,
                quick: vec![(34, "On my way".into())],
                invites: Some((21, 49)),
                again: Some(36),
                clip: Some(66),
            },
            ..Default::default()
        }
    }

    #[test]
    fn it_says_good_game_once_and_only_when_the_server_says_so() {
        let mut s = says();
        s.moved(0.);
        s.hear(&json!({"by": "Alex", "text": "Winner: me"}), 10.);
        assert_eq!(s.next(20., None), None);
        let over = json!({"by": "", "text": "-----\n   Winner: Alex\n-----"});
        s.hear(&over, 20.);
        s.ended(21.);
        assert_eq!(s.next(20.5, None), None);
        assert_eq!(s.next(21., None).as_deref(), Some("gg"));
        assert_eq!(s.next(40., None), None);
        s.hear(
            &json!({"by": "", "text": "The game starts in 1 second!"}),
            90.,
        );
        s.ended(91.);
        assert_eq!(s.next(92., None).as_deref(), Some("Good luck"));
        assert_eq!(s.next(92.5, None), None);
        assert_eq!(s.next(94., None).as_deref(), Some("gg"));
    }

    #[test]
    fn keys_say_things_and_answer_invites() {
        let mut s = says();
        s.keys(&[34], 5.);
        s.keys(&[34], 5.1);
        assert_eq!(s.next(5.1, None).as_deref(), Some("On my way"));
        assert_eq!(s.next(9., None), None);
        let invite = json!({"by": "", "text": "-----\nAlex invited you to a party!",
            "commands": ["/party accept Alex", "/party deny Alex"]});
        let said = s.hear(&invite, 10.).unwrap();
        assert_eq!(said, "Alex invited you to a party! Y accepts, N declines.");
        assert!(s.keys(&[21], 11.));
        assert_eq!(s.next(11., None).as_deref(), Some("/party accept Alex"));
        assert!(!s.keys(&[], 12.) && !s.keys(&[21], 12.1));
        s.hear(&invite, 20.);
        s.keys(&[], 21.);
        // Too late.
        assert!(!s.keys(&[21], 20. + ANSWER));
        assert_eq!(s.next(50., None), None);
        let shop = json!({"by": "", "text": "Click here", "commands": ["/shop"]});
        assert!(s.hear(&shop, 60.).is_none());
    }

    #[test]
    fn a_key_plays_the_game_again_that_the_server_offered() {
        let mut s = says();
        s.keys(&[36, 66], 1.);
        assert!(s.clip && s.notice.take().is_some());
        assert_eq!(s.next(1., None), None);
        // Players can't choose the game.
        let offer = |by: &str, play: &str| json!({"by": by, "text": "You died! Want to play again? Click here!", "commands": [play]});
        s.hear(&offer("", "/play solo_insane"), 2.);
        s.hear(&offer("Alex", "/play murder_classic"), 2.);
        s.hear(&offer("", "/pay Alex 100"), 2.);
        assert_eq!(s.next(3., None), None);
        s.keys(&[], 3.);
        s.keys(&[36], 4.);
        assert_eq!(s.next(4., None).as_deref(), Some("/play solo_insane"));
        assert_eq!((s.next(9., None), s.notice), (None, None));
    }

    #[test]
    fn tips_go_only_to_hypixel() {
        let mut s = says();
        s.moved(0.);
        assert_eq!(s.next(100., Some("example.invalid")), None);
        assert_eq!(s.next(30., Some("mc.hypixel.net")), None);
        assert_eq!(
            s.next(100., Some("mc.hypixel.net")).as_deref(),
            Some("/tip all")
        );
        assert_eq!(s.next(900., Some("mc.hypixel.net")), None);
        assert!(s.next(1001., Some("mc.hypixel.net")).is_some());
    }
}
