// SPDX-License-Identifier: GPL-3.0-only
#![no_std]
use kestrel_sdk::live::{Earned, Fixed, GOOD, Short};

const DONE: usize = 0;
const POWDER: usize = 1;
const GAINED: usize = 2;

kestrel_sdk::plugin!(
    r##"{"id": "sky_tasks", "name": "Commissions and powder", "note": "Your commissions in the mines and how far they are.", "words": "hypixel skyblock sb commission dwarven mines crystal hollows glacite mithril gemstone hotm", "versions": ["26.4.1"], "group": "SkyBlock", "colors": "Green is done.", "unit": "%", "reads": ["sky"], "settings": [
    {"id": "done", "label": "Hide finished ones", "kind": "toggle", "default": false},
    {"id": "powder", "label": "Powder", "kind": "toggle", "default": true},
    {"id": "gained", "label": "Powder since you joined", "kind": "toggle", "default": false}
]}"##,
    [Earned; 3] = [const { Earned::new() }; 3],
    |earned, g, out| {
        let s = &g.sky;
        if s.on == 0 {
            return;
        }
        let now = g.always.now;
        for one in s.tasks.iter().filter(|t| !t.name.str().is_empty()) {
            if one.part < 1. {
                let part = Fixed(f64::from(one.part) * 100., 1);
                out.measure(None, one.name.str(), part, "%");
            } else if !g.on(DONE) {
                out.row_in(Some(GOOD), one.name.str(), "Done");
            }
        }
        let names = ["Mithril", "Gemstone", "Glacite"];
        for ((name, count), earned) in names.iter().zip(s.powders).zip(earned) {
            if count == 0 {
                continue;
            }
            earned.see(count.into(), now);
            if g.on(POWDER) {
                out.row(name, Short(count.into()));
            }
            if g.on(GAINED) && earned.sum > 0. {
                out.row_in(Some(GOOD), "Gained", Short(earned.sum));
            }
        }
    }
);
