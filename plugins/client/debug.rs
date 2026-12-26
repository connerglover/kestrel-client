// SPDX-License-Identifier: GPL-3.0-only
//! The theme draws it. This says whether it shows and how.
#![no_std]

kestrel_sdk::plugin!(
    r##"{"id": "debug", "name": "Debug screen", "note": "What F3 shows.", "words": "f3 debug menu", "group": "Game HUD", "on": true, "settings": [
    {"id": "size", "label": "Scale", "kind": "slider", "default": 1.0, "min": 0.5, "max": 2.0, "step": 0.05, "unit": "x"},
    {"id": "back", "label": "Dark background behind the lines", "kind": "toggle", "default": true}
]}"##,
    () = (),
    |_, g, out| {
        out.row("size", g.num(0));
        out.row("back", u8::from(g.on(1)));
    }
);
