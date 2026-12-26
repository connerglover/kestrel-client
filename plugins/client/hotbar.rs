// SPDX-License-Identifier: GPL-3.0-only
//! The theme draws it. This says whether it shows and how.
#![no_std]

kestrel_sdk::plugin!(
    r##"{"id": "hotbar", "name": "Hotbar", "note": "The items in your first row and the one you hold.", "words": "slots items inventory bar", "group": "Game HUD", "changes": ["wheel_way"], "on": true, "settings": [
    {"id": "size", "label": "Scale", "kind": "slider", "default": 1.0, "min": 0.5, "max": 2.0, "step": 0.05, "unit": "x"},
    {"id": "keys", "label": "Show the number of each place", "kind": "toggle", "default": false},
    {"id": "wheel", "label": "Mouse wheel", "kind": "choice", "default": "As usual", "choices": ["As usual", "The other way", "Off", "Stop at the ends"]},
    {"id": "slide", "label": "Slide to the chosen place", "kind": "toggle", "default": false}
]}"##,
    () = (),
    |_, g, out| {
        out.row("size", g.num(0));
        out.row("keys", u8::from(g.on(1)));
        out.set("wheel_way", g.num(2));
    }
);
