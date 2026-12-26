// SPDX-License-Identifier: GPL-3.0-only
//! The theme draws it. This says whether it shows and how.
#![no_std]

kestrel_sdk::plugin!(
    r##"{"id": "hunger", "name": "Food and air", "note": "Your food, your air under water, and the health of what you ride.", "words": "food bubbles oxygen breath horse mount", "group": "Game HUD", "on": true, "settings": [
    {"id": "size", "label": "Scale", "kind": "slider", "default": 1.0, "min": 0.5, "max": 2.0, "step": 0.05, "unit": "x"},
    {"id": "number", "label": "Show them as numbers too", "kind": "toggle", "default": false},
    {"id": "icons", "label": "Icons", "kind": "choice", "default": "Kestrel", "choices": ["Kestrel", "Resource pack"]},
    {"id": "rich", "label": "Saturation", "kind": "toggle", "default": false, "note": "A gold edge shows how long you stay full. Hold food to see what it restores."}
]}"##,
    () = (),
    |_, g, out| {
        out.row("size", g.num(0));
        out.row("number", u8::from(g.on(1)));
        out.row("icons", g.choice(2) as u8);
    }
);
