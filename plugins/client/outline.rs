// SPDX-License-Identifier: GPL-3.0-only
#![no_std]

const COLOR: usize = 0;
const STRENGTH: usize = 1;
const WIDTH: usize = 2;
const FILL: usize = 3;
const FILLED: usize = 4;

kestrel_sdk::plugin!(
    r##"{"id": "outline", "name": "Block outline", "note": "The line around the block you look at, and a color over it.", "words": "block overlay highlight selection", "group": "View", "changes": ["outline_color", "outline_strength", "outline_width", "outline_fill", "outline_face"], "settings": [
    {"id": "color", "label": "Color", "kind": "color", "default": "#ffffff"},
    {"id": "strength", "label": "Strength", "kind": "slider", "default": 80.0, "min": 5, "max": 100, "step": 5, "unit": "%"},
    {"id": "width", "label": "Thickness", "kind": "slider", "default": 2.0, "min": 1, "max": 10, "step": 1, "unit": ""},
    {"id": "fill", "label": "Fill", "kind": "choice", "default": "None", "choices": ["None", "One side", "The block"]},
    {"id": "filled", "label": "Strength of the fill", "kind": "slider", "default": 25.0, "min": 5, "max": 100, "step": 5, "unit": "%", "needs": ["fill", "One side", "The block"]}
]}"##,
    () = (),
    |_, g, out| {
        out.set("outline_color", g.num(COLOR));
        out.set("outline_strength", g.num(STRENGTH) / 100.);
        out.set("outline_width", g.num(WIDTH));
        if g.choice(FILL) > 0 {
            out.set("outline_fill", g.num(FILLED) / 100.);
            out.set("outline_face", f32::from(u8::from(g.choice(FILL) == 1)));
        }
    }
);
