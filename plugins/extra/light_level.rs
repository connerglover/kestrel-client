// SPDX-License-Identifier: GPL-3.0-only
#![no_std]

const DARK: usize = 0;

kestrel_sdk::plugin!(
    r##"{"id": "light_level", "name": "Light level", "note": "How bright it is where you stand. Monsters can appear below 8.", "words": "mob spawn brightness torch", "group": "HUD", "reads": ["world"], "settings": [
    {"id": "dark", "label": "Only show it below 8", "kind": "toggle", "default": false}
]}"##,
    () = (),
    |_, g, out| {
        if !g.on(DARK) || g.world.light < 8 {
            out.row("Light", g.world.light);
        }
    }
);
