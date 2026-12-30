// SPDX-License-Identifier: GPL-3.0-only
//! Only its description. Kestrel itself does the work, in `crates/sky`.
#![no_std]

kestrel_sdk::plugin!(
    r##"{"id": "sky_islands", "name": "Things to find", "note": "Fairy souls, spider relics, Trevor's animals and glowing mushrooms.", "words": "hypixel skyblock sb fairy soul relic trapper trevor mushroom parkour waypoints", "versions": ["26.4.1"], "group": "SkyBlock", "screen": {"icon": "map", "width": 420, "height": 320}, "reads": ["sky"], "settings": [
    {"id": "souls", "label": "Fairy souls", "note": "At their fixed places, also through walls.", "kind": "toggle", "default": false},
    {"id": "relics", "label": "Spider relics", "note": "At their fixed places, also through walls.", "kind": "toggle", "default": false},
    {"id": "range", "label": "How far you see them", "kind": "slider", "default": 100.0, "min": 20.0, "max": 500.0, "step": 20.0, "unit": "blocks"},
    {"id": "trevor", "label": "Trevor's animals", "kind": "toggle", "default": true},
    {"id": "mushrooms", "label": "Glowing mushrooms", "kind": "toggle", "default": true},
    {"id": "told", "label": "Places that people describe", "note": "Tia, the Hungry Hiker and the Treasure Hunter", "kind": "toggle", "default": true},
    {"id": "parkour", "label": "Way down the Deep Caverns", "kind": "toggle", "default": true}
]}"##,
    () = (),
    |_, _, _| {}
);
