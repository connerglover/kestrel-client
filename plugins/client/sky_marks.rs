// SPDX-License-Identifier: GPL-3.0-only
//! Only its description. Sparrow itself does the work, in `crates/sky`.
#![no_std]

kestrel_sdk::plugin!(
    r##"{"id": "sky_marks", "name": "Item marks", "note": "Writes levels, tiers and stars on slots, and shows how rare things are.", "words": "hypixel skyblock sb slot text stack size level rarity background overlay", "versions": ["26.4.1"], "group": "SkyBlock", "on": true, "reads": ["sky"], "settings": [
    {"id": "pets", "label": "Level of pets", "kind": "toggle", "default": true},
    {"id": "books", "label": "Name and level of books", "kind": "toggle", "default": true},
    {"id": "tiers", "label": "Tier of minions, runes and skulls", "kind": "toggle", "default": true},
    {"id": "stars", "label": "Stars", "kind": "toggle", "default": true},
    {"id": "potions", "label": "Level of potions", "kind": "toggle", "default": true},
    {"id": "cakes", "label": "Year of cakes", "kind": "toggle", "default": true},
    {"id": "boots", "label": "Speed of Rancher's Boots", "kind": "toggle", "default": true},
    {"id": "floors", "label": "Floor of dungeon items", "kind": "toggle", "default": false},
    {"id": "charge", "label": "Fuel and charge", "kind": "toggle", "default": true},
    {"id": "menus", "label": "Levels in menus", "kind": "toggle", "default": true},
    {"id": "chosen", "label": "Color what is chosen", "kind": "toggle", "default": true},
    {"id": "missing", "label": "Color what is missing", "kind": "toggle", "default": true},
    {"id": "back", "label": "Rarity behind items", "kind": "toggle", "default": false},
    {"id": "strong", "label": "Strength of the color", "kind": "slider", "default": 35.0, "min": 5.0, "max": 100.0, "step": 5.0, "unit": "%", "needs": ["back"]}
]}"##,
    () = (),
    |_, _, _| {}
);
