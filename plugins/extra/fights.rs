// SPDX-License-Identifier: GPL-3.0-only
#![no_std]
use kestrel_sdk::live::{BAD, GOOD, Game, Out};
const STREAK: usize = 0;
/// How many lives it remembers.
const LIVES: usize = 12;
const TABS: [&str; 3] = ["Overview", "Lives", "Carried"];

#[derive(Clone, Copy)]
struct Life {
    hits: i32,
    hurts: i32,
}
struct Fights {
    /// The last one is going on.
    lives: [Life; LIVES],
    count: usize,
    deaths: i32,
    streak: i32,
    best: i32,
    /// The game's own counts when this last looked.
    seen: [i32; 2],
    alive: bool,
    tab: usize,
}
const NEW: Fights = Fights {
    lives: [Life { hits: 0, hurts: 0 }; LIVES],
    count: 1,
    deaths: 0,
    streak: 0,
    best: 0,
    seen: [-1; 2],
    alive: false,
    tab: 0,
};

fn total(s: &Fights, of: fn(&Life) -> i32) -> i32 {
    s.lives[..s.count].iter().map(of).sum()
}
fn lines(s: &Fights, g: &Game, out: &mut Out) {
    out.row("Hits", total(s, |l| l.hits));
    out.row_in(Some(BAD), "Deaths", s.deaths);
    if g.on(STREAK) {
        out.row_in(Some(GOOD), "Streak", s.streak);
    }
}

kestrel_sdk::plugin!(
    r##"{"id": "fights", "name": "Fights", "note": "Your hits in each life since you started playing.", "words": "pvp stats hits graph", "group": "HUD", "author": "Kestrel examples", "version": "1.0",
    "reads": ["fight", "player", "items"], "sizes": ["small", "wide"], "colors": "Good and bad news in the colors of the theme.",
    "screen": {"icon": "shield", "width": 780, "height": 520, "key": "open"}, "settings": [
    {"id": "streak", "label": "Show the streak", "note": "Hits you landed since you were last hit.", "kind": "toggle", "default": true},
    {"id": "open", "label": "Key for its screen", "kind": "key", "default": 22}
]}"##,
    Fights = NEW,
    |s, g, out| {
        let now = [g.fight.hits, g.fight.hurts];
        if s.seen[0] < 0 {
            s.seen = now;
        }
        let new = [now[0] - s.seen[0], now[1] - s.seen[1]].map(|n| n.max(0));
        s.seen = now;
        let life = &mut s.lives[s.count - 1];
        life.hits += new[0];
        life.hurts += new[1];
        s.streak = if new[1] > 0 { 0 } else { s.streak + new[0] };
        s.best = s.best.max(s.streak);
        let alive = g.player.health > 0.;
        if s.alive && !alive {
            s.deaths += 1;
            if s.count == LIVES {
                s.lives.rotate_left(1);
            } else {
                s.count += 1;
            }
            s.lives[s.count - 1] = Life { hits: 0, hurts: 0 };
        }
        s.alive = alive;
        if g.clicked("Start over") {
            *s = Fights { seen: now, alive, tab: s.tab, ..NEW };
        }
        if let Some(tab) = TABS.iter().position(|t| g.clicked(t)) {
            s.tab = tab;
        }

        lines(s, g, out);
        out.widget();
        lines(s, g, out);
        if !g.open() {
            return;
        }
        out.screen();
        for (i, name) in TABS.iter().enumerate() {
            out.tab(name, i == s.tab);
        }
        let lives = &s.lives[..s.count];
        let none = total(s, |l| l.hits + l.hurts) == 0 && s.deaths == 0;
        match s.tab {
            2 => g.items.slots.iter().for_each(|i| out.slot(i.id, i.kind, i.count)),
            _ if none => out.nothing("No fights yet. They show up here once you hit something."),
            1 => {
                out.head(&[&"Life", &"Hits", &"Taken", &"Result"]);
                for (i, l) in lives.iter().enumerate().rev() {
                    let good = l.hits >= l.hurts;
                    let tint = if good { GOOD } else { BAD };
                    let word = if good { "Ahead" } else { "Behind" };
                    let name = format_args!("Life {}", i + 1);
                    out.line(Some(tint), &[&name, &l.hits, &l.hurts, &word]);
                }
            }
            _ => {
                out.row("Hits", total(s, |l| l.hits));
                out.row("Taken", total(s, |l| l.hurts));
                out.row_in(Some(BAD), "Deaths", s.deaths);
                out.row_in(Some(GOOD), "Best streak", s.best);
                let most = lives.iter().map(|l| l.hits).max().unwrap_or(0).max(1);
                let high = |l: &Life| (l.hits as f32 / most as f32, l.hits >= l.hurts);
                out.chart("Hits in each life", lives.iter().map(high));
                out.note("Light bars are lives in which you hit more than you were hit.");
                out.careful_button("Start over", "Start over?", "Fights clears its numbers.");
            }
        }
    }
);
