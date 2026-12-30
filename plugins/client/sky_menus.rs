// SPDX-License-Identifier: GPL-3.0-only
//! Only its description. Kestrel itself does the work, in `crates/sky`.
#![no_std]

kestrel_sdk::plugin!(
    r##"{"id": "sky_menus", "name": "Menu buttons", "note": "Keys and buttons for pets, wardrobe, storage, warps and your own commands.", "words": "hypixel skyblock sb hotkey keybind wardrobe pets storage equipment warp command", "versions": ["26.4.1"], "group": "SkyBlock", "screen": {"icon": "play", "width": 460, "height": 460}, "reads": ["sky"], "settings": [
    {"id": "open", "label": "Open the round menu", "kind": "key", "default": 0},
    {"id": "round", "label": "In the round menu", "note": "Up to twelve of the buttons below, or commands, with commas between them", "kind": "text", "default": "Pets, Wardrobe, Storage, Sacks, Bazaar, Auction house, Crafting table, Fast travel"},
    {"id": "pets", "label": "Pets", "kind": "key", "default": 0},
    {"id": "wardrobe", "label": "Wardrobe", "kind": "key", "default": 0},
    {"id": "loadouts", "label": "Loadouts", "kind": "key", "default": 0},
    {"id": "equipment", "label": "Equipment", "kind": "key", "default": 0},
    {"id": "storage", "label": "Storage", "kind": "key", "default": 0},
    {"id": "sacks", "label": "Sacks", "kind": "key", "default": 0},
    {"id": "accessories", "label": "Accessories", "kind": "key", "default": 0},
    {"id": "bazaar", "label": "Bazaar", "kind": "key", "default": 0},
    {"id": "auctions", "label": "Auction house", "kind": "key", "default": 0},
    {"id": "craft", "label": "Crafting table", "kind": "key", "default": 0},
    {"id": "trades", "label": "Trades", "kind": "key", "default": 0},
    {"id": "warps", "label": "Fast travel", "kind": "key", "default": 0},
    {"id": "hub", "label": "To the hub", "kind": "key", "default": 0},
    {"id": "home", "label": "To your island", "kind": "key", "default": 0},
    {"id": "garden", "label": "To your garden", "kind": "key", "default": 0},
    {"id": "own", "label": "Your own buttons", "note": "Commands with ; between them, such as /warp forge", "kind": "text", "default": ""},
    {"id": "still", "label": "Leave the pointer where it is", "note": "From one menu to the next", "kind": "toggle", "default": true},
    {"id": "clone", "label": "Click menus with the middle button", "note": "Then nothing sticks to the pointer. One click stays one click.", "kind": "toggle", "default": false},
    {"id": "dress", "label": "See armor sets on you", "note": "In the wardrobe", "kind": "toggle", "default": true},
    {"id": "worn", "label": "Equipment on the HUD", "kind": "toggle", "default": false}
]}"##,
    () = (),
    |_, _, _| {}
);
