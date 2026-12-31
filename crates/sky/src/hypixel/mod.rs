//! Hypixel's games, outside of SkyBlock: what its scoreboard, menus and messages say, as pages and
//! as a layout for each game. It only reads what the player sees too. What it asks the server for
//! is a command that the player just pressed a button for.
mod board;
mod games;
mod menus;
mod people;
mod recorder;

use crate::{
    Menu,
    text::{clean, like, whole},
};
use board::{Board, Kind};
use games::{GAMES, Game};
use people::{People, is_name, who};
use recorder::Recorder;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, VecDeque},
    path::{Path, PathBuf},
};

/// The plugin's name.
pub const ID: &str = "hypixel";
/// How long a line about who beat whom stays, in seconds.
const STAYS: f64 = 7.;
const LINES: usize = 5;
/// After the title that ends a game, so that it can be read and the rewards are known.
const WAITS: f64 = 2.5;
/// Rewards that come later than this are about something else.
const REWARDS: f64 = 20.;
/// A reward can be heard a moment before the title that it belongs to.
const EARLY: f64 = 1.;
/// How long the page about a game can be opened again.
const OVER: f64 = 180.;

/// Something the player carries.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Carried {
    pub kind: String,
    pub name: String,
    pub count: i32,
}
impl Carried {
    pub fn new(kind: &str, name: &str, count: i32) -> Self {
        Self {
            kind: kind.into(),
            name: clean(name),
            count,
        }
    }
}
#[derive(Default)]
struct Set {
    on: bool,
    pages: bool,
    layouts: bool,
    short: bool,
    ends: bool,
    remember: bool,
}
/// What stays from one start to the next.
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Kept {
    stars: Vec<String>,
    /// The mode that was played last, by game.
    modes: BTreeMap<String, String>,
    /// What the scoreboard of its lobby said last.
    facts: BTreeMap<String, Vec<(String, String)>>,
    level: String,
}
#[derive(Clone, Default)]
struct End {
    won: bool,
    game: &'static str,
    mode: String,
    time: i32,
    counts: Vec<(i32, &'static str)>,
    earned: Vec<String>,
    at: f64,
    told: bool,
}
#[derive(Default)]
pub struct Hypixel {
    set: Set,
    file: PathBuf,
    kept: Kept,
    board: Board,
    /// The player first, then those in the list of players.
    names: Vec<String>,
    bag: Vec<Carried>,
    people: People,
    recorder: Recorder,
    now: f64,
    /// When the game began, and what happened in it.
    began: f64,
    /// The scoreboard as the game went on, before the server cleared it.
    last: Vec<(String, String)>,
    lost: i32,
    bought: Vec<String>,
    feed: VecDeque<(f64, Value)>,
    end: Option<End>,
    early: Vec<(f64, String)>,
    /// What `/play` calls the mode here.
    mode: String,
    says: VecDeque<String>,
    /// The last menu, with its page.
    page: Option<(Menu, Vec<Carried>, Option<Value>)>,
    /// Something changed that shows.
    new: bool,
}

impl Hypixel {
    pub fn new(folder: &Path) -> Self {
        let file = folder.join("hypixel.json");
        let old = std::fs::read(&file).ok();
        Self {
            kept: old
                .and_then(|o| serde_json::from_slice(&o).ok())
                .unwrap_or_default(),
            file,
            recorder: Recorder::new(folder),
            ..Self::default()
        }
    }
    fn keep(&self) {
        if let Ok(bytes) = serde_json::to_vec_pretty(&self.kept) {
            // Losing a star is no reason to bother the player.
            _ = kestrel_store::write_whole(&self.file, &bytes);
        }
    }
    /// None while the plugin is off.
    pub fn choose(&mut self, set: Option<&BTreeMap<String, Value>>) {
        let is = |id: &str| set.and_then(|s| s.get(id)).is_some_and(|v| *v == true);
        self.set = Set {
            on: set.is_some(),
            pages: is("pages"),
            layouts: is("layouts"),
            short: is("short"),
            ends: is("ends"),
            remember: is("remember"),
        };
        (self.page, self.new) = (None, true);
    }
    /// Whether the player is on Hypixel with the plugin on.
    pub fn on(&self) -> bool {
        self.set.on && self.board.on
    }
    fn me(&self) -> &str {
        self.names.first().map_or("", |n| n)
    }

    /// The scoreboard, the names in the list of players and what the player carries.
    pub fn see(&mut self, title: &str, lines: &[String], tab: &[String], bag: Vec<Carried>) {
        let was = std::mem::take(&mut self.board);
        let title = &clean(title);
        self.board = Board::read(title, lines);
        self.bag = bag;
        self.new = true;
        if !self.board.on {
            // Between two of its servers there is no scoreboard for a moment.
            return;
        }
        self.names.truncate(1);
        let others = tab.iter().filter_map(|t| t.split(' ').find_map(who));
        let me = self.me().to_string();
        let others: Vec<_> = others.filter(|n| *n != me).map(String::from).collect();
        self.names.extend(others);
        if self.set.on && self.set.remember {
            self.recorder.board(title, lines, &self.names);
        }
        let kind = self.board.kind;
        if kind.plays() {
            if !was.kind.plays() && self.end.is_none() {
                self.starts();
            }
            self.last.clone_from(&self.board.pairs);
        } else if kind == Kind::Wait && was.kind != Kind::Wait {
            self.end = None;
            self.starts();
        } else if kind == Kind::Lobby {
            // Whoever went on wants another game, and not the last one.
            self.end = None;
            self.lobby();
        }
    }
    fn starts(&mut self) {
        self.began = self.now;
        self.last.clear();
        self.bought.clear();
        self.feed.clear();
        self.lost = 0;
    }
    fn lobby(&mut self) {
        self.mode.clear();
        let Some(game) = self.board.game else {
            let level = ["Hypixel Level", "Level"]
                .iter()
                .find_map(|n| self.board.pair(n));
            if let Some(level) = level.filter(|l| **l != self.kept.level) {
                self.kept.level = level.into();
                self.keep();
            }
            return;
        };
        let word = |name: &str| {
            let name = name
                .trim_start_matches("Your ")
                .trim_start_matches("Total ");
            name.trim_start_matches("Overall ").to_string()
        };
        // Those that say most about it come first.
        const FIRST: [&str; 4] = ["Level", "Wins", "Winstreak", "Kills"];
        let mut all: Vec<_> = { self.board.pairs.iter() }
            .map(|(n, v)| (word(n), v.clone()))
            .filter(|p| FIRST.contains(&&*p.0))
            .collect();
        all.sort_by_key(|p| FIRST.iter().position(|f| *f == p.0));
        all.truncate(3);
        if !all.is_empty() && self.kept.facts.get(game.id) != Some(&all) {
            self.kept.facts.insert(game.id.into(), all);
            self.keep();
        }
    }

    /// What the player carries now, for a game that says it together with the menu.
    pub fn carry(&mut self, bag: Vec<Carried>) {
        self.bag = bag;
    }
    /// The page for a menu that is open, or None for a chest.
    pub fn page(&mut self, menu: &Menu) -> Option<Value> {
        if !self.on() {
            return None;
        }
        if let Some((_, _, page)) =
            { self.page.as_ref() }.filter(|p| p.0 == *menu && p.1 == self.bag)
        {
            return page.clone();
        }
        if self.set.remember {
            self.recorder.menu(menu, &self.names);
        }
        let page = { self.set.pages }
            .then(|| menus::page(menu, &self.bag))
            .flatten();
        self.page = Some((menu.clone(), self.bag.clone(), page.clone()));
        page
    }

    /// The large words in the middle of the picture.
    pub fn title(&mut self, text: &str) {
        if !self.on() {
            return;
        }
        let text = clean(text);
        if self.set.remember {
            self.recorder.title(&text, &self.names);
        }
        let word = text
            .trim_matches(|c: char| !c.is_alphanumeric())
            .to_uppercase();
        let won = match &*word {
            "VICTORY" | "YOU WON" | "YOU WIN" => true,
            "GAME OVER" | "DEFEAT" | "YOU LOST" | "YOU LOSE" => false,
            _ => return,
        };
        // A title can change its color while it shows.
        if !self.board.kind.plays() || self.end.is_some() {
            return;
        }
        let count = |name: &str| {
            let one = self.last.iter().find(|p| p.0 == name);
            one.map(|p| whole(&p.1))
        };
        let names = [
            ("Kills", "Kills"),
            ("Final Kills", "Final kills"),
            ("Beds Broken", "Beds"),
            ("Goals", "Goals"),
        ];
        let mut counts: Vec<_> = { names.iter() }
            .filter_map(|(n, says)| Some((count(n)?, *says)))
            .collect();
        counts.push((self.lost, "Deaths"));
        counts.truncate(4);
        let mode = games::mode(&self.mode).map(|m| m.1);
        self.end = Some(End {
            won,
            game: self.board.game.map_or("", |g| g.name),
            mode: mode.or(self.board.pair("Mode")).unwrap_or_default().into(),
            time: (self.now - self.began) as i32,
            counts,
            earned: { std::mem::take(&mut self.early).into_iter() }
                .filter(|e| self.now - e.0 < EARLY)
                .map(|e| e.1)
                .collect(),
            at: self.now,
            told: false,
        });
        self.new = true;
    }

    /// A message that no player wrote: its text, its pieces with their colors, and what a click on
    /// it runs. True if it should not show in the chat.
    pub fn hear(&mut self, text: &str, runs: &Value, commands: &[String]) -> bool {
        if !self.on() {
            return false;
        }
        let text = clean(text);
        let play = commands.iter().find_map(|c| c.strip_prefix("/play "));
        if let Some(mode) = play.filter(|m| is_mode(m)) {
            // Only the server offers to play the same again.
            self.mode = mode.into();
            if let Some((game, _)) = games::mode(mode) {
                self.kept.modes.insert(game.id.into(), mode.into());
            }
            self.new = true;
        }
        let me = self.me().to_string();
        for line in text.lines().map(str::trim) {
            let people = self.people.hear(line, &me, self.now);
            self.new |= people;
            // What it says about people is known, and full of names.
            if self.set.remember && !people {
                self.recorder.said(line, &self.names);
            }
            self.earns(line);
            if self.board.kind == Kind::BedWars
                && let Some(all) = like(line, "* purchased *")
                && who(all[0]).is_some_and(|n| self.names.iter().any(|m| m == n))
                && self.bought.len() < 12
            {
                self.upgrade(all[1]);
            }
        }
        if !self.board.kind.plays() {
            return false;
        }
        let line = text.trim();
        let beats = self.beats(line);
        let bed = line.contains("BED DESTRUCTION") || line.contains("Bed was ");
        if !(beats || bed && !line.contains('\n')) {
            return false;
        }
        if beats && line.split(' ').next() == Some(&me) {
            self.lost += 1;
        }
        self.feed.push_back((self.now + STAYS, runs.clone()));
        if self.feed.len() > LINES {
            self.feed.pop_front();
        }
        self.new = true;
        // A lost bed matters too much to only stand at the side.
        beats && self.set.short && self.set.layouts
    }
    fn earns(&mut self, line: &str) {
        let now = self.now;
        let Some((count, what)) = { line.strip_prefix('+') }.and_then(|l| l.split_once(' ')) else {
            return;
        };
        let what = what.split_once(" (").map_or(what, |w| w.0);
        let what = what.trim_end_matches('!');
        let good = ["experience", "coins", "tokens", "souls"];
        if good.iter().any(|g| what.to_lowercase().ends_with(g))
            && count.bytes().all(|b| b.is_ascii_digit() || b == b',')
        {
            let earned = format!("+{count} {}", what.replace("Experience", "experience"));
            match self.end.as_mut().filter(|e| now - e.at < REWARDS) {
                Some(end) if end.earned.len() < 6 => end.earned.push(earned),
                Some(_) => return,
                None => {
                    self.early.retain(|e| now - e.0 < EARLY);
                    self.early.push((now, earned));
                }
            }
            self.new = true;
        }
    }
    /// "Reinforced Armor II" takes the place of "Reinforced Armor I".
    fn upgrade(&mut self, what: &str) {
        let what = what.trim_end_matches(['!', '.']);
        let plain = |w: &str| w.trim_end_matches(['I', 'V']).trim_end().to_string();
        self.bought.retain(|b| plain(b) != plain(what));
        self.bought.push(what.into());
        self.new = true;
    }
    /// Whether it says how someone here lost a life.
    fn beats(&self, line: &str) -> bool {
        if line.contains('\n') || line.contains(": ") {
            return false;
        }
        let Some((first, rest)) = line.split_once(' ') else {
            return false;
        };
        let here = |n: &str| self.names.iter().any(|m| m == n);
        // The one who did it stands at the end, whatever the words before are.
        let end = rest
            .trim_end_matches(" FINAL KILL!")
            .trim_end_matches(['.', '!']);
        let by = end.rsplit(' ').next().is_some_and(here);
        here(first)
            && (by
                || ["void", "died", "disconnected", "burned", "drowned", "fell"]
                    .iter()
                    .any(|w| end.split(' ').any(|e| e == *w)))
    }

    /// Several times a second. Answers whether anything that shows is new.
    pub fn tick(&mut self, now: f64) -> bool {
        self.now = now;
        while self.feed.front().is_some_and(|f| f.0 < now) {
            self.feed.pop_front();
            self.new = true;
        }
        if self.end.as_ref().is_some_and(|e| now - e.at > OVER) {
            (self.end, self.new) = (None, true);
        }
        let asks = self.people.asks.len();
        self.people.asks.retain(|a| a.until > now);
        self.new |= asks != self.people.asks.len();
        if self.set.remember {
            self.recorder.save(now, false);
        }
        std::mem::take(&mut self.new)
    }
    /// Whether the page about the end of a game should open now.
    pub fn ends(&mut self) -> bool {
        let (on, now) = (self.on() && self.set.ends, self.now);
        let end = self.end.as_mut().filter(|e| !e.told && now - e.at > WAITS);
        end.is_some_and(|e| {
            e.told = true;
            on && now - e.at < REWARDS
        })
    }
    /// What to send to the server, one after the other.
    pub fn say(&mut self) -> Option<String> {
        self.says.pop_front()
    }
    /// The player left. Going from one of its servers to the next is not that.
    pub fn left(&mut self) {
        self.names.truncate(1);
        self.people = People::default();
        self.board = Board::default();
        self.end = None;
        self.says.clear();
        self.starts();
        self.recorder.save(self.now, true);
        self.new = true;
    }
    pub fn player(&mut self, me: &str) {
        if self.me() != me && !me.is_empty() {
            self.names = vec![me.into()];
        }
    }

    /// The player pressed something on one of the pages.
    pub fn press(&mut self, what: &str, which: &str) {
        self.new = true;
        let which = which.trim();
        let command = match what {
            "play" if is_mode(which) => {
                self.end = None;
                if let Some((game, _)) = games::mode(which) {
                    self.kept.modes.insert(game.id.into(), which.into());
                    self.keep();
                }
                self.mode = which.into();
                format!("/play {which}")
            }
            "mode" => {
                if let Some((game, _)) = games::mode(which) {
                    self.kept.modes.insert(game.id.into(), which.into());
                    self.keep();
                }
                return;
            }
            "star" if games::by_id(which).is_some() => {
                let had = self.kept.stars.len();
                self.kept.stars.retain(|s| s != which);
                if had == self.kept.stars.len() {
                    self.kept.stars.push(which.into());
                }
                return self.keep();
            }
            "end" => {
                self.end = None;
                return;
            }
            "lobby" => "/lobby".into(),
            "friends" => "/friend list".into(),
            "party" => "/party list".into(),
            "leave" => "/party leave".into(),
            "warp" => "/party warp".into(),
            _ if !is_name(which) => return,
            "invite" => format!("/party invite {which}"),
            "lead" => format!("/party transfer {which}"),
            "remove" => format!("/party remove {which}"),
            "join" | "accept" => {
                let party = what == "join";
                self.people.answered(which, party);
                format!("/{} accept {which}", if party { "party" } else { "friend" })
            }
            "deny" => {
                self.people.answered(which, false);
                format!("/friend deny {which}")
            }
            "ignore" => return self.people.answered(which, true),
            _ => return,
        };
        if self.on() && self.says.len() < 4 {
            self.says.push_back(command);
        }
    }

    /// What the pages show beside the slots of a menu.
    pub fn data(&self) -> Value {
        if !self.on() {
            return Value::Null;
        }
        let star = |g: &Game| self.kept.stars.iter().any(|s| s == g.id);
        let game = |g: &Game| {
            let mode = self.kept.modes.get(g.id).map_or(g.modes[0].1, |m| m);
            let facts = self.kept.facts.get(g.id).into_iter().flatten();
            json!({
                "id": g.id, "name": g.name, "note": g.note, "star": star(g), "mode": mode,
                "modes": g.modes.iter().map(|m| json!({"name": m.0, "id": m.1})).collect::<Value>(),
                "facts": facts.map(|f| json!({"name": f.0, "value": f.1})).collect::<Value>(),
            })
        };
        let (mut first, rest): (Vec<_>, Vec<_>) = GAMES.iter().partition(|g| star(g));
        first.extend(rest);
        let p = &self.people;
        let me = self.me();
        json!({
            "games": first.into_iter().map(game).collect::<Value>(),
            "level": self.kept.level,
            "party": self.party(),
            "leads": p.lead == me && !me.is_empty(),
            "friends": p.friends.iter().map(|f| json!({"name": f.name, "place": f.place, "with": p.party.contains(&f.name)})).collect::<Value>(),
            "listed": p.listed,
            "asks": p.asks.iter().map(|a| json!({"name": a.name, "party": a.party})).collect::<Value>(),
            "end": self.end.as_ref().map(|e| json!({
                "won": e.won, "game": e.game, "mode": e.mode,
                "time": format!("{}:{:02}", e.time / 60, e.time % 60),
                "counts": e.counts.iter().map(|c| json!({"count": c.0, "name": c.1})).collect::<Value>(),
                "earned": e.earned, "again": self.mode,
            })),
        })
    }
    fn party(&self) -> Value {
        let one =
            |n: &String| json!({"name": n, "lead": *n == self.people.lead, "own": n == self.me()});
        self.people.party.iter().map(one).collect()
    }

    /// The layout for what goes on now. `rows` are the lines of the scoreboard with their colors.
    pub fn hud(&self, rows: &Value) -> Option<Value> {
        let b = &self.board;
        if !self.on() || !self.set.layouts || b.kind == Kind::Other {
            return None;
        }
        let text = |row: &Value| -> String {
            let runs = row["runs"].as_array().into_iter().flatten();
            clean(&runs.filter_map(|r| r["text"].as_str()).collect::<String>())
        };
        let rows = || rows.as_array().into_iter().flatten();
        let goals: Vec<_> = { rows() }
            .filter_map(|r| goals(&text(r), &r["runs"]))
            .collect();
        let goals = if b.kind == Kind::Duel {
            goals
        } else {
            Vec::new()
        };
        let left = rows().filter(|r| {
            let line = text(r);
            let line = line.trim();
            !b.known.contains(line) && (goals.is_empty() || !line.contains(BALL))
        });
        let mut now = json!({
            "kind": b.kind.name(),
            "lines": left.cloned().collect::<Value>(),
            "feed": self.feed.iter().map(|f| json!({"runs": f.1})).collect::<Value>(),
            "party": self.party(),
        });
        match b.kind {
            Kind::Lobby => {
                now["title"] = match (b.game, b.pair("Lobby")) {
                    (Some(game), _) => format!("{} lobby", game.name),
                    (None, Some(n)) => format!("Main lobby {n}"),
                    (None, None) => "Main lobby".into(),
                }
                .into();
                let pairs = b.pairs.iter().filter(|p| p.0 != "Lobby");
                now["facts"] = pairs.map(|p| json!({"name": p.0, "value": p.1})).collect();
                now["keys"] = self.keys();
            }
            Kind::Wait => {
                let mode = games::mode(&self.mode).map(|m| m.1).or(b.pair("Mode"));
                let name = b.game.map_or("Your game", |g| g.name);
                now["title"] = match mode {
                    Some(mode) => format!("{name}, {mode}"),
                    None => name.into(),
                }
                .into();
                let players = b.pair("Players").unwrap_or_default().replace('/', " of ");
                now["note"] = match &*b.starts {
                    "" => format!("Waiting for players, {players}."),
                    starts => format!("Starts in {starts} with {players} players."),
                }
                .into();
                now["map"] = b.pair("Map").unwrap_or_default().into();
                now["keys"] = self.keys();
            }
            Kind::BedWars => {
                let one = |t: &board::Team| json!({"name": t.name, "color": t.color, "bed": t.bed, "left": t.left, "own": t.own});
                now["teams"] = b.teams.iter().map(one).collect();
                let have = menus::COINS.iter().zip(menus::have(&self.bag));
                now["have"] = have
                    .map(|(c, n)| json!({"coin": c.0, "count": n}))
                    .collect();
                now["bought"] = json!(self.bought);
                now["tally"] = b.tally().into();
            }
            Kind::SkyWars => {
                now["left"] = b.count("Players left").into();
                now["kills"] = b.count("Kills").into();
                now["kit"] = b.pair("Kit").unwrap_or_default().into();
            }
            Kind::Duel => {
                now["time"] = b.pair("Time Left").unwrap_or_default().into();
                let mode = games::mode(&self.mode).map(|m| m.1).or(b.pair("Mode"));
                now["mode"] = mode.unwrap_or_default().into();
                // Who stands behind which score isn't said, so the scores have their team's color.
                now["goals"] = goals
                    .iter()
                    .map(|g| json!({"count": g.0, "of": g.1, "color": g.2}))
                    .collect();
                now["foe"] = b.foes.first().map_or("", |f| f).into();
                now["me"] = self.me().into();
                now["tally"] = b.tally().into();
            }
            Kind::Other => {}
        }
        if let Some((what, when)) = b.next.as_ref().filter(|_| b.kind.plays()) {
            now["next"] =
                json!({"coin": coming(what).0, "text": format!("{} {when}", coming(what).1)});
        }
        Some(now)
    }
    /// The things in the hotbar that open something, with their key.
    fn keys(&self) -> Value {
        let one = |(i, c): (usize, &Carried)| {
            let name = c.name.trim();
            let name = name.strip_suffix("(Right Click)")?.trim();
            let name = match name {
                "Game Menu" => "Games",
                "My Profile" => "Your profile",
                "Return to Lobby" => "Leave",
                name => name,
            };
            Some(json!({"key": i + 1, "name": name}))
        };
        { self.bag.iter().take(9).enumerate() }
            .filter_map(one)
            .collect()
    }
}

const BALL: char = '⬤';
/// How many of the goals of one side are filled, from its line of colored balls.
fn goals(line: &str, runs: &Value) -> Option<(usize, usize, String)> {
    let of = line.matches(BALL).count();
    if of == 0 {
        return None;
    }
    let runs = runs.as_array().into_iter().flatten();
    let color = |r: &Value| r["color"].as_str().unwrap_or_default().to_lowercase();
    // Kestrel's own grey is a little blue.
    let grey = |c: &str| {
        let part = |i: usize| i32::from_str_radix(c.get(i..i + 2)?, 16).ok();
        let parts = [part(1), part(3), part(5)].map(Option::unwrap_or_default);
        parts.iter().max().unwrap() - parts.iter().min().unwrap() < 40
    };
    let filled = runs.filter(|r| !grey(&color(r)));
    let (mut count, mut own) = (0, String::new());
    for run in filled {
        count += run["text"].as_str().map_or(0, |t| t.matches(BALL).count());
        own = color(run);
    }
    if own.is_empty() {
        // Nobody scored yet, so only the letter in front may say whose it is.
        let team = games::TEAMS
            .iter()
            .find(|t| line.contains(&format!("[{}]", &t.0[..1])));
        own = team.map_or("#a9b8c5", |t| t.1).into();
    }
    Some((count, of, own))
}
/// What comes next, with the picture for it.
fn coming(what: &str) -> (&'static str, String) {
    let tier = what.split(' ').next().unwrap_or_default();
    match tier {
        "Diamond" => ("diamond", "Diamonds come faster in".into()),
        "Emerald" => ("emerald", "Emeralds come faster in".into()),
        "Refill" => ("", "Chests fill again in".into()),
        "Bed" => ("", "All beds break in".into()),
        "Sudden" => ("", "Dragons come in".into()),
        "Game" => ("", "The game ends in".into()),
        _ => ("", format!("{what} in")),
    }
}
/// What `/play` can be asked for, so that nothing else gets into a command.
fn is_mode(text: &str) -> bool {
    (1..=48).contains(&text.len())
        && text
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}

#[cfg(test)]
mod tests;
