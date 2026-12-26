// SPDX-License-Identifier: GPL-3.0-only
//! The theme draws it. This says whether it shows and how.
#![no_std]

kestrel_sdk::plugin!(
    r##"{"id": "titles", "name": "Titles", "note": "Large text from servers, and the messages above the hotbar.", "words": "title subtitle action bar actionbar", "group": "Game HUD", "on": true, "settings": [
    {"id": "size", "label": "Scale", "kind": "slider", "default": 1.0, "min": 0.5, "max": 2.0, "step": 0.05, "unit": "x"}
]}"##,
    () = (),
    |_, g, out| {
        out.row("size", g.num(0));
    }
);
