// SPDX-License-Identifier: GPL-3.0-only
//! Only its description. Sparrow itself does the work, in `crates/sky`.
#![no_std]

kestrel_sdk::plugin!(
    r##"{"id": "sky_tooltips", "name": "Tooltips", "note": "Shorter enchantments, and what an item doesn't say itself: quality, age, kills, missing enchantments.", "words": "hypixel skyblock sb enchant lore missing quality museum age hover", "versions": ["26.4.1"], "group": "SkyBlock", "on": true, "reads": ["sky"], "settings": [
    {"id": "enchants", "label": "Enchantments short and in colors", "kind": "toggle", "default": true},
    {"id": "missing", "label": "Missing enchantments", "kind": "toggle", "default": false},
    {"id": "stats", "label": "Stats in one line with their signs", "kind": "toggle", "default": false},
    {"id": "quality", "label": "Quality of dungeon items", "kind": "toggle", "default": true},
    {"id": "museum", "label": "Museum", "note": "Known for what you saw there", "kind": "toggle", "default": false},
    {"id": "dye", "label": "Color of dyed armor", "kind": "toggle", "default": true},
    {"id": "age", "label": "Age", "kind": "toggle", "default": false},
    {"id": "counts", "label": "Kills and other counts", "kind": "toggle", "default": true},
    {"id": "gems", "label": "Gemstones", "kind": "toggle", "default": false},
    {"id": "own", "label": "SkyBlock's own name", "kind": "toggle", "default": false},
    {"id": "size", "label": "Size", "kind": "slider", "default": 100.0, "min": 60.0, "max": 160.0, "step": 10.0, "unit": "%"},
    {"id": "roll", "label": "Roll through long ones with the wheel", "note": "Otherwise they get smaller until they fit", "kind": "toggle", "default": true}
]}"##,
    () = (),
    |_, _, _| {}
);
