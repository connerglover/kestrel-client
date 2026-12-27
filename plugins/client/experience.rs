// SPDX-License-Identifier: GPL-3.0-only
//! The theme draws it. This says whether it shows and how.
#![no_std]

kestrel_sdk::plugin!(
    r##"{"id": "experience", "name": "Experience", "note": "Your level and how close the next one is, or how high a horse will jump.", "words": "xp exp level bar", "group": "Game HUD", "on": true, "settings": [
    {"id": "size", "label": "Scale", "kind": "slider", "default": 1.0, "min": 0.5, "max": 2.0, "step": 0.05, "unit": "x"},
    {"id": "level", "label": "Show the level", "kind": "toggle", "default": true},
    {"id": "moves", "label": "Move when it grows", "note": "The bar fills smoothly, and a new level jumps up with sparks. Every fifth has more.", "kind": "toggle", "default": false}
]}"##,
    () = (),
    |_, g, out| {
        out.row("size", g.num(0));
        out.row("level", u8::from(g.on(1)));
    }
);
