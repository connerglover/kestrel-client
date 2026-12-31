// SPDX-License-Identifier: GPL-3.0-only
//! Only its description. Sparrow itself does the work, in `crates/sky`.
#![no_std]

kestrel_sdk::plugin!(
    r##"{"id": "sky_items", "name": "SkyBlock items", "note": "Every item with its recipes, uses and prices, your favorites, and a calculator.", "words": "hypixel skyblock sb recipe list neu rei jei wiki usage calculator search", "versions": ["26.4.1"], "group": "SkyBlock", "screen": {"icon": "chest", "width": 520, "height": 560}, "reads": ["sky"], "settings": [
    {"id": "see", "label": "Open what the mouse is on", "kind": "key", "default": 0},
    {"id": "signs", "label": "Work out sums on number signs", "note": "Write 2.5m*3 and the answer is sent.", "kind": "toggle", "default": true}
]}"##,
    () = (),
    |_, _, _| {}
);
