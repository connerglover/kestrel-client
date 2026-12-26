// SPDX-License-Identifier: GPL-3.0-only
#![no_std]

kestrel_sdk::plugin!(
    r##"{"id": "picture", "name": "Your picture", "note": "A picture of your own on the HUD, such as a logo for a stream.", "words": "image logo png photo watermark", "group": "HUD", "settings": [
    {"id": "file", "label": "File name", "note": "A PNG in the folder pictures, beside your screenshots.", "kind": "text", "default": "picture.png"},
    {"id": "wide", "label": "Width", "kind": "slider", "default": 96.0, "min": 8, "max": 600, "step": 4},
    {"id": "strength", "label": "Visibility", "kind": "slider", "default": 100.0, "min": 10, "max": 100, "step": 5, "unit": "%"},
    {"id": "sharp", "label": "Keep its pixels sharp", "kind": "toggle", "default": false}
]}"##,
    () = (),
    // Kestrel loads the file, since plugins can't. See `own_picture` in host.rs.
    |_, _, out| {
        out.row("on", 1);
    }
);
