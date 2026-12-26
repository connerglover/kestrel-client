// SPDX-License-Identifier: GPL-3.0-only
#![no_std]

// Kestrel's add-on draws it. See Chart.java and the theme.
kestrel_sdk::plugin!(
    r##"{"id": "map", "name": "Map", "note": "The land around you from above, without players or creatures. Off on Hypixel. Other servers may forbid it too.", "words": "minimap mini map journeymap radar", "group": "HUD", "reads": ["world"], "look": ["size", "back"], "settings": [
    {"id": "across", "label": "Blocks across", "kind": "slider", "default": 64.0, "min": 16, "max": 80, "step": 8},
    {"id": "wide", "label": "Width", "kind": "slider", "default": 80.0, "min": 40, "max": 160, "step": 8},
    {"id": "turn", "label": "Turn with you", "note": "Otherwise north is on top.", "kind": "toggle", "default": true}
]}"##,
    () = (),
    |_, g, out| {
        if g.land.map != 0 {
            out.row("on", 1);
        }
    }
);
