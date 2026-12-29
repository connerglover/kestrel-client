// SPDX-License-Identifier: GPL-3.0-only
//! Only its description. Kestrel itself does the work, in `crates/sky`.
#![no_std]

kestrel_sdk::plugin!(
    r##"{"id": "sky_storage", "name": "Storage", "note": "Search in everything you own: storage, sacks, wardrobe and chests on your island.", "words": "hypixel skyblock sb backpack ender chest search find item preview", "versions": ["26.4.1"], "group": "SkyBlock", "on": true, "screen": {"icon": "chest", "width": 560, "height": 460}, "reads": ["sky"], "settings": [
    {"id": "preview", "label": "Show what is inside", "note": "While the mouse is on a backpack in the storage menu", "kind": "toggle", "default": true},
    {"id": "names", "label": "Your names for pages", "kind": "toggle", "default": true},
    {"id": "chests", "label": "Mark chests with what you search", "kind": "toggle", "default": true}
]}"##,
    () = (),
    |_, _, _| {}
);
