// SPDX-License-Identifier: GPL-3.0-only
#![no_std]

const X: usize = 0;
const Y: usize = 1;
const SIZE: usize = 2;
const SWORDS: usize = 3;

kestrel_sdk::plugin!(
    r##"{"id": "hand", "name": "Held item position", "note": "Move or resize your hand and what it holds on the screen.", "words": "viewmodel view model item size small sword", "group": "View", "changes": ["hand_x", "hand_y", "hand_size", "hand_swords"], "settings": [
    {"id": "x", "label": "Sideways", "kind": "slider", "default": 0.0, "min": -50, "max": 50, "step": 1},
    {"id": "y", "label": "Up and down", "kind": "slider", "default": 0.0, "min": -50, "max": 50, "step": 1},
    {"id": "size", "label": "Scale", "kind": "slider", "default": 100.0, "min": 40, "max": 150, "step": 5, "unit": "%"},
    {"id": "swords", "label": "Swords only", "note": "Other items stay as they are", "kind": "toggle", "default": false}
]}"##,
    () = (),
    |_, g, out| {
        out.set("hand_x", g.num(X));
        out.set("hand_y", g.num(Y));
        out.set("hand_size", g.num(SIZE) / 100.);
        out.set("hand_swords", g.num(SWORDS));
    }
);
