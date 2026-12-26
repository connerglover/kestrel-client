// SPDX-License-Identifier: GPL-3.0-only
#![no_std]
use kestrel_sdk::live::Fixed;
const SECONDS: usize = 0;
const REST: usize = 1;

kestrel_sdk::plugin!(
    r##"{"id": "reach", "name": "Reach", "note": "How far away your last hit landed.", "words": "distance range hit", "group": "HUD", "unit": "blocks", "reads": ["fight"], "settings": [
    {"id": "seconds", "label": "Show a hit for", "kind": "slider", "default": 3.0, "min": 1, "max": 10, "step": 1, "unit": " s"},
    {"id": "rest", "label": "Stay visible between hits", "kind": "toggle", "default": true}
]}"##,
    (i32, i32) = (-1, 0),
    |s, g, out| {
        // Hits from before it was turned on don't count.
        if g.fight.hits != s.0 && s.0 >= 0 {
            s.1 = g.always.now;
        }
        s.0 = g.fight.hits;
        if s.1 != 0 && g.always.now - s.1 < g.num(SECONDS) as i32 * 1000 {
            out.measure(None, "Reach", Fixed(g.fight.reach.into(), 2), "blocks");
        } else if g.on(REST) {
            out.measure(None, "Reach", "0.00", "blocks");
        }
    }
);
