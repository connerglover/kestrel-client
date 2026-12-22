// SPDX-License-Identifier: GPL-3.0-only
#![no_std]

const KEY: usize = 0;

kestrel_sdk::plugin!(
    r##"{"id": "freelook", "name": "Freelook", "note": "Look around without turning while you hold a key. Some servers, such as Hypixel, don't allow it.", "group": "View", "changes": ["look_around"], "settings": [
    {"id": "key", "label": "Key", "kind": "key", "default": 56}
]}"##,
    () = (),
    |_, g, out| {
        if g.held(KEY) {
            out.set("look_around", 1.);
        }
    }
);
