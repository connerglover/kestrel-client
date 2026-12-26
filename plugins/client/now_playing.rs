// SPDX-License-Identifier: GPL-3.0-only
//! The theme draws it. What plays is Kestrel's own business and never reaches a plugin.
#![no_std]

kestrel_sdk::plugin!(
    r##"{"id": "now_playing", "name": "Now playing", "note": "The song or video that plays in another app.", "words": "media music song spotify youtube track player audio", "group": "HUD", "look": ["size"], "settings": [
    {"id": "cover", "label": "Picture", "kind": "toggle", "default": true},
    {"id": "artist", "label": "Artist", "kind": "toggle", "default": true},
    {"id": "progress", "label": "How far it is", "kind": "toggle", "default": true},
    {"id": "paused", "label": "Also while it is paused", "kind": "toggle", "default": false}
]}"##,
    () = (),
    |_, _, out| {
        out.row("", "Now playing");
    }
);
