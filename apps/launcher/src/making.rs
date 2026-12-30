//! Try a plugin while writing it. Every build is loaded as soon as it is there,
//! sees made-up values and shows its answer without the game.
use crate::{desk::Stop, library::Result};
use kestrel_interface::Value;
use kestrel_plugins::{
    About, Guest, Row, Shown,
    live::{Game, SETTINGS, Text},
};
use std::{
    collections::VecDeque,
    fs,
    path::{Path, PathBuf},
    time::{Instant, SystemTime},
};

/// What the ids of its values start with, where themes show them like settings.
pub const START: &str = "try.";
const SITUATIONS: [&str; 3] = ["Playing", "Fighting", "Server lost"];
const HEALTH: f64 = 20.;
const PING: f64 = 400.;
const LINES: usize = 12;

type Stamp = Option<(SystemTime, u64)>;

/// What `Stop` tells ends together with this.
pub struct Making {
    file: PathBuf,
    pub stop: Stop,
    /// The file when it was last looked at, and when it was last loaded.
    seen: Stamp,
    loaded: Stamp,
    /// The build that works, and when it came.
    guest: Option<(Guest, Instant)>,
    /// How many builds worked.
    pub builds: u32,
    problem: String,
    lines: VecDeque<String>,
    shown: Shown,
    /// How long an update takes, in milliseconds.
    cost: f64,
    start: Instant,
    health: f64,
    ping: f64,
    situation: usize,
}
impl Drop for Making {
    fn drop(&mut self) {
        self.stop
            .0
            .store(true, std::sync::atomic::Ordering::Relaxed);
    }
}

impl Making {
    pub fn new(file: &Path) -> Self {
        Self {
            file: file.into(),
            stop: Stop::default(),
            seen: None,
            loaded: None,
            guest: None,
            builds: 0,
            problem: String::new(),
            lines: VecDeque::new(),
            shown: Shown::default(),
            cost: 0.,
            start: Instant::now(),
            health: 5.,
            ping: 24.,
            situation: 0,
        }
    }
    fn note(&mut self, line: String) {
        if self.lines.front() != Some(&line) {
            self.lines.push_front(line);
            self.lines.truncate(LINES);
        }
    }
    /// The next build, once nothing writes to its file any more.
    pub fn next(&mut self) -> Option<Result<Vec<u8>>> {
        let about = fs::metadata(&self.file).ok();
        let now = about.and_then(|m| Some((m.modified().ok()?, m.len())));
        let still = std::mem::replace(&mut self.seen, now) == now;
        // A build deletes the file first. The last one keeps running meanwhile.
        if !still || now.is_none() || now == self.loaded {
            return None;
        }
        self.loaded = now;
        Some(kestrel_plugins::about::load(&self.file))
    }
    /// Use a build from now on, or say why that isn't possible.
    pub fn load(&mut self, made: Result<Guest>) {
        match made {
            Ok(guest) => {
                let a = &guest.about;
                let version = if a.version.is_empty() { "" } else { " " };
                self.note(format!("Loaded {}{version}{}", a.id, a.version));
                self.guest = Some((guest, Instant::now()));
                self.builds += 1;
                self.problem.clear();
            }
            Err(e) => {
                self.note(format!("Refused. {e}"));
                self.problem = e;
            }
        }
    }
    pub fn about(&self) -> Option<&About> {
        self.guest.as_ref().map(|g| &g.0.about)
    }

    fn game(&self, numbers: &[f32]) -> Game {
        let mut g = Game::default();
        for (to, n) in g.settings.iter_mut().zip(numbers.iter().take(SETTINGS)) {
            *to = *n;
        }
        let ms = self.start.elapsed().as_millis() as i32;
        g.always.now = ms;
        g.always.fps = 240;
        (g.always.memory, g.always.memory_most) = (900, 2048);
        (g.always.year, g.always.month, g.always.day) = (2026, 1, 1);
        g.always.hour = 12;
        // Whoever makes a screen wants to see its lines too.
        g.pressed.open = 1;
        g.player.health = self.health as f32;
        (g.player.health_most, g.player.hunger) = (20., 20);
        (g.player.saturation, g.player.air) = (5., 300);
        (g.player.y, g.player.ground) = (64., 1);
        (g.world.time, g.world.light) = (6000, 15);
        g.world.age = ms / 50;
        g.world.biome = Text::new("Plains");
        if SITUATIONS[self.situation] != "Server lost" {
            g.server.on = 1;
            g.server.ping = self.ping as i32;
            g.server.players = 12;
            g.server.address = Text::new("play.example.com");
        }
        if SITUATIONS[self.situation] == "Fighting" {
            // Two clicks and hits a second, and a hit back every second.
            (g.keys.attacks, g.fight.hits) = (ms / 500, ms / 500);
            (g.fight.hurts, g.fight.reach) = (ms / 1000, 2.9);
            (g.keys.forward, g.keys.sprint, g.player.sprinting) = (1, 1, 1);
            g.aim.player = 1;
        }
        g
    }
    /// One update with the values as they are.
    pub fn run(&mut self, numbers: &[f32]) {
        let game = self.game(numbers);
        let Some((guest, _)) = &mut self.guest else {
            return;
        };
        let start = Instant::now();
        let answer = guest.update(&game);
        let cost = start.elapsed().as_secs_f64() * 1e3;
        let ignored: Vec<_> = guest.ignored.iter().cloned().collect();
        for line in ignored {
            if !self.lines.contains(&line) {
                self.note(line);
            }
        }
        match answer {
            Ok(shown) => {
                self.cost += (cost - self.cost) * if self.cost == 0. { 1. } else { 0.1 };
                if shown != self.shown {
                    self.shown = shown;
                }
            }
            Err(e) => {
                self.note(format!("Stopped. {e}"));
                self.problem = e;
                (self.guest, self.shown) = (None, Shown::default());
            }
        }
    }

    /// The player changed one of its values.
    pub fn set(&mut self, id: &str, value: &Value) {
        let share = value.num().unwrap_or(0.).clamp(0., 1.);
        match id {
            "health" => self.health = (share * HEALTH).round(),
            "ping" => self.ping = (share * PING).round(),
            _ => {
                let at = SITUATIONS.iter().position(|s| **s == *value.text());
                self.situation = at.unwrap_or(self.situation);
            }
        }
    }
    pub fn typed(&mut self, id: &str, text: &str) {
        let number = text.trim().trim_end_matches("ms").trim().parse::<f64>();
        if let Ok(n) = number {
            let most = if id == "health" { HEALTH } else { PING };
            self.set(id, &(n / most).into());
        }
    }

    pub fn data(&self) -> Value {
        let slider = |id: &str, name: &str, n: f64, most: f64, unit: &str| {
            let text = format!("{n}{unit}");
            Value::map([
                ("id", format!("{START}{id}").as_str().into()),
                ("label", name.into()),
                ("note", "".into()),
                ("kind", "slider".into()),
                ("text", text.as_str().into()),
                ("at", (n / most).into()),
                ("step", (1. / most).into()),
            ])
        };
        let situation = Value::map([
            ("id", format!("{START}situation").as_str().into()),
            ("label", "Situation".into()),
            ("note", "".into()),
            ("kind", "choice".into()),
            ("text", SITUATIONS[self.situation].into()),
            ("choices", SITUATIONS.map(Value::from).into_iter().collect()),
        ]);
        let values = [
            slider("health", "Health", self.health, HEALTH, ""),
            slider("ping", "Ping", self.ping, PING, " ms"),
            situation,
        ];
        let guest = self.guest.as_ref();
        let ignored = guest.is_some_and(|g| !g.0.ignored.is_empty());
        let state = match (guest, &*self.problem) {
            (_, p) if !p.is_empty() => "bad",
            (None, _) => "waiting",
            _ if ignored => "odd",
            _ => "good",
        };
        let name = guest.map_or_else(|| file_name(&self.file), |g| g.0.about.name.clone());
        let since = guest.map_or(0, |g| g.1.elapsed().as_secs());
        let when = match since {
            0..2 => "just now".to_string(),
            2..60 => format!("{since} seconds ago"),
            _ => kestrel_store::own::ago("", since).trim().to_string(),
        };
        let memory = guest.map_or(0, |g| g.0.memory() / 1024);
        let place = |rows: &[Row], place: &str| {
            let one = |r| format!("{place}{}", said(r));
            rows.iter().map(one).collect::<Vec<_>>()
        };
        let shows = place(&self.shown.rows, "")
            .into_iter()
            .chain(place(&self.shown.widget, "Widget: "))
            .chain(place(&self.shown.screen, "Screen: "))
            .chain({ self.shown.changes.iter() }.map(|(k, v)| format!("Changes {k} to {v}")));
        Value::map([
            ("name", name.as_str().into()),
            ("file", file_name(&self.file).as_str().into()),
            ("state", state.into()),
            ("running", guest.is_some().into()),
            ("again", (self.builds > 1).into()),
            ("when", when.as_str().into()),
            ("problem", self.problem.as_str().into()),
            ("values", values.into_iter().collect()),
            ("shows", shows.map(|s| Value::from(&*s)).collect()),
            ("cost", format!("{:.2} ms", self.cost).as_str().into()),
            ("memory", format!("{memory} KB").as_str().into()),
            (
                "lines",
                self.lines.iter().map(|l| Value::from(&**l)).collect(),
            ),
        ])
    }
}
fn file_name(file: &Path) -> String {
    file.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}
/// A line of what a plugin shows, in words.
fn said(row: &Row) -> String {
    let both = |a: &str, b: &str| format!("{a} {b}").trim().to_string();
    match row {
        Row::Text {
            label, value, unit, ..
        } => both(label, &both(value, unit)),
        Row::Key { name, down, note } => {
            let held = if *down { "held" } else { "" };
            both(&both(name, held), note)
        }
        Row::Item {
            id, value, unit, ..
        } => both(&format!("Item {id}"), &both(value, unit)),
        Row::Effect { name, value, .. } => both(name, value),
        Row::Slot { id: 0, .. } => "An empty place".into(),
        Row::Slot { id, count, .. } => format!("{count} of item {id}"),
        Row::Mark { at, name, .. } => format!("{name} at {:.0}%", at * 100.),
        Row::Bars(all) => format!("{} bars", all.len()),
        Row::Button { name, .. } => format!("A button called {name}"),
        Row::Chart(name, all) => format!("{name}, {} bars", all.len()),
        Row::Tab { name, on } => format!("A page called {name}{}", if *on { ", open" } else { "" }),
        Row::Spot { name, on, .. } => {
            format!("A place called {name}{}", if *on { ", chosen" } else { "" })
        }
        Row::Cells { all, .. } => all.join(", "),
        Row::Check { name, on, .. } => format!("{name}, {}", if *on { "done" } else { "not done" }),
        Row::Field { hint, button } => format!("A text field that says {hint}, with {button}"),
        Row::Huge(text) | Row::Note(text) | Row::Nothing(text) => text.clone(),
    }
}
