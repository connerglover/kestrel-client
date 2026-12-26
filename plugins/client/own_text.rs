// SPDX-License-Identifier: GPL-3.0-only
#![no_std]

kestrel_sdk::plugin!(
    r##"{"id": "own_text", "name": "Your text", "note": "Words of your own on the HUD, such as a name or a reminder.", "words": "custom text label note watermark", "group": "HUD", "look": ["size"], "settings": [
    {"id": "line_1", "label": "First line", "kind": "text", "default": "Your text"},
    {"id": "line_2", "label": "Second line", "kind": "text", "default": ""},
    {"id": "line_3", "label": "Third line", "kind": "text", "default": ""}
]}"##,
    () = (),
    // Kestrel puts the words in, since a plugin only gets numbers. See `own_text` in host.rs.
    |_, _, out| {
        for line in ["line_1", "line_2", "line_3"] {
            out.row("", line);
        }
    }
);
