//! What Hypixel's scoreboard says, as values.
use super::games::{self, Game, TEAMS};
use crate::text::{is, seconds, whole};
use std::collections::BTreeSet;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Kind {
    /// Sparrow has no layout for this, so the scoreboard stays.
    #[default]
    Other,
    Lobby,
    /// Before a game begins.
    Wait,
    BedWars,
    SkyWars,
    Duel,
}
impl Kind {
    pub fn plays(self) -> bool {
        matches!(self, Self::BedWars | Self::SkyWars | Self::Duel)
    }
    pub fn name(self) -> &'static str {
        match self {
            Self::Other => "",
            Self::Lobby => "lobby",
            Self::Wait => "wait",
            Self::BedWars => "bedwars",
            Self::SkyWars => "skywars",
            Self::Duel => "duel",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Team {
    pub name: &'static str,
    pub color: &'static str,
    pub bed: bool,
    /// Players that are left without a bed.
    pub left: i32,
    pub own: bool,
}
#[derive(Clone, Default)]
pub struct Board {
    pub on: bool,
    pub kind: Kind,
    pub game: Option<&'static Game>,
    /// Every "name: value" line.
    pub pairs: Vec<(String, String)>,
    pub teams: Vec<Team>,
    /// What happens next, and when.
    pub next: Option<(String, String)>,
    /// How long until the game starts, or empty while it waits for players.
    pub starts: String,
    pub foes: Vec<String>,
    /// Lines that the layout shows or that say nothing, so they can be left out.
    pub known: BTreeSet<String>,
}
/// Names of pairs that only the scoreboard of a lobby has.
const LOBBY: &[&str] = &[
    "Level",
    "Your Level",
    "Hypixel Level",
    "Tokens",
    "Coins",
    "Souls",
    "Lobby",
    "Total Wins",
    "Total Kills",
];
/// What stands above the other player of a duel. The last one is there once it is over.
const FOES: [&str; 3] = ["Opponent", "Opponents", "Player"];

impl Board {
    pub fn read(title: &str, lines: &[String]) -> Self {
        let mut b = Self::default();
        let lines: Vec<&str> = lines.iter().map(|l| l.trim()).collect();
        let title = title.trim().to_uppercase();
        b.on = lines.iter().any(|l| l.ends_with("hypixel.net")) || title.contains("SKYBLOCK");
        if !b.on || title.contains("SKYBLOCK") {
            return b;
        }
        let word = title.trim_matches(|c: char| !c.is_ascii_alphanumeric());
        b.game = games::named(word).or_else(|| {
            let duel = word.contains("DUEL") || word.contains("BRIDGE");
            games::by_id("duels").filter(|_| duel)
        });
        let mut under = "";
        for line in &lines {
            let first = line.split(' ').next().unwrap_or_default();
            let mut known = line.is_empty()
                || line.ends_with("hypixel.net")
                // The day and the number of the server.
                || first.split('/').count() == 3;
            if line.is_empty() {
                under = "";
            } else if let Some(team) = team(line) {
                b.teams.push(team);
                known = true;
            } else if let Some((name, value)) = line.split_once(": ") {
                b.pairs.push((name.trim().into(), value.trim().into()));
            } else if let Some(name) = line.strip_suffix(':') {
                under = name;
                known = name == "Next Event" || FOES.contains(&name);
            } else if under == "Next Event" {
                // Such as Refill 0:48.
                if let Some((what, when)) = line.rsplit_once(' ') {
                    b.next = Some((what.into(), when.into()));
                    known = true;
                }
            } else if FOES.contains(&under) {
                b.foes.push(foe(line));
                known = true;
            } else if is(line, "Starting in *") {
                b.starts = short(line);
                known = true;
            } else if line.starts_with("Waiting") {
                known = true;
            } else if let Some((what, when)) = line.split_once(" in ")
                && when.contains(':')
            {
                b.next = Some((what.into(), when.into()));
                known = true;
            }
            if known {
                b.known.insert((*line).to_string());
            }
        }
        if let Some(one) = b.pair("Opponent").map(foe) {
            b.foes.push(one);
        }
        let game = b.game.map_or("", |g| g.id);
        let main = word == "HYPIXEL" || word.starts_with("HYPIXEL ");
        b.kind = if b.pair("Players").is_some_and(|p| p.contains('/')) {
            Kind::Wait
        } else if game == "bedwars" && b.teams.len() > 1 {
            Kind::BedWars
        } else if game == "skywars" && b.pair("Players left").is_some() {
            Kind::SkyWars
        } else if game == "duels" && (b.pair("Time Left").is_some() || !b.foes.is_empty()) {
            Kind::Duel
        } else if main
            || ["bedwars", "skywars", "duels"].contains(&game)
                && b.pairs.iter().any(|p| LOBBY.contains(&&*p.0))
        {
            Kind::Lobby
        } else {
            Kind::Other
        };
        let shown: &[&str] = match b.kind {
            Kind::Other => {
                // Its scoreboard stays, so nothing is left out.
                b.known.clear();
                return b;
            }
            Kind::Lobby => {
                let all = b.pairs.iter().map(|p| format!("{}: {}", p.0, p.1));
                b.known.extend(all);
                &[]
            }
            Kind::Wait => &["Players", "Mode", "Map", "Version"],
            Kind::BedWars => &["Kills", "Final Kills", "Beds Broken"],
            Kind::SkyWars => &["Players left", "Kills", "Kit", "Mode", "Map"],
            Kind::Duel => &["Time Left", "Mode", "Kills", "Goals", "Opponent"],
        };
        for line in &lines {
            if let Some((name, _)) = line.split_once(": ")
                && shown.contains(&name.trim())
            {
                b.known.insert((*line).into());
            }
        }
        b
    }
    pub fn pair(&self, name: &str) -> Option<&str> {
        { self.pairs.iter() }.find(|p| p.0 == name).map(|p| &*p.1)
    }
    /// What the player did so far, such as "4 kills, 1 bed".
    pub fn tally(&self) -> String {
        let mut all = Vec::new();
        for (name, one, more) in [
            ("Kills", "kill", "kills"),
            ("Final Kills", "final", "final"),
            ("Beds Broken", "bed", "beds"),
            ("Goals", "goal", "goals"),
        ] {
            if self.pair(name).is_some() {
                let n = self.count(name);
                all.push(format!("{n} {}", if n == 1 { one } else { more }));
            }
        }
        all.join(", ")
    }
    pub fn count(&self, name: &str) -> i32 {
        self.pair(name).map_or(0, whole)
    }
}

/// Such as "R Red: ✓ YOU", "G Green: 2" or "Y Yellow: ✗".
fn team(line: &str) -> Option<Team> {
    let (name, state) = line.split_once(':')?;
    let (letter, name) = name.split_once(' ')?;
    let (name, color) = *TEAMS.iter().find(|t| t.0 == name.trim())?;
    let state = state.trim();
    let bed = state.contains('✓') || state.contains('✔');
    (letter.chars().count() == 1).then(|| Team {
        name,
        color,
        bed,
        left: if bed { 0 } else { whole(state) },
        own: state.contains("YOU"),
    })
}
/// "Wren 20❤" of a line that has a picture in front, and "Wren, out" for "Wren DEAD".
fn foe(line: &str) -> String {
    let line = line.trim_start_matches(|c: char| !c.is_ascii_alphanumeric() && !"[_".contains(c));
    line.replace(" DEAD", ", out")
}
/// The time at the end, without its unit or zeros in front: 0:14 or 5s.
fn short(line: &str) -> String {
    let time = line.rsplit(' ').next().unwrap_or_default();
    match (time.contains(':'), seconds(time)) {
        (true, _) => time.trim_end_matches('s').into(),
        (false, Some(left)) => format!("{}:{:02}", left / 60, left % 60),
        _ => time.into(),
    }
}
