// SPDX-License-Identifier: GPL-3.0-only
#![no_std]

const REST: usize = 0;
const SECONDS: usize = 1;
const LEAST: usize = 2;
struct Combo {
    hits: i32,
    hurts: i32,
    when: i32,
    count: i32,
    begun: bool,
}

kestrel_sdk::plugin!(
    r##"{"id": "combo", "name": "Combo", "note": "Hits you landed in a row without being hit.", "words": "hits streak pvp", "group": "HUD", "reads": ["fight"], "settings": [
    {"id": "rest", "label": "Stay visible at 0", "kind": "toggle", "default": true},
    {"id": "seconds", "label": "Ends without a hit for", "kind": "slider", "default": 3.0, "min": 1, "max": 10, "step": 1, "unit": " s"},
    {"id": "least", "label": "Show it from", "kind": "slider", "default": 1.0, "min": 1, "max": 10, "step": 1, "unit": " hits"}
]}"##,
    Combo = Combo {
        hits: 0,
        hurts: 0,
        when: 0,
        count: 0,
        begun: false
    },
    |s, g, out| {
        let f = &g.fight;
        if f.hurts != s.hurts || g.always.now - s.when > g.num(SECONDS) as i32 * 1000 {
            s.count = 0;
        }
        if f.hits != s.hits && s.begun {
            s.count += (f.hits - s.hits).max(0);
            s.when = g.always.now;
        }
        (s.hits, s.hurts, s.begun) = (f.hits, f.hurts, true);
        if s.count >= g.num(LEAST) as i32 {
            out.row("Combo", s.count);
        } else if g.on(REST) {
            out.row("Combo", 0);
        }
    }
);
