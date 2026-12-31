//! What Kestrel keeps for the player while they play: notes, stats, chat
//! filters, screenshots and the rules that pick a profile.
use crate::{
    chat::{Chat, Look},
    notes::{Here, Notes},
    replays::Replays,
    says::{self, Says},
    shots::Shots,
    sky,
    stats::{Seen, Stats},
};
use kestrel_interface::Value;
use kestrel_plugins::{
    About,
    live::{Aim, Around, Game, News, Text},
    panel::Stop,
};
use kestrel_store::{
    Kept, rules,
    rules::{At, Rules},
};
use serde_json::Value as Json;
use std::{collections::VecDeque, path::Path};

/// Servers whose rules leave no room for a crosshair that reacts to players.
/// Hypixel says that what doesn't clearly fit its allowed kinds is not allowed:
/// https://support.hypixel.net/hc/en-us/articles/6472550754962
const NO_AIM: &[&str] = &["hypixel.net"];
/// Seconds between two saves, and between two messages for the plugins.
const SAVE: f64 = 2.;
const NEXT: f64 = 0.3;
/// How long a message of Kestrel's own stays over the game.
const STAY: f64 = 6.;
pub const MATCH: i32 = 1;
pub const PLUGIN: i32 = 2;

pub struct Book {
    /// Whether to leave out what a server's rules forbid.
    pub obey: bool,
    notes: Notes,
    stats: Stats,
    pub chat: Chat,
    pub says: Says,
    pub shots: Shots,
    pub sky: sky::Reader,
    replays: Replays,
    rules: Kept<Rules>,
    pub here: Option<Here>,
    /// Year, month and day where the player is.
    today: [i32; 3],
    at: [i32; 3],
    dimension: i32,
    alive: bool,
    waiting: VecDeque<(i32, String)>,
    news: News,
    told: f64,
    saved: f64,
    /// What the last save couldn't do.
    problems: Vec<String>,
    /// Over the game, and until when.
    message: (String, f64),
}

/// Something the theme asked for that `Host` has to carry out.
pub enum Then {
    Say(String),
    /// Pass it on to the game.
    Ask(&'static str, Vec<Json>),
    /// Load a large picture of a screenshot.
    Large(String),
    Nothing,
}
/// Where a deleted screenshot or replay is.
const GONE: &str = if cfg!(windows) {
    "It is in the Recycle Bin."
} else {
    "It is in the folder called deleted files, where Kestrel keeps its data."
};
/// Every action that `act` knows.
const ACTIONS: &[&str] = &[
    "note_write",
    "note_mark",
    "note_unmark",
    "stats_clear",
    "chat_find",
    "chat_older",
    "chat_picture",
    "chat_hide",
    "chat_unhide",
    "shots_more",
    "shot_show",
    "shot_folder",
    "shot_copy",
    "shot_delete",
    "replay_watch",
    "replay_moment",
    "replay_delete",
    "rules_use",
    "rule_here",
    "rule_remove",
];
pub fn knows(action: &str) -> bool {
    ACTIONS.contains(&action)
}

fn forbids(address: &str) -> bool {
    under(address, NO_AIM)
}
pub fn hypixel(address: &str) -> bool {
    under(address, &["hypixel.net"])
}
fn under(address: &str, all: &[&str]) -> bool {
    let address = rules::plain(address);
    all.iter().any(|s| {
        let under = address.strip_suffix(s);
        under.is_some_and(|u| u.is_empty() || u.ends_with('.'))
    })
}

impl Book {
    pub fn open(home: &Path, game: &Path, problems: &mut Vec<String>) -> Self {
        let mut take = |p: Option<String>| problems.extend(p);
        let (notes, p) = Notes::open(home);
        take(p);
        let (stats, p) = Stats::open(home);
        take(p);
        let (chat, p) = Chat::open(home);
        take(p);
        let (shots, p) = Shots::open(home, game);
        take(p);
        let (rules, p) = Rules::open(home);
        take(p);
        let day = kestrel_interface::clock::local();
        Self {
            notes,
            stats,
            chat,
            says: Says::default(),
            shots,
            sky: Default::default(),
            replays: Replays::open(game),
            rules,
            obey: true,
            here: None,
            today: [day.year, day.month, day.day],
            at: [0; 3],
            dimension: 0,
            alive: false,
            waiting: VecDeque::new(),
            news: News::default(),
            told: 0.,
            saved: 0.,
            problems: Vec::new(),
            message: Default::default(),
        }
    }
    fn day(&self) -> String {
        let [y, m, d] = self.today;
        format!("{y:04}-{m:02}-{d:02}")
    }

    /// Save what changed, but not with every letter. Returns problems that are new.
    pub fn save(&mut self, now: f64, all: bool) -> Vec<String> {
        if !all && now - self.saved < SAVE {
            return Vec::new();
        }
        self.saved = now;
        let done = [
            self.notes.save(),
            self.stats.save(),
            self.chat.save(),
            self.shots.save(),
            self.rules.save(),
        ];
        let now: Vec<_> = done.into_iter().filter_map(|d| d.err()).collect();
        let old = std::mem::replace(&mut self.problems, now.clone());
        now.into_iter().filter(|p| !old.contains(p)).collect()
    }
    /// Whether the last save failed, so that the next one can wait a moment.
    pub fn failing(&self) -> bool {
        !self.problems.is_empty()
    }

    /// A short message for the plugins that show them.
    pub fn announce(&mut self, kind: i32, text: String) {
        if self.waiting.len() < 8 {
            self.waiting.push_back((kind, text));
        }
    }
    pub fn over(&mut self, now: f64, text: String) {
        self.message = (text, now + STAY);
    }
    pub fn message(&self, now: f64) -> &str {
        if now < self.message.1 {
            &self.message.0
        } else {
            ""
        }
    }

    /// The address of the server here, if its rules forbid some of what plugins do
    /// and the player keeps to them.
    pub fn strict(&self) -> Option<&str> {
        self.guest().filter(|s| forbids(s))
    }
    /// The address of any server here, while the player keeps to their rules.
    pub fn guest(&self) -> Option<&str> {
        let server = self.here.as_ref().and_then(|h| h.server.as_deref());
        server.filter(|_| self.obey)
    }
    /// What such a server keeps this plugin from. Nothing for the others.
    pub fn stops(&self, about: &About) -> Option<Stop> {
        self.guest()?;
        if about.changes.iter().any(|c| c == "free_camera") {
            // It shows places that the player couldn't see, so few servers allow it.
            let text = "Off on servers, because most of them don't allow it.".into();
            return Some(Stop { all: true, text });
        }
        let server = self.strict()?;
        let reads = |name: &str| about.reads.iter().any(|r| r == name);
        let (all, text) = match &*about.id {
            "freelook" | "reach" | "map" | "creatures" => (
                true,
                format!("Off on {server}. Its rules don't clearly allow this."),
            ),
            "crosshair" => (
                false,
                format!(
                    "Doesn't react to players and creatures on {server}, because of its rules."
                ),
            ),
            "subtitles" => (
                false,
                format!("Doesn't show the side on {server}, because of its rules."),
            ),
            _ if about.changes.iter().any(|c| c == "look_around")
                || ["aim", "creatures", "sounds"].into_iter().any(reads) =>
            {
                (
                    false,
                    format!("Parts of it may stay off on {server}, because of its rules."),
                )
            }
            _ => return None,
        };
        Some(Stop { all, text })
    }

    /// The game as it is now. Fills in what only Kestrel knows.
    pub fn see(&mut self, now: f64, game: &mut Game, seen: Seen) {
        let a = &game.always;
        self.today = [a.year, a.month, a.day];
        let p = &game.player;
        self.at = [p.x, p.y, p.z].map(|n| n.floor() as i32);
        self.dimension = p.dimension;
        let alive = p.health > 0.;
        if self.alive && !alive && self.here.is_some() {
            self.stats.died();
        }
        self.alive = alive;
        if let Some(here) = &self.here {
            self.stats.see(seen, self.today, here);
            game.places = self.notes.near(here, self.at, self.dimension);
            if self.strict().is_some() {
                game.aim = Aim { player: 0, off: 1 };
                game.act.creature = 0;
                game.fight.reach = 0.;
                game.around = Around::default();
                game.duel.others = Default::default();
                game.land.map = 0;
                game.heard
                    .list
                    .iter_mut()
                    .for_each(|s| (s.side, s.far) = (0., 0.));
            }
        }
        if now - self.told > NEXT
            && let Some((kind, text)) = self.waiting.pop_front()
        {
            self.told = now;
            self.news = News {
                count: self.news.count + 1,
                kind,
                text: Text::new(&text),
            };
        }
        game.news = self.news;
        game.sky = self.sky.sky;
    }

    pub fn today(&mut self, date: &str) {
        if let Some(day) = crate::stats::date(date) {
            self.today = day;
        }
    }
    /// The player entered a world. Answers with the profile that a rule asks for.
    pub fn joined(&mut self, about: &Json, now: f64, known: impl Fn(u64) -> bool) -> Option<u64> {
        self.says.moved(now);
        let word = |name: &str| about[name].as_str().unwrap_or_default().to_string();
        let server = about["server"].as_str().map(rules::plain);
        let key = match &server {
            Some(address) => format!("server/{address}"),
            None => format!("world/{}", word("world")),
        };
        let name = word("name");
        let here = Here { key, name, server };
        if self.here.as_ref() != Some(&here) {
            self.chat.moved();
        }
        self.stats.moved();
        self.rules.refresh();
        let wanted = self.rules.value.pick(at(&here), known);
        self.here = Some(here);
        wanted
    }
    pub fn left(&mut self) {
        self.here = None;
        self.sky = Default::default();
        self.stats.moved();
    }
    /// Another world of the same server, where the next match is.
    pub fn arrived(&mut self) {
        self.stats.moved();
    }
    /// What the scoreboard is called.
    pub fn plays(&mut self, title: &str) {
        self.stats.plays(title);
    }
    /// Moments that the replay should remember, a line for each.
    pub fn moments(&mut self) -> String {
        std::mem::take(&mut self.stats.moments).join("\n")
    }
    /// What to write in the chat now.
    pub fn say(&mut self, held: &[i32], now: f64) -> Option<String> {
        if self.says.keys(held, now) {
            self.message.1 = now;
        }
        if let Some(why) = self.says.notice.take() {
            self.over(now, why.into());
        }
        if std::mem::take(&mut self.says.clip) {
            self.stats.moments.push("clip");
        }
        let server = self.here.as_ref().map(|h| h.server.as_deref())?;
        self.says.next(now, server)
    }
    pub fn title(&mut self, title: &str, now: f64) {
        if let Some(here) = &self.here
            && let Some(said) = self.stats.title(title, self.today, here)
        {
            self.announce(MATCH, said);
            self.says.ended(now);
        }
    }
    /// A replay is only a whole file some time after the player left.
    pub fn taped(&mut self) {
        self.replays.look();
    }
    pub fn shot(&mut self, file: &str) {
        if let Some(here) = &self.here {
            self.shots.made(file, &here.name);
        }
        self.shots.look();
    }
    /// Answers whether the player hides messages like this one.
    pub fn chat(&mut self, message: &Json, now: f64) -> bool {
        let me = message["me"].as_str().unwrap_or_default();
        let day = self.day();
        let hidden = self.chat.take(message, me, &day, now);
        if message["by"].as_str().is_some_and(str::is_empty)
            && let Some(here) = &self.here
        {
            let text = message["text"].as_str().unwrap_or_default();
            self.sky.hear(text);
            if says::starts(text) {
                self.stats.moved();
            }
            if let Some(said) = self.stats.hear(text, me, self.today, here) {
                self.announce(MATCH, said);
                self.says.ended(now);
            }
        }
        if !hidden && let Some(invite) = self.says.hear(message, now) {
            self.message = (invite, now + says::ANSWER);
        }
        hidden
    }

    /// The menu opened.
    pub fn look(&mut self) {
        self.rules.refresh();
        self.shots.first();
        self.shots.look();
        self.replays.look();
        self.chat.look_for("", "All");
    }
    pub fn forget_chat(&mut self) {
        self.chat.moved();
    }
    pub fn see_chat(&mut self, look: Look) {
        self.chat.look = look;
    }
    /// Whether a player just wrote the player's name.
    pub fn called(&self, now: f64) -> bool {
        (0. ..0.3).contains(&(now - self.chat.called))
    }
    /// How messages look, with the newest ones for the HUD.
    pub fn messages(&self, now: Option<f64>) -> Value {
        let lines = now.map(|now| ("lines", self.chat.new_lines(now)));
        Value::map(self.chat.look().into_iter().chain(lines))
    }
    pub fn chat_data(&mut self) -> Option<Value> {
        let day = self.day();
        self.chat.stale.then(|| self.chat.data(&day))
    }
    pub fn data(&self, names: &[(u64, String)]) -> [(&'static str, Value); 5] {
        let rule = |r: &rules::Rule| {
            let name = names.iter().find(|n| n.0 == r.profile);
            Value::map([
                ("id", (r.id as f64).into()),
                ("server", r.server.as_str().into()),
                ("world", r.name.as_str().into()),
                ("profile", name.map_or("", |n| &n.1).into()),
            ])
        };
        let rules = &self.rules.value;
        let here = self.here.as_ref();
        let picked = |at: At| Value::from(rules.about(at).map_or(0, |r| r.profile) as f64);
        let rules = Value::map([
            ("on", rules.on.into()),
            ("list", rules.list.iter().map(rule).collect()),
            // The profile of the rule for this place, and for all worlds, or 0.
            ("now", here.map_or(0f64.into(), |h| picked(at(h)))),
            ("all", picked(At::Worlds)),
            // Which address or world a new rule would be about.
            (
                "here",
                here.map_or(Value::Null, |h| {
                    Value::from(h.server.as_deref().unwrap_or_default())
                }),
            ),
        ]);
        [
            ("notes", self.notes.data(self.here.as_ref())),
            ("stats", self.stats.data(self.today)),
            ("shots", self.shots.data(self.today)),
            ("rules", rules),
            ("replays", self.replays.data(self.today)),
        ]
    }

    pub fn act(&mut self, action: &str, args: &[Value]) -> Result<Then, String> {
        let word = |i: usize| args.get(i).map(|a| a.text().to_string());
        let word = |i: usize| word(i).unwrap_or_default();
        let which = args.get(1).and_then(Value::num).unwrap_or(-1.);
        let here = self.here.as_ref();
        Ok(match action {
            "note_write" => {
                self.notes.write(&word(0), &word(1), here);
                Then::Nothing
            }
            "note_mark" => {
                let here = here.ok_or("Open a world first.")?;
                let name = word(0);
                Then::Say(self.notes.mark(&name, self.at, self.dimension, here)?)
            }
            "note_unmark" if which >= 0. => {
                self.notes.unmark(&word(0), which as usize);
                Then::Nothing
            }
            "stats_clear" => {
                self.stats.clear();
                self.stats.save()?;
                Then::Say("Your stats are deleted.".into())
            }
            "chat_find" => {
                self.chat.look_for(&word(0), &word(1));
                Then::Nothing
            }
            "chat_older" => {
                self.chat.older();
                Then::Nothing
            }
            "chat_picture" => {
                let lines = self.chat.picture();
                if lines.is_empty() {
                    return Err("There is no message to copy.".into());
                }
                Then::Ask(
                    "chat_picture",
                    lines.iter().map(|l| l.as_str().into()).collect(),
                )
            }
            "chat_hide" => Then::Say(self.chat.hide(&word(0), &word(1))?),
            "chat_unhide" => {
                self.chat.show(&word(0), &word(1));
                Then::Nothing
            }
            "shots_more" => {
                self.shots.more();
                Then::Nothing
            }
            "shot_show" => match self.shots.path(&word(0)) {
                Some(path) => Then::Large(path.to_string_lossy().into()),
                None => Then::Nothing,
            },
            "shot_folder" => {
                let path = self.shots.path(&word(0)).ok_or("It is no longer there.")?;
                kestrel_store::show_path(&path)
                    .map_err(|e| format!("Could not open the folder. {e}"))?;
                Then::Nothing
            }
            "shot_copy" => {
                let path = self.shots.path(&word(0)).ok_or("It is no longer there.")?;
                Then::Ask("shot_copy", vec![path.to_string_lossy().into()])
            }
            "shot_delete" => {
                let path = self.shots.path(&word(0)).ok_or("It is no longer there.")?;
                kestrel_store::recycle(&path)
                    .map_err(|e| format!("Could not delete the screenshot. {e}"))?;
                self.shots.gone(&word(0));
                Then::Say(GONE.into())
            }
            "replay_watch" => {
                let path = self.replays.path(&word(0))?;
                Then::Ask("replay_watch", vec![path.to_string_lossy().into()])
            }
            "replay_moment" => {
                let path = self.replays.path(&word(0))?;
                let (at, kind) = self.replays.moment(&word(0), &word(1))?;
                let path = path.to_string_lossy().into();
                Then::Ask("replay_moment", vec![path, at.into(), kind.into()])
            }
            "replay_delete" => {
                let path = self.replays.path(&word(0))?;
                kestrel_store::recycle(&path)
                    .map_err(|e| format!("Could not delete the replay. {e}"))?;
                // The camera's way through it, if it has one, and what is known about it.
                for beside in ["way", "marks", "about"] {
                    let _ = std::fs::remove_file(format!("{}.{beside}", path.display()));
                }
                self.replays.gone(&word(0));
                Then::Say(GONE.into())
            }
            "rules_use" => {
                self.rules.refresh();
                self.rules.value.on = args.first().is_some_and(Value::truthy);
                self.rules.changed = true;
                self.rules.save()?;
                Then::Nothing
            }
            "rule_here" => {
                let here = here.ok_or("Open a world first.")?;
                let profile = args.first().and_then(Value::num).unwrap_or(0.) as u64;
                self.rules.refresh();
                // The same place has one rule, and picking again changes it.
                let all = args.get(1).is_some_and(Value::truthy) && here.server.is_none();
                let place = if all { At::Worlds } else { at(here) };
                let rules = &mut self.rules.value;
                let id = rules.about(place).map_or(0, |r| r.id);
                rules.put(id, place, profile)?;
                rules.on = true;
                self.rules.changed = true;
                self.rules.save()?;
                Then::Nothing
            }
            "rule_remove" => {
                self.rules.refresh();
                let id = args.first().and_then(Value::num).unwrap_or(0.) as u64;
                self.rules.value.remove(id);
                self.rules.changed = true;
                self.rules.save()?;
                Then::Nothing
            }
            _ => Then::Nothing,
        })
    }
}

/// Where the player is, as rules see it.
fn at(here: &Here) -> At<'_> {
    match &here.server {
        Some(address) => At::Server(address),
        None => At::World {
            folder: here.key.strip_prefix("world/").unwrap_or_default(),
            name: &here.name,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_rule_picks_the_profile_and_messages_wait_their_turn() {
        let dir = tempfile::tempdir().unwrap();
        let (mut rules, _) = Rules::open(dir.path());
        let summit = At::Server("summit.example");
        rules.value.put(0, summit, 7).unwrap();
        rules.changed = true;
        let mut book = Book::open(dir.path(), dir.path(), &mut Vec::new());
        // The launcher saves the rule while the game runs.
        rules.save().unwrap();
        let summit = json!({"server": "bed.summit.example:25565", "name": "Summit"});
        assert_eq!(book.joined(&summit, 0., |_| true), Some(7));
        assert_eq!(book.joined(&summit, 0., |_| false), None);
        let own = json!({"world": "Valley", "name": "Valley"});
        assert_eq!(book.joined(&own, 0., |_| true), None);
        let picked = |book: &Book| book.data(&[])[3].1.field("now").num();
        assert_eq!(picked(&book), Some(0.));
        book.act("rule_here", &[7f64.into(), false.into()]).unwrap();
        assert_eq!(picked(&book), Some(7.));
        book.act("rule_here", &[8f64.into(), true.into()]).unwrap();
        assert_eq!(book.joined(&own, 0., |_| true), Some(7));
        let other = json!({"world": "Hills", "name": "Hills"});
        assert_eq!(book.joined(&other, 0., |_| true), Some(8));

        let mut game = Game::default();
        game.aim.player = 1;
        book.announce(MATCH, "One".into());
        book.announce(PLUGIN, "Two".into());
        book.see(1., &mut game, Seen::default());
        assert_eq!((game.news.count, game.news.text.str()), (1, "One"));
        book.see(1.1, &mut game, Seen::default());
        assert_eq!(game.news.count, 1);
        book.see(1.5, &mut game, Seen::default());
        assert_eq!((game.news.kind, game.aim.player), (PLUGIN, 1));

        game.heard.list[0].far = 5.;
        game.around.list[0].count = 3;
        game.land.map = 1;
        let strict = json!({"server": "mc.hypixel.net", "name": "Hypixel"});
        book.joined(&strict, 0., |_| true);
        book.see(2., &mut game, Seen::default());
        assert_eq!((game.aim.player, game.aim.off), (0, 1));
        assert_eq!(game.heard.list[0].far, 0.);
        assert_eq!((game.around.list[0].count, game.land.map), (0, 0));
        let about = |id: &str| -> About {
            let about = json!({"id": id, "name": id, "note": "A test", "group": "HUD"});
            serde_json::from_value(about).unwrap()
        };
        let stop = book.stops(&about("freelook")).unwrap();
        assert!(stop.all && stop.text.contains("mc.hypixel.net"));
        assert!(!book.stops(&about("crosshair")).unwrap().all);
        assert!(book.stops(&about("clock")).is_none());
        // A camera that flies stays off on every server.
        let mut fly = about("fly");
        fly.changes = vec!["free_camera".into()];
        assert!(book.stops(&fly).unwrap().all);
        book.joined(&json!({"server": "play.example.net"}), 0., |_| true);
        assert!(book.stops(&fly).unwrap().all && book.stops(&about("freelook")).is_none());
        book.joined(&own, 0., |_| true);
        assert!(book.stops(&fly).is_none());
        book.joined(&strict, 0., |_| true);
        // The player may decide otherwise.
        book.obey = false;
        assert!(book.stops(&fly).is_none());
        let mut game = Game::default();
        (game.aim.player, game.land.map) = (1, 1);
        book.see(3., &mut game, Seen::default());
        assert_eq!((game.aim.player, game.aim.off, game.land.map), (1, 0, 1));
        assert!(book.stops(&about("freelook")).is_none());
        assert!(!forbids("nothypixel.net"));
        assert!(ACTIONS.iter().all(|a| knows(a)));
        assert!(book.act("shot_delete", &["../rules.json".into()]).is_err());
    }
}
