// SPDX-License-Identifier: GPL-3.0-only
//! Only its description. Sparrow itself does the work, in `crates/sky`.
#![no_std]

kestrel_sdk::plugin!(
    r##"{"id": "sky_chocolate", "name": "Chocolate Factory", "note": "Eggs, stray rabbits, the time tower and the upgrade that pays back first.", "words": "hypixel skyblock sb hoppity rabbit egg chocolate time tower easter", "versions": ["26.4.1"], "group": "SkyBlock", "reads": ["sky"], "settings": [
    {"id": "eggs", "label": "Mark eggs", "kind": "toggle", "default": true},
    {"id": "range", "label": "How far you see marks", "kind": "slider", "default": 60.0, "min": 10.0, "max": 300.0, "step": 10.0, "unit": "blocks", "needs": ["eggs"]},
    {"id": "came", "label": "Say when a meal's egg is there", "kind": "toggle", "default": true},
    {"id": "meals", "label": "Eggs you haven't found yet", "kind": "toggle", "default": true},
    {"id": "missing", "label": "Rabbits you don't have yet", "kind": "toggle", "default": true},
    {"id": "stray", "label": "Say stray rabbits", "kind": "toggle", "default": true},
    {"id": "best", "label": "Mark the best upgrade", "kind": "toggle", "default": true},
    {"id": "ready", "label": "When you can prestige or buy", "kind": "toggle", "default": true},
    {"id": "tower", "label": "Time tower", "kind": "toggle", "default": true}
]}"##,
    () = (),
    |_, _, _| {}
);
