// SPDX-License-Identifier: GPL-3.0-only
#![no_std]
use kestrel_sdk::live::{Short, Span, grade};

const FUEL: usize = 0;
const RIFT: usize = 1;

kestrel_sdk::plugin!(
    r##"{"id": "sky_supplies", "name": "Drill fuel and Rift time", "note": "What is left in your drill, and your time in the Rift.", "words": "hypixel skyblock sb drill fuel rift timer", "versions": ["26.4.1"], "group": "SkyBlock", "colors": "Yellow and red mean that little is left.", "reads": ["sky"], "settings": [
    {"id": "fuel", "label": "Drill fuel", "kind": "toggle", "default": true},
    {"id": "rift", "label": "Rift time", "kind": "toggle", "default": true}
]}"##,
    () = (),
    |_, g, out| {
        let s = &g.sky;
        if s.on == 0 {
            return;
        }
        if g.on(FUEL) && s.fuel_most > 0 {
            let part = i64::from(s.fuel) * 100 / i64::from(s.fuel_most);
            let tint = Some(grade(part as i32, [50, 25, 10]));
            out.row_in(tint, "Fuel", Short(s.fuel.into()));
        }
        if g.on(RIFT) && s.rift > 0 {
            out.row_in(Some(grade(s.rift, [120, 60, 30])), "Rift", Span(s.rift));
        }
    }
);
