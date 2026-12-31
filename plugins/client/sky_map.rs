// SPDX-License-Identifier: GPL-3.0-only
//! Only its description. Sparrow itself does the work, in `crates/sky`.
#![no_std]

kestrel_sdk::plugin!(
    r##"{"id": "sky_map", "name": "Dungeon map", "note": "The dungeon's map with names, secrets and heads. It shows no room that the game's own map doesn't.", "words": "hypixel skyblock sb catacombs rooms minimap secrets doors heads", "versions": ["26.4.1"], "group": "SkyBlock", "look": ["size", "back"], "reads": ["sky"], "settings": [
    {"id": "wide", "label": "Width", "kind": "slider", "default": 130.0, "min": 80.0, "max": 260.0, "step": 10.0},
    {"id": "names", "label": "Names of rooms", "note": "Of rooms you were in", "kind": "toggle", "default": true},
    {"id": "secrets", "label": "Secrets of rooms", "kind": "toggle", "default": true, "needs": ["names"]},
    {"id": "checks", "label": "Marks of cleared rooms", "kind": "toggle", "default": true},
    {"id": "heads", "label": "Heads of players", "kind": "toggle", "default": true},
    {"id": "people", "label": "Names of players", "kind": "toggle", "default": false, "needs": ["heads"]},
    {"id": "room", "label": "Room you are in", "kind": "toggle", "default": false},
    {"id": "doors", "label": "Mark locked doors and keys close by", "kind": "toggle", "default": true},
    {"id": "rare", "label": "Say that a room is rare", "kind": "toggle", "default": true}
]}"##,
    () = (),
    |_, _, _| {}
);
