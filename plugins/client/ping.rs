// SPDX-License-Identifier: GPL-3.0-only
#![no_std]
use kestrel_sdk::live::grade;
const SHADES: usize = 0;
const UNIT: usize = 1;

kestrel_sdk::plugin!(
    r##"{"id": "ping", "name": "Ping", "note": "How long the server takes to answer you.", "group": "HUD", "colors": "Green, orange or red, by how good it is.", "reads": ["server"], "settings": [
    {"id": "shades", "label": "Color by delay", "note": "Green below 80 ms, then yellow, orange from 160 and red from 300.", "kind": "toggle", "default": false},
    {"id": "unit", "label": "Write ms", "kind": "toggle", "default": true}
]}"##,
    () = (),
    |_, g, out| {
        if g.server.on != 0 {
            let ping = g.server.ping;
            let tint = g.on(SHADES).then(|| grade(ping, [80, 160, 300]));
            let unit = if g.on(UNIT) { " ms" } else { "" };
            out.row_in(tint, "Ping", format_args!("{ping}{unit}"));
        }
    }
);
