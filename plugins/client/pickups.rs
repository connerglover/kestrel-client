// SPDX-License-Identifier: GPL-3.0-only
#![no_std]
use kestrel_sdk::live::Slot;
const SECONDS: usize = 0;
const LOST: usize = 1;
/// How many changes show at once.
const LINES: usize = 6;

#[derive(Clone, Copy)]
struct Line {
    id: i32,
    kind: i32,
    by: i32,
    when: i32,
}
const NO: Line = Line {
    id: 0,
    kind: 0,
    by: 0,
    when: 0,
};
struct Was {
    slots: [Slot; 36],
    begun: bool,
    lines: [Line; LINES],
}
fn count(all: &[Slot], id: i32, kind: i32) -> i32 {
    let same = all.iter().filter(|s| s.id == id && s.kind == kind);
    same.map(|s| s.count).sum()
}

kestrel_sdk::plugin!(
    r##"{"id": "pickups", "name": "Picked up items", "note": "What came into your inventory and what left it.", "words": "loot item log collected", "group": "HUD", "reads": ["items"], "look": ["size", "back", "color", "shadow"], "settings": [
    {"id": "seconds", "label": "Show for", "kind": "slider", "default": 4.0, "min": 1, "max": 15, "step": 1, "unit": " s"},
    {"id": "lost", "label": "Also what you use up or drop", "kind": "toggle", "default": false}
]}"##,
    Was = Was {
        slots: [Slot {
            id: 0,
            kind: 0,
            count: 0
        }; 36],
        begun: false,
        lines: [NO; LINES],
    },
    |was, g, out| {
        let now = g.always.now;
        let slots = &g.items.slots;
        if *slots != was.slots {
            // An inventory that was empty or gets empty as a whole is another world or a death.
            let empty = |all: &[Slot]| all.iter().all(|s| s.id == 0);
            if was.begun && !empty(&was.slots) && !empty(slots) {
                for from in [&was.slots, slots] {
                    for (i, s) in from.iter().enumerate().filter(|s| s.1.id != 0) {
                        // Counting costs time, so the cheapest questions come first.
                        if from[..i].iter().any(|o| o.id == s.id && o.kind == s.kind) {
                            continue;
                        }
                        let had = count(&was.slots, s.id, s.kind);
                        let by = count(slots, s.id, s.kind) - had;
                        // The second round only adds what wasn't there before.
                        let again = core::ptr::eq(from, slots) && had != 0;
                        if by == 0 || again || by < 0 && !g.on(LOST) {
                            continue;
                        }
                        // Things that wear out change their kind with each use.
                        let same = |all: &[Slot]| all.iter().filter(|o| o.id == s.id).count();
                        if had == 0 && same(&was.slots) == same(slots) {
                            continue;
                        }
                        let line = was.lines.iter().position(|l| {
                            l.id == s.id && l.kind == s.kind && (l.by > 0) == (by > 0)
                                && now - l.when < g.num(SECONDS) as i32 * 1000
                        });
                        let by = line.map_or(0, |at| was.lines[at].by) + by;
                        let end = line.unwrap_or(LINES - 1);
                        was.lines.copy_within(..end, 1);
                        was.lines[0] = Line {
                            id: s.id,
                            kind: s.kind,
                            by,
                            when: now,
                        };
                    }
                }
            }
            (was.slots, was.begun) = (*slots, true);
        }
        for l in was.lines.iter().filter(|l| l.by != 0) {
            if now - l.when < g.num(SECONDS) as i32 * 1000 {
                let sign = if l.by > 0 { "+" } else { "" };
                out.item(l.id, l.kind, 1., format_args!("{sign}{}", l.by));
            }
        }
    }
);
