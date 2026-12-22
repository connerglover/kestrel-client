// SPDX-License-Identifier: GPL-3.0-only
#![no_std]

const HEIGHT: usize = 0;

kestrel_sdk::plugin!(
    r##"{"id": "fire", "name": "Low fire", "note": "Lower the flames that cover the view when you burn.", "group": "View", "changes": ["fire_height"], "settings": [
    {"id": "height", "label": "Height", "kind": "slider", "default": 45.0, "min": 0, "max": 100, "step": 5, "unit": "%"}
]}"##,
    () = (),
    |_, g, out| {
        out.set("fire_height", g.num(HEIGHT) / 100.);
    }
);
