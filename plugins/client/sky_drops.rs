// SPDX-License-Identifier: GPL-3.0-only
#![no_std]
use kestrel_sdk::live::{Drop, GOOD, Span, Wire};

const FIND: usize = 0;
const STAY: usize = 1;

struct Was {
    count: i32,
    /// With when they came.
    last: [(Drop, i32); 4],
}

kestrel_sdk::plugin!(
    r##"{"id": "sky_drops", "name": "Rare drops", "note": "The last rare drops you got.", "words": "hypixel skyblock sb rng meter pet drop magic find loot tracker", "versions": ["26.4.1"], "group": "SkyBlock", "colors": "Green is one of the luckiest, or a pet.", "reads": ["sky"], "settings": [
    {"id": "find", "label": "Magic find", "kind": "toggle", "default": false},
    {"id": "stay", "label": "Keep them", "note": "Otherwise each one leaves after 30 seconds", "kind": "toggle", "default": true}
]}"##,
    Was = Was {
        count: 0,
        last: [(<Drop as Wire>::EMPTY, 0); 4],
    },
    |was, g, out| {
        let s = &g.sky;
        if s.on == 0 {
            return;
        }
        let now = g.always.now;
        if s.drop.count != was.count {
            if s.drop.count > was.count {
                was.last.rotate_right(1);
                was.last[0] = (s.drop, now);
            }
            was.count = s.drop.count;
        }
        for (one, at) in was.last.iter().filter(|d| d.0.count > 0) {
            if !g.on(STAY) && now - at > 30_000 {
                continue;
            }
            let tint = (one.rare != 0).then_some(GOOD);
            let ago = Span((now - at) / 1000);
            if g.on(FIND) && one.find > 0 {
                out.row_in(tint, one.name.str(), format_args!("+{}", one.find));
            } else {
                out.row_in(tint, one.name.str(), ago);
            }
        }
    }
);
