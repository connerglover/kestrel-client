// SPDX-License-Identifier: GPL-3.0-only
#![no_std]

// Kestrel itself writes the messages. See crates/bridge/src/says.rs.
kestrel_sdk::plugin!(
    r##"{"id": "quick_messages", "name": "Quick messages", "note": "Says something or runs a command when you press a key. Some servers forbid it.", "words": "autotext hotkey macro macros command binds", "group": "Chat", "changes": ["speaks"], "settings": [
    {"id": "text_1", "under": "First", "label": "Say", "kind": "text", "default": ""},
    {"id": "key_1", "label": "Key", "kind": "key", "default": 0},
    {"id": "text_2", "under": "Second", "label": "Say", "kind": "text", "default": ""},
    {"id": "key_2", "label": "Key", "kind": "key", "default": 0},
    {"id": "text_3", "under": "Third", "label": "Say", "kind": "text", "default": ""},
    {"id": "key_3", "label": "Key", "kind": "key", "default": 0},
    {"id": "text_4", "under": "Fourth", "label": "Say", "kind": "text", "default": ""},
    {"id": "key_4", "label": "Key", "kind": "key", "default": 0},
    {"id": "text_5", "under": "Fifth", "label": "Say", "kind": "text", "default": ""},
    {"id": "key_5", "label": "Key", "kind": "key", "default": 0}
]}"##,
    () = (),
    |_, _, out| out.set("speaks", 1.)
);
