// SPDX-License-Identifier: GPL-3.0-only
#![no_std]

const HOLD: usize = 0;
const KEY: usize = 1;

kestrel_sdk::plugin!(
    r##"{"id": "chunk_lines", "name": "Chunk borders", "note": "Lines around the chunk you are in, with blue ones every 16 blocks up.", "words": "chunks grid f3 g", "group": "World", "changes": ["chunk_lines"], "settings": [
    {"id": "hold", "label": "Only while a key is held", "kind": "toggle", "default": false},
    {"id": "key", "label": "Key", "kind": "key", "default": 0, "needs": ["hold"]}
]}"##,
    () = (),
    |_, g, out| {
        if !g.on(HOLD) || g.held(KEY) {
            out.set("chunk_lines", 1.);
        }
    }
);
