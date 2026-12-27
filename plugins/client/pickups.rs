// SPDX-License-Identifier: GPL-3.0-only
#![no_std]
use kestrel_sdk::live::Slot;
const SECONDS: usize = 0;
const LOST: usize = 1;
// Kestrel itself reads the settings 2 and 3 and adds the names, which plugins don't get.
const POINTS: usize = 4;
const MOST: usize = 5;
/// How many changes it remembers, with those that wait for a place.
const LINES: usize = 24;
/// The bottle o' enchanting stands for experience.
const BOTTLE: i32 = 384;

#[derive(Clone, Copy)]
struct Line {
    id: i32,
    kind: i32,
    by: i32,
    points: bool,
    /// When it began to show, or nothing while it waits.
    when: Option<i32>,
}
const NO: Line = Line {
    id: 0,
    kind: 0,
    by: 0,
    points: false,
    when: None,
};
struct Was {
    slots: [Slot; 36],
    points: i32,
    begun: bool,
    /// The oldest first.
    lines: [Line; LINES],
    used: usize,
}
impl Was {
    /// Add to the line about the same thing, or begin one.
    fn add(&mut self, new: Line, now: i32) {
        let all = &mut self.lines[..self.used];
        let same = all.iter_mut().find(|l| {
            (l.id, l.kind, l.points) == (new.id, new.kind, new.points)
                && (l.by > 0) == (new.by > 0)
        });
        if let Some(line) = same {
            line.by += new.by;
            line.when = line.when.map(|_| now);
        } else if self.used < LINES {
            self.lines[self.used] = new;
            self.used += 1;
        }
    }
}
fn count(all: &[Slot], id: i32, kind: i32) -> i32 {
    let same = all.iter().filter(|s| s.id == id && s.kind == kind);
    same.map(|s| s.count).sum()
}

kestrel_sdk::plugin!(
    r##"{"id": "pickups", "name": "Picked up items", "note": "What came into your inventory and what left it.", "words": "loot item log collected experience xp orbs notifications", "group": "HUD", "reads": ["items"], "look": ["size", "back", "color", "shadow"], "settings": [
    {"id": "seconds", "label": "Show for", "kind": "slider", "default": 4.0, "min": 1, "max": 15, "step": 1, "unit": " s"},
    {"id": "lost", "label": "Also what you use up or drop", "kind": "toggle", "default": false},
    {"id": "name", "label": "Names", "kind": "toggle", "default": true},
    {"id": "rare", "label": "Rare and enchanted items in their color", "kind": "toggle", "default": true},
    {"id": "points", "label": "Experience", "kind": "toggle", "default": true},
    {"id": "most", "label": "Lines at once", "note": "The others wait until one goes.", "kind": "slider", "default": 6.0, "min": 1, "max": 12, "step": 1},
    {"id": "mirror", "label": "Pictures on the right", "kind": "toggle", "default": false}
]}"##,
    Was = Was {
        slots: [Slot {
            id: 0,
            kind: 0,
            count: 0
        }; 36],
        points: 0,
        begun: false,
        lines: [NO; LINES],
        used: 0,
    },
    |was, g, out| {
        let now = g.always.now;
        let slots = &g.items.slots;
        // Whatever showed long enough goes first, so that something new begins a line of its own.
        let mut kept = 0;
        for i in 0..was.used {
            let line = was.lines[i];
            if line.when.is_none_or(|w| now - w < g.num(SECONDS) as i32 * 1000) {
                was.lines[kept] = line;
                kept += 1;
            }
        }
        was.used = kept;
        if *slots != was.slots {
            // An inventory that was empty or gets empty as a whole is another world or a death.
            let empty = |all: &[Slot]| all.iter().all(|s| s.id == 0);
            if was.begun && !empty(&was.slots) && !empty(slots) {
                let old = was.slots;
                for from in [&old, slots] {
                    for (i, s) in from.iter().enumerate().filter(|s| s.1.id != 0) {
                        // Counting costs time, so the cheapest questions come first.
                        if from[..i].iter().any(|o| o.id == s.id && o.kind == s.kind) {
                            continue;
                        }
                        let had = count(&old, s.id, s.kind);
                        let by = count(slots, s.id, s.kind) - had;
                        // The second round only adds what wasn't there before.
                        let again = core::ptr::eq(from, slots) && had != 0;
                        if by == 0 || again || by < 0 && !g.on(LOST) {
                            continue;
                        }
                        // Things that wear out change their kind with each use.
                        let same = |all: &[Slot]| all.iter().filter(|o| o.id == s.id).count();
                        if had == 0 && same(&old) == same(slots) {
                            continue;
                        }
                        let (id, kind) = (s.id, s.kind);
                        was.add(Line { id, kind, by, ..NO }, now);
                    }
                }
            }
            was.slots = *slots;
        }
        let by = g.got.points - was.points;
        if was.begun && by > 0 && g.on(POINTS) {
            let (id, points) = (BOTTLE, true);
            was.add(Line { id, by, points, ..NO }, now);
        }
        (was.points, was.begun) = (g.got.points, true);
        let shown = was.used.min(g.num(MOST) as usize);
        for l in was.lines[..shown].iter_mut().rev() {
            l.when.get_or_insert(now);
            let sign = if l.by > 0 { "+" } else { "" };
            let by = format_args!("{sign}{}", l.by);
            let unit = if l.points { "XP" } else { "" };
            out.item_measure(l.id, l.kind, 1., by, unit);
        }
    }
);
