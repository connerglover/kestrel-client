//! Counts the player's own fights with other players, on this computer only.
use crate::notes::Here;
use kestrel_interface::Value;
use kestrel_store::Kept;
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, path::Path, time::Instant};

const FILE: &str = "stats.json";
/// Hits further apart than this don't belong to one combo.
const COMBO: f64 = 3.;
/// Servers say who won more than once. Later results are the same match.
const AGAIN: f64 = 15.;

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Count {
    matches: u32,
    won: u32,
    lost: u32,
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
        self.hits += o.hits;
        self.swings += o.swings;
        self.struck += o.struck;
        self.reach += o.reach;
        self.combo = self.combo.max(o.combo);
    }
}
/// By day and then by where it was.
type Days = BTreeMap<String, BTreeMap<String, Count>>;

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
    ended: Option<f64>,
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

fn plural(n: u32, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

impl Stats {
    pub fn open(home: &Path) -> (Self, Option<String>) {
        let (kept, problem) = Kept::open(&home.join(FILE), "Your PvP stats");
        let stats = Self {
            kept,
            last: None,
            row: (0, 0.),
            run: Count::default(),
            ended: None,
            start: Instant::now(),
        };
        (stats, problem)
    }
    pub fn save(&mut self) -> Result<(), String> {
        self.kept.save()
    }
    pub fn clear(&mut self) {
        self.kept.value.clear();
        self.kept.changed = true;
    }
    /// Another world or server. A match there is a new one.
    pub fn moved(&mut self) {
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
        let now = self.start.elapsed().as_secs_f64();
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
        let won = result(title)?;
        let now = self.start.elapsed().as_secs_f64();
        if self.ended.is_some_and(|t| now - t < AGAIN) {
            return None;
        }
        self.ended = Some(now);
        let count = self.count(today, here);
        count.matches += 1;
        *(if won { &mut count.won } else { &mut count.lost }) += 1;
        let run = std::mem::take(&mut self.run);
        let how = if won { "won" } else { "lost" };
        Some(format!(
            "Match {how}. {}, longest combo {}",
            plural(run.hits, "hit", "hits"),
            run.combo
        ))
    }
    pub fn data(&self, today: [i32; 3]) -> Value {
        let today = day_number(today);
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
        Value::map([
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
        assert_eq!(said.unwrap(), "Match won. 4 hits, longest combo 3");
        assert_eq!(s.title("VICTORY", today, &here), None);
        s.moved();
        let said = s.title("Game over", [2026, 12, 20], &here);
        assert_eq!(said.unwrap(), "Match lost. 0 hits, longest combo 0");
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
        assert!(!s.data(today).field("any").truthy());
    }
}
