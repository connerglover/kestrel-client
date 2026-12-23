// SPDX-License-Identifier: GPL-3.0-only
#![no_std]

const SHAPE: usize = 0;
const COLOR: usize = 1;
const SIZE: usize = 2;
const GAP: usize = 3;
const WIDTH: usize = 4;

kestrel_sdk::plugin!(
    r##"{"id": "crosshair", "name": "Crosshair", "note": "Replace the crosshair with your own.", "group": "Game HUD", "changes": ["crosshair", "crosshair_color", "crosshair_size", "crosshair_gap", "crosshair_width"], "settings": [
    {"id": "shape", "label": "Shape", "kind": "choice", "default": "Cross", "choices": ["Cross", "Dot", "Circle", "Square", "Arrow", "None"]},
    {"id": "color", "label": "Color", "kind": "color", "default": "#ffffff"},
    {"id": "size", "label": "Size", "kind": "slider", "default": 5.0, "min": 1, "max": 20, "step": 1, "unit": ""},
    {"id": "gap", "label": "Gap", "kind": "slider", "default": 2.0, "min": 0, "max": 12, "step": 1, "unit": ""},
    {"id": "width", "label": "Thickness", "kind": "slider", "default": 1.0, "min": 1, "max": 6, "step": 1, "unit": ""}
]}"##,
    () = (),
    |_, g, out| {
        out.set("crosshair", g.choice(SHAPE) as f32 + 1.);
        out.set("crosshair_color", g.num(COLOR));
        out.set("crosshair_size", g.num(SIZE));
        out.set("crosshair_gap", g.num(GAP));
        out.set("crosshair_width", g.num(WIDTH));
    }
);
