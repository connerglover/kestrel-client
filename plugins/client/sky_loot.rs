// SPDX-License-Identifier: GPL-3.0-only
//! Only its description. Kestrel itself does the work, in `crates/sky`.
#![no_std]

kestrel_sdk::plugin!(
    r##"{"id": "sky_loot", "name": "Dungeon loot", "note": "What reward chests are worth, which one is best, and starred creatures and teammates marked.", "words": "hypixel skyblock sb chest profit croesus catacombs starred leap salvage", "versions": ["26.4.1"], "group": "SkyBlock", "screen": {"icon": "chest", "width": 460, "height": 420}, "reads": ["sky"], "settings": [
    {"id": "best", "label": "Color the best chests", "kind": "toggle", "default": true},
    {"id": "inside", "label": "What is in the best one", "kind": "toggle", "default": true},
    {"id": "key", "label": "Count the price of a chest key", "kind": "toggle", "default": true},
    {"id": "croesus", "label": "Croesus: color open runs, hide done ones", "kind": "toggle", "default": true},
    {"id": "left", "label": "Chests that wait", "kind": "toggle", "default": true},
    {"id": "most", "label": "Warn from", "kind": "slider", "default": 50.0, "min": 5.0, "max": 60.0, "step": 5.0, "unit": " chests", "needs": ["left"]},
    {"id": "meter", "label": "RNG meter", "kind": "toggle", "default": false},
    {"id": "salvage", "label": "Color what can be salvaged", "kind": "toggle", "default": true},
    {"id": "starred", "label": "Mark starred creatures you see", "kind": "toggle", "default": true},
    {"id": "star_tint", "label": "Color of starred creatures", "kind": "color", "default": "#ffcc33", "needs": ["starred"]},
    {"id": "mates", "label": "Mark teammates by class", "kind": "toggle", "default": true},
    {"id": "leap", "label": "Classes in the leap menu", "kind": "toggle", "default": true},
    {"id": "sum", "label": "Profit of opened chests", "kind": "toggle", "default": false},
    {"id": "span", "label": "Count", "kind": "choice", "default": "This session", "choices": ["This session", "In total"], "needs": ["sum"]},
    {"id": "lines", "label": "Things listed", "kind": "slider", "default": 0.0, "min": 0.0, "max": 20.0, "step": 1.0, "needs": ["sum"]}
]}"##,
    () = (),
    |_, _, _| {}
);
