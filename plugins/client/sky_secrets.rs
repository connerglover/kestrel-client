// SPDX-License-Identifier: GPL-3.0-only
//! Only its description. Kestrel itself does the work, in `crates/sky`.
#![no_std]

kestrel_sdk::plugin!(
    r##"{"id": "sky_secrets", "name": "Dungeon secrets", "note": "Remembers where you found secrets in each room, and routes that you record.", "words": "hypixel skyblock sb catacombs secret route waypoint chest essence bat lever", "versions": ["26.4.1"], "group": "SkyBlock", "screen": {"icon": "eye", "width": 480, "height": 460}, "reads": ["sky"], "settings": [
    {"id": "clicked", "label": "Mark what you just took", "kind": "toggle", "default": true},
    {"id": "sound", "label": "Sound for each secret", "kind": "toggle", "default": true},
    {"id": "learn", "label": "Remember places of secrets", "kind": "toggle", "default": true},
    {"id": "places", "label": "Show remembered places", "note": "Also through walls, but only what you found yourself. Hypixel doesn't clearly allow that.", "kind": "toggle", "default": false},
    {"id": "all", "label": "Show all secrets of a room", "note": "From the notes of Skyblocker's people, also through walls. Hypixel doesn't clearly allow that.", "kind": "toggle", "default": false},
    {"id": "route", "label": "Show your route", "note": "Also through walls.", "kind": "toggle", "default": false},
    {"id": "record", "label": "Start and end a recording", "kind": "key", "default": 0}
]}"##,
    () = (),
    |_, _, _| {}
);
