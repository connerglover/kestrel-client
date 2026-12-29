// SPDX-License-Identifier: GPL-3.0-only
//! Only its description. Kestrel itself does the work, in `crates/sky`.
#![no_std]

kestrel_sdk::plugin!(
    r##"{"id": "sky_party", "name": "SkyBlock party", "note": "Who is in your party and as what, and a better Party Finder.", "words": "hypixel skyblock sb party finder dungeon group requeue class", "versions": ["26.4.1"], "group": "SkyBlock", "screen": {"icon": "stats", "width": 420, "height": 460}, "reads": ["sky"], "settings": [
    {"id": "list", "label": "List your party", "kind": "toggle", "default": true},
    {"id": "joins", "label": "Say who joins", "kind": "toggle", "default": true},
    {"id": "finder", "label": "Color parties in the finder", "kind": "toggle", "default": true},
    {"id": "class", "label": "Your class", "kind": "choice", "default": "Any", "choices": ["Any", "Archer", "Berserk", "Healer", "Mage", "Tank"], "needs": ["finder"]},
    {"id": "again", "label": "Start the same run again", "kind": "key", "default": 0}
]}"##,
    () = (),
    |_, _, _| {}
);
