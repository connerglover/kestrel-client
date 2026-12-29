// SPDX-License-Identifier: GPL-3.0-only
//! Only its description. Kestrel itself does the work, in `crates/sky`.
#![no_std]

kestrel_sdk::plugin!(
    r##"{"id": "sky_crimson", "name": "Crimson Isle", "note": "Today's quests, the dojo, rescues, the volcano and Vanquishers.", "words": "hypixel skyblock sb nether faction reputation dojo discipline mastery force matriarch pablo", "versions": ["26.4.1"], "group": "SkyBlock", "reads": ["sky"], "settings": [
    {"id": "quests", "label": "Quests of today", "kind": "toggle", "default": true},
    {"id": "places", "label": "Mark where quests are", "kind": "toggle", "default": true},
    {"id": "reputation", "label": "Reputation", "kind": "toggle", "default": true},
    {"id": "dojo", "label": "Help in the dojo", "note": "Hypixel doesn't clearly allow solvers.", "kind": "toggle", "default": false},
    {"id": "rescue", "label": "The way to a hostage", "note": "Also through walls.", "kind": "toggle", "default": false},
    {"id": "pearls", "label": "Mark heavy pearls", "kind": "toggle", "default": true},
    {"id": "volcano", "label": "Say how the volcano is", "kind": "toggle", "default": true},
    {"id": "vanquisher", "label": "Say when bosses come", "kind": "toggle", "default": true}
]}"##,
    () = (),
    |_, _, _| {}
);
