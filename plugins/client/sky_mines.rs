// SPDX-License-Identifier: GPL-3.0-only
//! Only its description. Kestrel itself does the work, in `crates/sky`.
#![no_std]

kestrel_sdk::plugin!(
    r##"{"id": "sky_mines", "name": "Mines", "note": "Powder and coins, the Crystal Hollows on a map, corpses, events, and your own routes.", "words": "hypixel skyblock sb mining powder gemstone hollows dwarven glacite scatha fetchur puzzler route commissions", "versions": ["26.4.1"], "group": "SkyBlock", "look": ["size", "back"], "screen": {"icon": "stats", "width": 480, "height": 440}, "reads": ["sky"], "settings": [
    {"id": "map", "label": "Map of the Crystal Hollows", "kind": "toggle", "default": true},
    {"id": "wide", "label": "Width of the map", "kind": "slider", "default": 110.0, "min": 60.0, "max": 220.0, "step": 10.0, "needs": ["map"]},
    {"id": "powder", "label": "Powder in an hour", "kind": "toggle", "default": true},
    {"id": "events", "label": "Events", "kind": "toggle", "default": true},
    {"id": "ability", "label": "Pickaxe ability", "kind": "toggle", "default": true},
    {"id": "goblins", "label": "Goblins and worms", "kind": "toggle", "default": true},
    {"id": "shafts", "label": "Mineshafts and scrap", "kind": "toggle", "default": true},
    {"id": "corpses", "label": "Frozen corpses", "note": "Marks the few places where they can lie, also through walls. Hypixel doesn't clearly allow that.", "kind": "toggle", "default": false},
    {"id": "fetchur", "label": "What Fetchur wants", "kind": "toggle", "default": true},
    {"id": "puzzler", "label": "Answer of the Puzzler", "note": "Hypixel doesn't clearly allow solvers.", "kind": "toggle", "default": false},
    {"id": "detector", "label": "Treasure of the metal detector", "note": "Found from the distances it tells you. Hypixel doesn't clearly allow solvers.", "kind": "toggle", "default": false},
    {"id": "fossils", "label": "Where to dig for a fossil", "note": "Hypixel doesn't clearly allow solvers.", "kind": "toggle", "default": false},
    {"id": "tree", "label": "Powder to the highest level", "note": "In the heart of the mountain", "kind": "toggle", "default": true},
    {"id": "timing", "label": "Say when a block is done", "note": "Earlier with a slow connection. It needs your mining speed in the player list.", "kind": "toggle", "default": false},
    {"id": "route", "label": "Show your route", "kind": "toggle", "default": true},
    {"id": "add", "label": "Add this place to the route", "kind": "key", "default": 0, "needs": ["route"]},
    {"id": "profit", "label": "Profit", "kind": "toggle", "default": true},
    {"id": "span", "label": "Count", "kind": "choice", "default": "This session", "choices": ["This session", "In total"], "needs": ["profit"]},
    {"id": "lines", "label": "Things listed", "kind": "slider", "default": 4.0, "min": 0.0, "max": 20.0, "step": 1.0, "needs": ["profit"]}
]}"##,
    () = (),
    |_, _, _| {}
);
