// SPDX-License-Identifier: GPL-3.0-only
#![no_std]

const COLOR: usize = 0;
const STRENGTH: usize = 1;

kestrel_sdk::plugin!(
    r##"{"id": "hitcolor", "name": "Hit color", "note": "The color creatures and players flash when hit.", "group": "Looks", "changes": ["hurt_color", "hurt_strength"], "settings": [
    {"id": "color", "label": "Color", "kind": "color", "default": "#ff0000"},
    {"id": "strength", "label": "Strength", "kind": "slider", "default": 30.0, "min": 0, "max": 100, "step": 5, "unit": "%"}
]}"##,
    () = (),
    |_, g, out| {
        out.set("hurt_color", g.num(COLOR));
        out.set("hurt_strength", g.num(STRENGTH) / 100.);
    }
);
