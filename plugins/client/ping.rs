// SPDX-License-Identifier: GPL-3.0-only
#![no_std]
use kestrel_sdk::live::grade;
const SHADES: usize = 0;

kestrel_sdk::plugin!(
    r##"{"id": "ping", "name": "Ping", "note": "How long the server takes to answer you.", "words": "latency ms lag connection", "group": "HUD", "unit": "ms", "colors": "Green, orange or red, by how good it is.", "reads": ["server"], "settings": [
    {"id": "shades", "label": "Color by delay", "note": "Green below 80 ms, then yellow, orange from 160 and red from 300.", "kind": "toggle", "default": false}
]}"##,
    () = (),
    |_, g, out| {
        if g.server.on != 0 {
            let ping = g.server.ping;
            let tint = g.on(SHADES).then(|| grade(ping, [80, 160, 300]));
            out.measure(tint, "Ping", ping, "ms");
        }
    }
);
