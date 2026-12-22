// SPDX-License-Identifier: GPL-3.0-only
#![no_std]

const COLOR: usize = 0;
const STRENGTH: usize = 1;
const WIDTH: usize = 2;

kestrel_sdk::plugin!(
    r##"{"id": "outline", "name": "Block outline", "note": "The line around the block you look at.", "group": "Looks", "changes": ["outline_color", "outline_strength", "outline_width"], "settings": [
    {"id": "color", "label": "Color", "kind": "color", "default": "#ffffff"},
    {"id": "strength", "label": "Strength", "kind": "slider", "default": 80.0, "min": 5, "max": 100, "step": 5, "unit": "%"},
    {"id": "width", "label": "Thickness", "kind": "slider", "default": 2.0, "min": 1, "max": 10, "step": 1, "unit": ""}
]}"##,
    () = (),
    |_, g, out| {
        out.set("outline_color", g.num(COLOR));
        out.set("outline_strength", g.num(STRENGTH) / 100.);
        out.set("outline_width", g.num(WIDTH));
    }
);
