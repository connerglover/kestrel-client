// SPDX-License-Identifier: GPL-3.0-only
#![no_std]

kestrel_sdk::plugin!(
    r##"{"id": "weather", "name": "Weather changer", "note": "Pick the weather you see. The world keeps its own.", "words": "rain snow thunder clear", "group": "World", "changes": ["rain"], "settings": [
    {"id": "weather", "label": "Weather", "kind": "choice", "default": "Clear", "choices": ["Clear", "Rain", "Storm"]}
]}"##,
    () = (),
    |_, g, out| {
        // 1 is the world's own.
        out.set("rain", [0., 2., 3.][g.choice(0).min(2)]);
    }
);
