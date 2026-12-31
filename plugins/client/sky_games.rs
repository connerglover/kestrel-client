// SPDX-License-Identifier: GPL-3.0-only
//! Only its description. Sparrow itself does the work, in `crates/sky`.
#![no_std]

kestrel_sdk::plugin!(
    r##"{"id": "sky_games", "name": "SkyBlock minigames", "note": "Help for experiments, Melody's Harp and the carnival.", "words": "hypixel skyblock sb experimentation table chronomatron ultrasequencer superpairs melody harp carnival fruit digging", "versions": ["26.4.1"], "group": "SkyBlock", "reads": ["sky"], "settings": [
    {"id": "chronomatron", "label": "Chronomatron", "note": "Hypixel doesn't clearly allow solvers. That goes for all of these.", "kind": "toggle", "default": false},
    {"id": "ultrasequencer", "label": "Ultrasequencer", "kind": "toggle", "default": false},
    {"id": "superpairs", "label": "Superpairs", "kind": "toggle", "default": false},
    {"id": "harp", "label": "Melody's Harp", "kind": "toggle", "default": false},
    {"id": "stop", "label": "Stop wrong clicks", "kind": "toggle", "default": false},
    {"id": "carnival", "label": "Carnival", "kind": "toggle", "default": false}
]}"##,
    () = (),
    |_, _, _| {}
);
