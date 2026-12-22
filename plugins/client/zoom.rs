// SPDX-License-Identifier: GPL-3.0-only
#![no_std]

const KEY: usize = 0;
const POWER: usize = 1;
const SMOOTH: usize = 2;

kestrel_sdk::plugin!(
    r##"{"id": "zoom", "name": "Zoom", "note": "Look closer while you hold a key.", "group": "View", "changes": ["zoom"], "settings": [
    {"id": "key", "label": "Key", "kind": "key", "default": 46},
    {"id": "power", "label": "Zoom", "kind": "slider", "default": 4.0, "min": 1.5, "max": 12, "step": 0.5, "unit": "x"},
    {"id": "smooth", "label": "Glide in and out", "kind": "toggle", "default": true}
]}"##,
    (f32, i32) = (1., 0),
    |s, g, out| {
        // Glide there, at the same speed for every frame rate.
        let passed = (g.always.now - s.1).clamp(0, 100) as f32 / 1000.;
        s.1 = g.always.now;
        let goal = if g.held(KEY) { g.num(POWER) } else { 1. };
        let part = if g.on(SMOOTH) {
            (passed * 16.).min(1.)
        } else {
            1.
        };
        s.0 += (goal - s.0) * part;
        if s.0 > 1.01 {
            out.set("zoom", s.0);
        }
    }
);
