// SPDX-License-Identifier: GPL-3.0-only
//! Only its description. Kestrel itself does the work, in `crates/sky`.
#![no_std]

kestrel_sdk::plugin!(
    r##"{"id": "sky_fights", "name": "Dungeon bosses", "note": "Times and marks for the bosses of the Catacombs and the Watcher.", "words": "hypixel skyblock sb livid necron storm goldor sadan bonzo wither dragon relic crystal spirit bear watcher blood camp", "versions": ["26.4.1"], "group": "SkyBlock", "reads": ["sky"], "settings": [
    {"id": "times", "label": "Times of attacks", "kind": "toggle", "default": true},
    {"id": "blood", "label": "Where the Watcher's creatures appear", "kind": "toggle", "default": false},
    {"id": "guardians", "label": "Health of the Professor's guardians", "kind": "toggle", "default": true},
    {"id": "bear", "label": "Spirit Bear and its bow", "kind": "toggle", "default": true},
    {"id": "livid", "label": "Mark the right Livid", "note": "Hypixel doesn't clearly allow solvers.", "kind": "toggle", "default": false},
    {"id": "terracotta", "label": "When terracottas come back", "kind": "toggle", "default": true},
    {"id": "giants", "label": "Health of the giants", "kind": "toggle", "default": true},
    {"id": "crystals", "label": "Energy crystals", "kind": "toggle", "default": true},
    {"id": "relics", "label": "Where your relic belongs", "kind": "toggle", "default": true},
    {"id": "dragons", "label": "Dragons that hatch, and their health", "kind": "toggle", "default": true}
]}"##,
    () = (),
    |_, _, _| {}
);
