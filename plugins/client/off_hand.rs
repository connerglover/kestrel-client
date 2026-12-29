// SPDX-License-Identifier: GPL-3.0-only
#![no_std]

const X: usize = 0;
const Y: usize = 1;
const SIZE: usize = 2;

kestrel_sdk::plugin!(
    r##"{"id": "off_hand", "name": "Off hand position", "note": "A lower or smaller shield, totem or whatever else your other hand holds.", "words": "low shield small shield totem offhand viewmodel 1.9 pvp", "versions": ["26.4.1"], "group": "View", "changes": ["other_x", "other_y", "other_size"], "settings": [
    {"id": "x", "label": "Sideways", "kind": "slider", "default": 0.0, "min": -50, "max": 50, "step": 1},
    {"id": "y", "label": "Up and down", "kind": "slider", "default": -15.0, "min": -50, "max": 50, "step": 1},
    {"id": "size", "label": "Scale", "kind": "slider", "default": 100.0, "min": 40, "max": 150, "step": 5, "unit": "%"}
]}"##,
    () = (),
    |_, g, out| {
        out.set("other_x", g.num(X));
        out.set("other_y", g.num(Y));
        out.set("other_size", g.num(SIZE) / 100.);
    }
);
