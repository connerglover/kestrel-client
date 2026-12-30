// SPDX-License-Identifier: GPL-3.0-only
//! Only its description. Kestrel itself does the work, in `crates/sky`.
#![no_std]

kestrel_sdk::plugin!(
    r##"{"id": "sky_foraging", "name": "Foraging", "note": "Trees, the Moonglade Beacon, lassos and shards.", "words": "hypixel skyblock sb galatea park tree sweep hunting shard attribute lasso beacon forest", "versions": ["26.4.1"], "group": "SkyBlock", "screen": {"icon": "stats", "width": 420, "height": 460}, "reads": ["sky"], "settings": [
    {"id": "progress", "label": "How far your tree is cut", "kind": "toggle", "default": true},
    {"id": "sweep", "label": "Sweep", "kind": "toggle", "default": true},
    {"id": "phantoms", "label": "Say creatures that fall from trees", "kind": "toggle", "default": true},
    {"id": "lasso", "label": "Say when to reel in", "kind": "toggle", "default": true},
    {"id": "ready", "label": "Say when the beacon is ready", "kind": "toggle", "default": true},
    {"id": "beacon", "label": "Help to tune the beacon", "note": "Hypixel doesn't clearly allow solvers.", "kind": "toggle", "default": false},
    {"id": "temple", "label": "Help in the Desert Temple", "note": "Hypixel doesn't clearly allow solvers.", "kind": "toggle", "default": false},
    {"id": "tree", "label": "Cost in the Heart of the Forest", "kind": "toggle", "default": true},
    {"id": "shards", "label": "Shards to the last level and fusions", "kind": "toggle", "default": true},
    {"id": "contest", "label": "Contest", "kind": "toggle", "default": true},
    {"id": "names", "label": "Creatures to mark", "kind": "text", "default": ""},
    {"id": "profit", "label": "Profit", "kind": "toggle", "default": true},
    {"id": "span", "label": "Count", "kind": "choice", "default": "This session", "choices": ["This session", "In total"], "needs": ["profit"]},
    {"id": "lines", "label": "Things listed", "kind": "slider", "default": 4.0, "min": 0.0, "max": 20.0, "step": 1.0, "needs": ["profit"]}
]}"##,
    () = (),
    |_, _, _| {}
);
