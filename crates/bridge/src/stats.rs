//! Counts the player's own fights with other players, on this computer only.
use crate::notes::Here;
use kestrel_interface::Value;
use kestrel_store::Kept;
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, path::Path, time::Instant};

const FILE: &str = "stats.json";
const MATCHES: &str = "matches.json";
/// Older matches are forgotten. The totals of each day stay.
const MOST: usize = 500;
/// How many the menu lists.
const LISTED: usize = 12;
/// Hits further apart than this don't belong to one combo.
const COMBO: f64 = 3.;
/// Servers say who won more than once. Later results are the same match.
const AGAIN: f64 = 15.;
/// A server that offers the next match said how this one went, for good.
const SURE: f64 = 30. * 60.;
/// The same death can show in a title, a message and the player's health.
const DEATH: f64 = 5.;

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Count {
    matches: u32,
    won: u32,
    lost: u32,
    kills: u32,
    hits: u32,
    /// Swings near another player, and those that reached one.
    swings: u32,
    struck: u32,
    /// All reaches added up, in blocks.
    reach: f64,
    combo: u32,
}
impl Count {
    fn add(&mut self, o: &Self) {
        self.matches += o.matches;
        self.won += o.won;
        self.lost += o.lost;
        self.kills += o.kills;
        self.hits += o.hits;
        self.swings += o.swings;
        self.struck += o.struck;
        self.reach += o.reach;
        self.combo = self.combo.max(o.combo);
    }
}
/// By day and then by where it was.
type Days = BTreeMap<String, BTreeMap<String, Count>>;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Match {
    day: String,
    place: String,
    /// What the scoreboard called it, such as Skywars.
    game: String,
    won: bool,
    kills: u32,
    hits: u32,
    combo: u32,
    seconds: u32,
}
struct Ended {
    until: f64,
    won: bool,
    /// Only the player is out so far, and their team can still win.
    open: bool,
}

/// What the game counted since it started.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Seen {
    pub hits: i32,
    pub swings: i32,
    pub struck: i32,
    pub hurts: i32,
    pub reach: f32,
}

pub struct Stats {
    kept: Kept<Days>,
    last: Option<Seen>,
    /// Hits in a row now, and when the last one was.
    row: (u32, f64),
    /// Since this match began.
    run: Count,
    /// When this match began.
    began: f64,
    ended: Option<Ended>,
    died: f64,
    game: String,
    matches: Kept<Vec<Match>>,
    /// Moments for the replay that is being recorded.
    pub moments: Vec<&'static str>,
    start: Instant,
}

/// Days since the year 0, to tell how long ago something was.
pub fn day_number([y, m, d]: [i32; 3]) -> i32 {
    let y = if m <= 2 { y - 1 } else { y };
    let months = (m + 9) % 12;
    y * 365 + y.div_euclid(4) - y.div_euclid(100) + y.div_euclid(400) + (153 * months + 2) / 5 + d
}
/// Reads a date such as 2026-12-23 at the start of a text.
pub fn date(text: &str) -> Option<[i32; 3]> {
    let mut parts = text.get(..10)?.split('-').map(|p| p.parse().ok());
    let all = [parts.next()??, parts.next()??, parts.next()??];
    ((1..=12).contains(&all[1]) && (1..=31).contains(&all[2])).then_some(all)
}
/// 0 is Monday.
pub fn weekday(day: i32) -> i32 {
    // The first of March in the year 0 was a Wednesday.
    (day + 1).rem_euclid(7)
}

/// Whether a title says that the player won or lost.
fn result(title: &str) -> Option<bool> {
    let words = title.split(|c: char| !c.is_alphabetic());
    let words: Vec<_> = { words.filter(|w| !w.is_empty()) }
        .map(str::to_lowercase)
        .collect();
    let says = |all: &[&str]| all.contains(&&*words.join(" "));
    if says(&["victory", "you win", "you won", "your team won", "winner"]) {
        Some(true)
    } else if says(&[
        "defeat",
        "game over",
        "you lose",
        "you lost",
        "your team lost",
        "defeated",
    ]) {
        Some(false)
    } else {
        None
    }
}

/// Whether a server's message says that the player defeated someone, such as
/// "Alex was thrown into the void by Robin."
fn kill(text: &str, me: &str) -> bool {
    let line = text.trim();
    let mut words = line.split(|c: char| !(c.is_alphanumeric() || c == '_'));
    let Some(first) = words.find(|w| !w.is_empty()) else {
        return false;
    };
    // Of parties and guilds, and not of a fight.
    let social = |w: &str| {
        let all = [
            "party", "guild", "invited", "kicked", "promoted", "demoted", "muted", "removed",
            "banned",
        ];
        all.iter().any(|s| w.eq_ignore_ascii_case(s))
    };
    if me.is_empty() || first.eq_ignore_ascii_case(me) || words.any(social) || social(first) {
        return false;
    }
    // Hypixel counts some of them: "Alex was Robin's final #1,234."
    if line.contains(&format!(" was {me}'s final #")) {
        return true;
    }
    let victim = line.contains(" victim #");
    [
        " by ",
        " while escaping ",
        " to escape ",
        " combat to ",
        " to the edge with ",
        " of ",
    ]
    .iter()
    .filter(|with| **with != " of " || victim)
    .any(|with| {
        let Some((_, end)) = line.rsplit_once(with) else {
            return false;
        };
        let rest = end.strip_prefix(me);
        rest.is_some_and(|r| {
            let r = r.trim_end_matches(['.', '!']);
            r.is_empty() || r.starts_with(" using ") || r.to_uppercase().ends_with("FINAL KILL")
        })
    })
}
/// Such as Skywars for SKYWARS. Nothing for an address or anything else that is no name.
fn game(title: &str) -> String {
    let title = title.trim();
    let fine = |c: char| c.is_alphabetic() || c == ' ';
    if title.is_empty() || title.chars().count() > 24 || !title.chars().all(fine) {
        return String::new();
    }
    let word = |w: &str| {
        let mut all = w.chars();
        let first = all.next().into_iter().flat_map(char::to_uppercase);
        first.collect::<String>() + &all.as_str().to_lowercase()
    };
    let words: Vec<_> = title.split_whitespace().map(word).collect();
    words.join(" ")
}
fn long(seconds: u32) -> String {
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

fn plural(n: u32, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

/// From 2026-12-29 to 2026-12-30 a mistake wrote down fights with billions of hits. What they
/// really were is lost, so only the matches and kills of those days stay.
fn repair(kept: &mut Kept<Days>, matches: &mut Kept<Vec<Match>>) {
    const MOST: u32 = 100_000;
    for c in kept.value.values_mut().flat_map(BTreeMap::values_mut) {
        let much = [c.hits, c.swings, c.struck, c.combo]
            .iter()
            .any(|n| *n > MOST);
        let far = !c.reach.is_finite() || c.reach > 100. * f64::from(MOST);
        if much || far || c.swings == 0 && c.combo > 100 {
            (c.hits, c.swings, c.struck, c.reach, c.combo) = (0, 0, 0, 0., 0);
            kept.changed = true;
        }
    }
    for m in &mut matches.value {
        if m.hits > MOST || m.combo > MOST {
            (m.hits, m.combo) = (0, 0);
            matches.changed = true;
        }
    }
}

impl Stats {
    pub fn open(home: &Path) -> (Self, Option<String>) {
        let (mut kept, problem) = Kept::open(&home.join(FILE), "Your PvP stats");
        let (mut matches, other) = Kept::open(&home.join(MATCHES), "Your matches");
        repair(&mut kept, &mut matches);
        let problem = problem.or(other);
        let stats = Self {
            kept,
            matches,
            last: None,
            row: (0, 0.),
            run: Count::default(),
            began: 0.,
            ended: None,
            died: -DEATH,
            game: String::new(),
            moments: Vec::new(),
            start: Instant::now(),
        };
        (stats, problem)
    }
    pub fn save(&mut self) -> Result<(), String> {
        self.kept.save()?;
        self.matches.save()
    }
    pub fn clear(&mut self) {
        self.kept.value.clear();
        self.kept.changed = true;
        self.matches.value.clear();
        self.matches.changed = true;
    }
    fn now(&self) -> f64 {
        self.start.elapsed().as_secs_f64()
    }
    /// What the scoreboard is called.
    pub fn plays(&mut self, title: &str) {
        self.game = game(title);
    }
    /// Another world or server, or a match that begins. What comes is a new one.
    pub fn moved(&mut self) {
        self.began = self.now();
        self.run = Count::default();
        self.row = (0, 0.);
        self.ended = None;
    }
    fn count(&mut self, today: [i32; 3], here: &Here) -> &mut Count {
        self.kept.changed = true;
        let [y, m, d] = today;
        let day = self.kept.value.entry(format!("{y:04}-{m:02}-{d:02}"));
        let place = if here.server.is_some() {
            &here.name
        } else {
            "Your own worlds"
        };
        day.or_default().entry(place.into()).or_default()
    }
    pub fn see(&mut self, seen: Seen, today: [i32; 3], here: &Here) {
        let now = self.now();
        let Some(last) = self.last.replace(seen) else {
            return;
        };
        if last == seen {
            return;
        }
        let new = |a: i32, b: i32| u32::try_from(a - b).unwrap_or(0);
        let mut add = Count {
            hits: new(seen.hits, last.hits),
            swings: new(seen.swings, last.swings),
            struck: new(seen.struck, last.struck),
            reach: f64::from(seen.reach - last.reach).max(0.),
            ..Default::default()
        };
        if seen.hurts != last.hurts || now - self.row.1 > COMBO {
            self.row.0 = 0;
        }
        if add.hits > 0 {
            self.row = (self.row.0 + add.hits, now);
            add.combo = self.row.0;
        }
        if add != Count::default() {
            self.run.add(&add);
            self.count(today, here).add(&add);
        }
    }
    /// The server showed a title. Answers with the totals when a match is over.
    pub fn title(&mut self, title: &str, today: [i32; 3], here: &Here) -> Option<String> {
        if title.to_lowercase().contains("you died") {
            self.died();
        }
        self.over(result(title)?, false, today, here)
    }
    /// The player died.
    pub fn died(&mut self) {
        let now = self.now();
        if now - self.died > DEATH {
            self.moments.push("death");
        }
        self.died = now;
    }
    /// A message that no player wrote.
    pub fn hear(&mut self, text: &str, me: &str, today: [i32; 3], here: &Here) -> Option<String> {
        let low = text.to_lowercase();
        let out = text
            .lines()
            .any(|l| l.trim() == "You have been eliminated!");
        if out || low.contains("want to play again") {
            let died = out || low.contains("you died");
            if died {
                self.died();
            }
            if died || low.contains("you won") {
                return self.over(!died, true, today, here);
            }
        }
        if text.lines().any(|line| kill(line, me)) {
            self.run.kills += 1;
            self.count(today, here).kills += 1;
        }
        None
    }
    /// `sure` is a server that offers the next match.
    fn over(&mut self, won: bool, sure: bool, today: [i32; 3], here: &Here) -> Option<String> {
        let now = self.now();
        let until = now + if sure { SURE } else { AGAIN };
        if let Some(e) = self.ended.as_mut().filter(|e| now < e.until) {
            e.until = e.until.max(until);
            if !(won && e.open) {
                return None;
            }
            // The player was out, and then their team won.
            (e.won, e.open) = (true, false);
            let count = self.count(today, here);
            count.lost = count.lost.saturating_sub(1);
            count.won += 1;
            if let Some(last) = self.matches.value.last_mut() {
                last.won = true;
                self.matches.changed = true;
                self.moments.push("won");
            }
        } else {
            let open = sure && !won;
            self.ended = Some(Ended { until, won, open });
            let count = self.count(today, here);
            count.matches += 1;
            *(if won { &mut count.won } else { &mut count.lost }) += 1;
            let run = std::mem::take(&mut self.run);
            let [y, m, d] = today;
            self.matches.value.push(Match {
                day: format!("{y:04}-{m:02}-{d:02}"),
                place: here.name.clone(),
                game: self.game.clone(),
                won,
                kills: run.kills,
                hits: run.hits,
                combo: run.combo,
                seconds: (now - self.began) as u32,
            });
            let more = self.matches.value.len().saturating_sub(MOST);
            self.matches.value.drain(..more);
            self.matches.changed = true;
            self.moments.push(if won { "won" } else { "lost" });
        }
        let m = self.matches.value.last()?;
        let row = self.row().0;
        let row = match row {
            2.. => format!(". {row} wins in a row"),
            _ => String::new(),
        };
        Some(format!(
            "Match {} after {}. {}, {}, longest combo {}{row}",
            if m.won { "won" } else { "lost" },
            long(m.seconds),
            plural(m.kills, "kill", "kills"),
            plural(m.hits, "hit", "hits"),
            m.combo
        ))
    }
    /// Wins in a row, now and at best.
    fn row(&self) -> (u32, u32) {
        let mut row = (0, 0);
        for m in &self.matches.value {
            row.0 = if m.won { row.0 + 1 } else { 0 };
            row.1 = row.1.max(row.0);
        }
        row
    }
    pub fn data(&self, date_now: [i32; 3]) -> Value {
        let today = day_number(date_now);
        let days = self.kept.value.iter();
        let days: Vec<_> = days
            .filter_map(|(d, all)| Some((day_number(date(d)?), all)))
            .collect();
        let span = |from: i32| {
            let (mut whole, mut places) = (Count::default(), BTreeMap::<&str, Count>::new());
            for (_, all) in days.iter().filter(|d| d.0 >= from) {
                for (place, count) in *all {
                    whole.add(count);
                    places.entry(place).or_default().add(count);
                }
            }
            let mut places: Vec<_> = places.into_iter().collect();
            places.sort_by_key(|p| std::cmp::Reverse((p.1.matches, p.1.hits)));
            let n = |n: u32| Value::from(f64::from(n));
            let servers = places.into_iter().map(|(name, c)| {
                Value::map([
                    ("name", name.into()),
                    ("matches", n(c.matches)),
                    ("won", n(c.won)),
                    ("hits", n(c.hits)),
                ])
            });
            let or_none = |some: bool, text: String| {
                let text = if some { text } else { "None yet".into() };
                Value::from(text.as_str())
            };
            let share = 100. * f64::from(whole.struck) / f64::from(whole.swings.max(1));
            let reach = whole.reach / f64::from(whole.hits.max(1));
            Value::map([
                ("any", (whole != Count::default()).into()),
                ("hits", n(whole.hits)),
                ("kills", n(whole.kills)),
                (
                    "swings",
                    or_none(whole.swings > 0, format!("{:.0}%", share.min(100.))),
                ),
                ("reach", or_none(whole.hits > 0, format!("{reach:.2}"))),
                ("combo", n(whole.combo)),
                (
                    "record",
                    or_none(
                        whole.matches > 0,
                        format!("{} to {}", whole.won, whole.lost),
                    ),
                ),
                ("servers", servers.collect()),
            ])
        };
        let matches = self.matches.value.iter().rev().take(LISTED).map(|m| {
            let game = if m.game.is_empty() { &m.place } else { &m.game };
            let day = crate::shots::when(&m.day, date_now);
            let day = match &*day {
                "Today" | "Yesterday" => day.to_lowercase(),
                _ => day,
            };
            let how = if m.won { "won" } else { "lost" };
            Value::map([
                ("game", game.as_str().into()),
                ("day", format!("{how} {day}").as_str().into()),
                ("kills", f64::from(m.kills).into()),
                ("hits", f64::from(m.hits).into()),
                ("time", long(m.seconds).as_str().into()),
            ])
        });
        let row = self.row();
        Value::map([
            ("row", f64::from(row.0).into()),
            ("best", f64::from(row.1).into()),
            ("matches", matches.collect()),
            ("any", (!days.is_empty()).into()),
            ("today", span(today)),
            ("week", span(today - weekday(today))),
            ("all", span(i32::MIN)),
        ])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn days_and_results_are_understood() {
        // The 23rd of December 2026 is a Wednesday and the 1st of March 2024 was a Friday.
        assert_eq!(weekday(day_number([2026, 12, 23])), 2);
        assert_eq!(weekday(day_number([2024, 3, 1])), 4);
        let apart = |a, b| day_number(a) - day_number(b);
        assert_eq!(apart([2027, 1, 1], [2026, 12, 31]), 1);
        assert_eq!(apart([2024, 3, 1], [2024, 2, 28]), 2);
        assert_eq!(date("2026-12-22_14.02.11.png"), Some([2026, 12, 22]));
        assert_eq!(date("holiday.png"), None);
        assert_eq!(result("VICTORY!"), Some(true));
        assert_eq!(result("- Game Over -"), Some(false));
        assert_eq!(result("Victory Road"), None);
    }

    #[test]
    fn hits_combos_and_matches_add_up() {
        let dir = tempfile::tempdir().unwrap();
        let (mut s, _) = Stats::open(dir.path());
        let here = Here {
            key: "server/summit.example".into(),
            name: "Summit".into(),
            server: Some("summit.example".into()),
        };
        let today = [2026, 12, 23];
        let mut seen = Seen {
            hits: 40,
            ..Default::default()
        };
        // What was there at first is from before.
        s.see(seen, today, &here);
        for _ in 0..3 {
            seen.hits += 1;
            seen.struck += 1;
            seen.swings += 2;
            seen.reach += 2.5;
            s.see(seen, today, &here);
        }
        seen.hurts += 1;
        s.see(seen, today, &here);
        seen.hits += 1;
        seen.reach += 3.5;
        s.see(seen, today, &here);
        let said = s.title("Victory!", today, &here);
        let won = "Match won after 0:00. 0 kills, 4 hits, longest combo 3";
        assert_eq!(said.unwrap(), won);
        assert_eq!(s.title("VICTORY", today, &here), None);
        s.moved();
        let said = s.title("Game over", [2026, 12, 20], &here);
        let lost = "Match lost after 0:00. 0 kills, 0 hits, longest combo 0";
        assert_eq!(said.unwrap(), lost);
        s.save().unwrap();

        let (mut s, _) = Stats::open(dir.path());
        let data = s.data(today);
        let get = |span: &str, what: &str| data.field(span).field(what).text().to_string();
        assert_eq!(get("today", "hits"), "4");
        assert_eq!(get("today", "swings"), "50%");
        assert_eq!(get("today", "reach"), "2.75");
        // Sunday was last week.
        assert_eq!(get("week", "record"), "1 to 0");
        assert_eq!(get("all", "record"), "1 to 1");
        let summit = &data.field("all").field("servers").list()[0].clone();
        assert_eq!(&*summit.field("matches").text(), "2");
        s.clear();
        let data = s.data(today);
        assert!(!data.field("any").truthy() && data.field("matches").list().is_empty());
    }

    #[test]
    fn kills_are_told_from_other_messages() {
        let by_me = [
            "Alex was killed by Robin.",
            "Alex was thrown into the void by Robin.",
            "Alex was shot by Robin using [Bow]",
            "Alex fell to their death while escaping Robin.",
            "Alex was knocked into the void by Robin. FINAL KILL!",
            "Alex became victim #31,738 of Robin.",
            "Alex was void victim #6,398 of Robin.",
            "Alex was Robin's final #22,707. FINAL KILL!",
            "Alex fought to the edge with Robin.",
            "Alex died in close combat to Robin.",
        ];
        assert!(by_me.iter().all(|t| kill(t, "Robin")));
        let not = [
            "Robin was killed by Alex.",
            "Alex was killed by Robin2.",
            "Alex was invited to the party by Robin.",
            "The party was disbanded by Robin",
            "Alex joined the game",
            "Alex is a friend of Robin.",
            "",
        ];
        assert!(not.iter().all(|t| !kill(t, "Robin")));
        assert!(!kill("Alex was killed by .", ""));
        assert_eq!(game("SKYWARS"), "Skywars");
        assert_eq!(game("BED WARS"), "Bed Wars");
        assert_eq!(game("play.example.net"), "");
    }

    #[test]
    fn impossible_fights_are_forgotten() {
        let dir = tempfile::tempdir().unwrap();
        let write = |name: &str, text: &str| std::fs::write(dir.path().join(name), text).unwrap();
        write(
            FILE,
            r#"{"2026-12-28": {"A": {"matches": 5, "hits": 8, "swings": 147, "combo": 4}},
            "2026-12-30": {"A": {"matches": 20, "won": 2, "kills": 12, "hits": 3986552918, "reach": 4.4e32}}}"#,
        );
        write(
            MATCHES,
            r#"[{"won": true, "kills": 1, "hits": 1935447182, "combo": 1801680194}]"#,
        );
        let (s, problem) = Stats::open(dir.path());
        assert_eq!(problem, None);
        let (good, bad) = (
            s.kept.value["2026-12-28"]["A"],
            s.kept.value["2026-12-30"]["A"],
        );
        assert_eq!((good.hits, good.combo), (8, 4));
        assert_eq!((bad.matches, bad.won, bad.kills), (20, 2, 12));
        assert_eq!((bad.hits, bad.reach), (0, 0.));
        assert_eq!((s.matches.value[0].kills, s.matches.value[0].hits), (1, 0));
    }

    #[test]
    fn a_match_on_a_network_counts_once() {
        let dir = tempfile::tempdir().unwrap();
        let (mut s, _) = Stats::open(dir.path());
        let here = Here {
            key: "server/summit.example".into(),
            name: "Summit".into(),
            server: Some("summit.example".into()),
        };
        let today = [2026, 12, 27];
        let hear = |s: &mut Stats, t: &str| s.hear(t, "Robin", today, &here);
        s.plays("SKYWARS");
        assert_eq!(hear(&mut s, "Alex was killed by Robin."), None);
        assert_eq!(
            s.title("VICTORY!", today, &here).unwrap().get(..9),
            Some("Match won")
        );
        assert_eq!(
            hear(&mut s, "You won! Want to play again? Click here!"),
            None
        );
        assert_eq!(s.title("GAME OVER!", today, &here), None);
        s.moved();
        // Out first, and the end of the match isn't another defeat.
        assert_eq!(s.title("YOU DIED!", today, &here), None);
        let said = hear(&mut s, "You died! Want to play again? Click here!");
        assert!(said.unwrap().starts_with("Match lost"));
        assert_eq!(s.title("GAME OVER!", today, &here), None);
        assert_eq!(s.moments, ["won", "death", "lost"]);
        s.moved();
        // Out first, but the team won.
        hear(&mut s, "You died! Want to play again? Click here!");
        let said = s.title("VICTORY!", today, &here).unwrap();
        assert!(said.starts_with("Match won"));
        assert_eq!(s.title("VICTORY!", today, &here), None);
        s.save().unwrap();
        let (s, _) = Stats::open(dir.path());
        let data = s.data(today);
        assert_eq!(&*data.field("today").field("record").text(), "2 to 1");
        assert_eq!(&*data.field("today").field("kills").text(), "1");
        assert_eq!((s.row(), data.field("matches").list().len()), ((1, 1), 3));
        let first = data.field("matches").list()[2].clone();
        assert_eq!(&*first.field("game").text(), "Skywars");
        assert_eq!(&*first.field("day").text(), "won today");
    }
}
