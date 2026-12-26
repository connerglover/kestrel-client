// SPDX-License-Identifier: GPL-3.0-only
#![no_std]
use kestrel_sdk::live::Fixed;

const LIMIT: usize = 0;

kestrel_sdk::plugin!(
    r##"{"id": "low_health", "name": "Low health", "note": "Warns you when your health is low.", "words": "alert warning hearts hp", "group": "HUD", "reads": ["player"], "settings": [
    {"id": "limit", "label": "Warn below", "kind": "slider", "default": 6.0, "min": 1, "max": 20, "step": 1, "unit": " health"}
]}"##,
    () = (),
    |_, g, out| {
        let p = &g.player;
        if p.health > 0. && p.health < g.num(LIMIT) {
            out.row("Low health", Fixed(p.health.into(), 1));
        }
    }
);
