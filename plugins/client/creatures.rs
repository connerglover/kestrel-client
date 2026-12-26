// SPDX-License-Identifier: GPL-3.0-only
#![no_std]
const LINES: usize = 0;

kestrel_sdk::plugin!(
    r##"{"id": "creatures", "name": "Creatures in sight", "note": "How many of each kind you see. Nothing behind walls and no players. Stays off on Hypixel.", "words": "mobs animals entities counter", "group": "HUD", "reads": ["creatures"], "look": ["size", "back", "color", "shadow"], "settings": [
    {"id": "lines", "label": "Most kinds at once", "kind": "slider", "default": 5.0, "min": 1, "max": 8, "step": 1}
]}"##,
    () = (),
    |_, g, out| {
        let seen = g.around.list.iter().filter(|k| k.count > 0);
        for kind in seen.take(g.num(LINES) as usize) {
            out.row(kind.name.str(), kind.count);
        }
    }
);
