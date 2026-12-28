// SPDX-License-Identifier: GPL-3.0-only
//! The theme draws it. This says whether it shows and how.
#![no_std]

kestrel_sdk::plugin!(
    r##"{"id": "boss_bar", "name": "Boss health", "note": "How much health a boss has left.", "words": "bossbar ender dragon wither hide text only", "group": "Game HUD", "on": true, "settings": [
    {"id": "size", "label": "Scale", "kind": "slider", "default": 1.0, "min": 0.5, "max": 2.0, "step": 0.05, "unit": "x"},
    {"id": "bar", "label": "Show the bar", "note": "Without it only the text stays, such as a server's messages.", "kind": "toggle", "default": true},
    {"id": "number", "label": "Show it as a percentage too", "kind": "toggle", "default": false}
]}"##,
    () = (),
    |_, g, out| {
        out.row("size", g.num(0));
        out.row("number", u8::from(g.on(2)));
    }
);
