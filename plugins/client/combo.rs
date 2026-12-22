// SPDX-License-Identifier: GPL-3.0-only
#![no_std]

const REST: usize = 0;
struct Combo {
    hits: i32,
    hurts: i32,
    when: i32,
    count: i32,
    begun: bool,
}

kestrel_sdk::plugin!(
    r##"{"id": "combo", "name": "Combo", "note": "Hits you landed in a row without being hit.", "group": "HUD", "reads": ["fight"], "settings": [
    {"id": "rest", "label": "Stay visible at 0", "kind": "toggle", "default": true}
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
        if f.hurts != s.hurts || g.always.now - s.when > 3000 {
            s.count = 0;
        }
        if f.hits != s.hits && s.begun {
            s.count += (f.hits - s.hits).max(0);
            s.when = g.always.now;
        }
        (s.hits, s.hurts, s.begun) = (f.hits, f.hurts, true);
        if s.count > 0 || g.on(REST) {
            out.row("Combo", s.count);
        }
    }
);
