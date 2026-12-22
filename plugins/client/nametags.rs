// SPDX-License-Identifier: GPL-3.0-only
#![no_std]

const OWN: usize = 0;
const SIZE: usize = 1;

kestrel_sdk::plugin!(
    r##"{"id": "nametags", "name": "Name tags", "note": "See your own name from behind and size every tag.", "group": "Looks", "changes": ["own_name", "name_size"], "settings": [
    {"id": "own", "label": "Show your own name", "kind": "toggle", "default": true},
    {"id": "size", "label": "Size", "kind": "slider", "default": 100.0, "min": 50, "max": 200, "step": 10, "unit": "%"}
]}"##,
    () = (),
    |_, g, out| {
        out.set("own_name", f32::from(u8::from(g.on(OWN))));
        out.set("name_size", g.num(SIZE) / 100.);
    }
);
