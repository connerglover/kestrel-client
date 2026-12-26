// SPDX-License-Identifier: GPL-3.0-only
#![no_std]

const STYLE: usize = 0;
const SIZE: usize = 1;

kestrel_sdk::plugin!(
    r##"{"id": "drops", "name": "Dropped items", "note": "Items lie on the ground instead of floating, or stay flat like in old versions.", "words": "item physics 2d items ground", "group": "View", "changes": ["drop_style", "drop_size"], "settings": [
    {"id": "style", "label": "They", "kind": "choice", "default": "Lie down", "choices": ["Float", "Lie down", "Face you"]},
    {"id": "size", "label": "Scale", "kind": "slider", "default": 100.0, "min": 50, "max": 200, "step": 10, "unit": "%"}
]}"##,
    () = (),
    |_, g, out| {
        out.set("drop_style", g.choice(STYLE) as f32);
        out.set("drop_size", g.num(SIZE) / 100.);
    }
);
