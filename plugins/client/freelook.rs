// SPDX-License-Identifier: GPL-3.0-only
#![no_std]

const KEY: usize = 0;
const FROM: usize = 1;

kestrel_sdk::plugin!(
    r##"{"id": "freelook", "name": "Freelook", "note": "Look around without turning while you hold a key. Some servers, such as Hypixel, don't allow it.", "words": "perspective 360 look around", "group": "View", "changes": ["look_around"], "settings": [
    {"id": "key", "label": "Key", "kind": "key", "default": 56},
    {"id": "from", "label": "Seen from", "kind": "choice", "default": "Behind", "choices": ["Behind", "The front", "Your eyes"]}
]}"##,
    () = (),
    |_, g, out| {
        if g.held(KEY) {
            out.set("look_around", g.choice(FROM) as f32 + 1.);
        }
    }
);
