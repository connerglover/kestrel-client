// SPDX-License-Identifier: GPL-3.0-only
//! The theme draws it. This says whether it shows and how.
#![no_std]

kestrel_sdk::plugin!(
    r##"{"id": "hotbar", "name": "Hotbar", "note": "The items in your first row and the one you hold.", "group": "Game HUD", "on": true, "settings": [
    {"id": "size", "label": "Scale", "kind": "slider", "default": 1.0, "min": 0.5, "max": 2.0, "step": 0.05, "unit": "x"},
    {"id": "keys", "label": "Show the number of each place", "kind": "toggle", "default": false}
]}"##,
    () = (),
    |_, g, out| {
        out.row("size", g.num(0));
        out.row("keys", u8::from(g.on(1)));
    }
);
