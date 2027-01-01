//! What happens in the game for the player's journal and for plugins: messages, places and who
//! is there, as `mod/src/kestrel/{Book,Players,Talk}.java` tell it for 1.8.9.
use crate::hud::spans;
use chrono::Local;
use kestrel_seam::{Hud, Listed, Place, Players, Said, Sky, Words};
use serde_json::{Value, json};

/// The library's answers: leave a message out, and change to a profile.
pub const HIDE: i32 = 1;
pub const USE: i32 = 2;
/// Heads of those who wrote in the chat count from here, and the list's from 0.
const FACE: usize = 1000;
/// Sparrow's icon before a name, and a pixel after it.
const ICON: f32 = 12.;
const FACES: usize = 500;

pub fn about(what: &str) -> Value {
    json!({"book": what, "today": Local::now().format("%Y-%m-%d").to_string()})
}
/// What SkyBlock writes: over and beside the picture, in the list of players and below it, and
/// above the hotbar.
pub fn sky(s: &Sky) -> Value {
    let mut news = about("skyblock");
    news["title"] = json!(s.title);
    news["side"] = json!(s.board);
    news["tab"] = json!(s.tab);
    news["under"] = json!(s.below);
    news["over"] = json!(s.action);
    // The library knows news by its first word, and the words are sorted.
    news["carries"] = json!(s.bag);
    news
}
fn plain(words: &Words) -> String {
    words.runs.iter().map(|r| &*r.text).collect()
}

#[derive(Default)]
pub struct Book {
    list: Vec<u128>,
    faces: Vec<u128>,
    /// How many messages there were.
    last: u32,
    place: Option<Place>,
    board: String,
    title: String,
}
impl Book {
    /// Whose head this number stands for.
    pub fn head(&self, id: i32) -> Option<u128> {
        let id = usize::try_from(id).ok()?;
        let all = if id >= FACE { &self.faces } else { &self.list };
        all.get(id % FACE).copied()
    }
    fn face(&mut self, who: u128) -> i32 {
        let at = self.faces.iter().position(|f| *f == who).or_else(|| {
            // shortcut: after this many, new ones have no face until the player joins again.
            (self.faces.len() < FACES).then(|| {
                self.faces.push(who);
                self.faces.len() - 1
            })
        });
        at.map_or(-1, |at| (FACE + at) as i32)
    }

    pub fn place(&mut self, place: Option<&Place>) -> Value {
        self.place = place.cloned();
        self.board.clear();
        self.title.clear();
        self.faces.clear();
        self.joined().unwrap_or_else(|| about("left"))
    }
    fn joined(&self) -> Option<Value> {
        let place = self.place.as_ref()?;
        let mut news = about("joined");
        if place.address.is_empty() {
            news["world"] = json!(place.world);
        } else {
            news["server"] = json!(place.address);
        }
        news["name"] = json!(place.name);
        Some(news)
    }
    /// What the library missed because it began late.
    pub fn again(&self) -> Option<Value> {
        self.joined()
    }

    /// The titles of the scoreboard and over the picture, when they are new.
    pub fn hud(&mut self, hud: &Hud) -> Vec<Value> {
        let board = hud.board.as_ref().map(|b| plain(&b.0)).unwrap_or_default();
        let title = hud.title.as_ref().map(|t| plain(&t.0)).unwrap_or_default();
        let mut news = Vec::new();
        if board != self.board {
            news.push(("plays", board.clone()));
            self.board = board;
        }
        if title != self.title {
            if !title.is_empty() {
                news.push(("title", title.clone()));
            }
            self.title = title;
        }
        let one = |(what, text): (&str, String)| {
            let mut one = about(what);
            one["text"] = text.into();
            one
        };
        news.into_iter().map(one).collect()
    }

    pub fn said(&mut self, said: &Said, me: &str, classic: bool) -> Option<Value> {
        let text: String = said.runs.iter().map(|r| &*r.text).collect();
        if text.trim().is_empty() {
            return None;
        }
        self.last += 1;
        let mut news = about("chat");
        let more = json!({
            "time": Local::now().format("%-H:%M").to_string(), "text": text, "by": said.by,
            "own": false, "me": me, "id": self.last, "runs": spans(&said.runs, 0xffffff, classic),
        });
        if let (Some(news), Value::Object(more)) = (news.as_object_mut(), more) {
            news.extend(more);
        }
        if let Some(face) = said.face {
            news["face"] = self.face(face).into();
        }
        if !said.commands.is_empty() {
            news["commands"] = json!(said.commands);
        }
        Some(news)
    }

    pub fn list(&mut self, players: Option<&Players>, classic: bool) -> Value {
        let Some(p) = players else {
            self.list.clear();
            return json!({ "players": null });
        };
        // As many as the game shows.
        let all = &p.all[..p.all.len().min(80)];
        self.list = all.iter().map(|o| o.id).collect();
        let usual = if classic { 0xffffff } else { 0xf5f6f9 };
        let lines =
            |all: &[Vec<_>]| -> Value { all.iter().map(|l| spans(l, usual, classic)).collect() };
        let one = |o: &Listed| {
            json!({
                "name": spans(&o.name.runs, usual, classic), "ping": o.ping, "away": o.away,
                "own": o.own, "icon": o.icon, "score": plain(&o.score),
            })
        };
        let most = |wide: fn(&Listed) -> f32| all.iter().map(wide).fold(0., f32::max);
        let points = match p.hearts {
            None => 0.,
            Some(true) => 90.,
            // With a space before them.
            Some(false) => most(|o| o.score.wide) + 4.,
        };
        json!({"players": {
            "count": p.all.len(), "all": all.iter().map(one).collect::<Value>(),
            "wide": most(|o| o.name.wide + if o.icon { ICON } else { 0. }), "points": points, "hearts": p.hearts == Some(true),
            "heads": p.heads, "above": lines(&p.above), "below": lines(&p.below),
        }})
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kestrel_seam::Run;

    #[test]
    fn messages_and_players_are_as_the_library_reads_them() {
        let mut book = Book::default();
        let run = |text: &str| Run {
            text: text.into(),
            ..Run::default()
        };
        let said = Said {
            runs: vec![run("<Wren> "), run("hi")],
            by: "Wren".into(),
            face: Some(7),
            commands: vec!["/play".into()],
        };
        let news = book.said(&said, "Robin", false).unwrap();
        // The library looks for this first word.
        assert!(news.to_string().starts_with("{\"book\""));
        assert_eq!(news["text"], "<Wren> hi");
        assert!(sky(&Sky::default()).to_string().starts_with("{\"book\""));
        assert_eq!(news["face"], 1000);
        assert_eq!(book.head(1000), Some(7));
        assert!(book.said(&Said::default(), "", false).is_none());

        let one = Listed {
            id: 9,
            name: Words {
                runs: vec![run("Wren")],
                wide: 24.,
            },
            icon: true,
            ..Listed::default()
        };
        let players = Players {
            all: vec![one],
            ..Players::default()
        };
        let news = book.list(Some(&players), true);
        assert_eq!(news["players"]["wide"], 36.);
        assert_eq!(book.head(0), Some(9));
        assert_eq!(book.list(None, true)["players"], Value::Null);
        assert_eq!(book.head(0), None);

        let place = Place {
            address: "example.org".into(),
            ..Place::default()
        };
        assert_eq!(book.place(Some(&place))["server"], "example.org");
        assert_eq!(book.place(None)["book"], "left");
    }
}
