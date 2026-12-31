// SPDX-License-Identifier: GPL-3.0-only
//! Only its description. Kestrel itself does the work, in `crates/sky/src/hypixel`.
#![no_std]

kestrel_sdk::plugin!(
    r##"{"id": "hypixel", "name": "Hypixel", "note": "Hypixel's menus and games in Kestrel's own look: one page to choose games, the shop, a layout for each game and what a game brought you.", "words": "bed wars bedwars skywars duels lobby game menu item shop scoreboard party friends", "versions": ["26.4.1"], "group": "Game HUD", "on": true, "screen": {"icon": "play", "width": 960, "height": 560, "key": "open"}, "reads": ["sky"], "settings": [
    {"id": "open", "label": "Key", "kind": "key", "default": 35},
    {"id": "pages", "label": "Kestrel's pages for menus", "note": "Turn it off to see every chest again", "kind": "toggle", "default": true},
    {"id": "layouts", "label": "Layout for each game", "note": "Takes the place of the scoreboard", "kind": "toggle", "default": true},
    {"id": "short", "label": "Shorter chat", "note": "Who beat whom stands at the side for a moment instead", "kind": "toggle", "default": true, "needs": ["layouts"]},
    {"id": "ends", "label": "Show how a game went when it ends", "kind": "toggle", "default": true},
    {"id": "remember", "label": "Remember menus on this computer", "note": "Keeps menus, scoreboards and messages of the server in a file, so that pages can be made for them. Without names and what people write. Nothing is sent", "kind": "toggle", "default": false}
]}"##,
    () = (),
    |_, _, _| {}
);
