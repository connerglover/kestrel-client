// SPDX-License-Identifier: GPL-3.0-only
#![no_std]

// The game itself records. See Tape.java.
kestrel_sdk::plugin!(
    r##"{"id": "replays", "name": "Replays", "note": "Records worlds and servers from when you join, to watch again from any side. Find them in the Journal. They hold the chat too and stay on this computer.", "words": "replay mod recording record video film", "versions": ["1.8.9"], "group": "World", "settings": [
    {"id": "servers", "label": "Record servers", "kind": "toggle", "default": true},
    {"id": "worlds", "label": "Record your own worlds", "kind": "toggle", "default": true},
    {"id": "keep", "label": "How many to keep", "note": "The oldest one is deleted for a new one.", "kind": "slider", "min": 1.0, "max": 100.0, "step": 1.0, "default": 20.0},
    {"id": "clip", "label": "Save a clip", "note": "Marks the last 30 seconds. A replay with a clip isn't deleted for a new one.", "kind": "key", "default": 66}
]}"##,
    () = (),
    |_, _, _| {}
);
