// SPDX-License-Identifier: GPL-3.0-only
//! The theme draws it. This says whether it shows and how.
#![no_std]

kestrel_sdk::plugin!(
    r##"{"id": "item_name", "name": "Item name", "note": "The name of an item when you switch to it.", "words": "held tooltip", "group": "Game HUD", "on": true, "changes": ["item_details"], "settings": [
    {"id": "size", "label": "Scale", "kind": "slider", "default": 1.0, "min": 0.5, "max": 2.0, "step": 0.05, "unit": "x"},
    {"id": "details", "label": "Show what it can do", "note": "Its enchantments and other lines, below the name.", "kind": "toggle", "default": false},
    {"id": "glide", "label": "Glide in with each new name", "kind": "toggle", "default": false}
]}"##,
    () = (),
    |_, g, out| {
        out.row("size", g.num(0));
        if g.on(1) {
            out.set("item_details", 1.);
        }
    }
);
