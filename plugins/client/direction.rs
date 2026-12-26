// SPDX-License-Identifier: GPL-3.0-only
#![no_std]
use kestrel_sdk::live::Fixed;
const DEGREES: usize = 0;

kestrel_sdk::plugin!(
    r##"{"id": "direction", "name": "Direction", "note": "Which way you face.", "words": "facing compass heading north", "group": "HUD", "reads": ["player"], "settings": [
    {"id": "degrees", "label": "Show degrees", "kind": "toggle", "default": false}
]}"##,
    () = (),
    |_, g, out| {
        let names = [
            "South",
            "Southwest",
            "West",
            "Northwest",
            "North",
            "Northeast",
            "East",
            "Southeast",
        ];
        let turn = ((g.player.yaw % 360.) + 360.) % 360.;
        out.row("Facing", names[((turn + 22.5) / 45.) as usize % 8]);
        if g.on(DEGREES) {
            out.measure(None, "", Fixed(turn.into(), 0), "°");
        }
    }
);
