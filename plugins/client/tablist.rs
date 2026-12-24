// SPDX-License-Identifier: GPL-3.0-only
#![no_std]

kestrel_sdk::plugin!(
    r##"{"id": "tablist", "name": "Player list", "note": "Everyone on the server, while you hold the key for it.", "group": "Game HUD", "on": true, "changes": ["ping_numbers"], "settings": [
    {"id": "number", "label": "Show the ping as a number", "kind": "toggle", "default": false},
    {"id": "size", "label": "Scale", "kind": "slider", "default": 1.0, "min": 0.5, "max": 2.0, "step": 0.05, "unit": "x"}
]}"##,
    () = (),
    |_, g, out| {
        out.row("number", u8::from(g.on(0)));
        out.row("size", g.num(1));
        if g.on(0) {
            out.set("ping_numbers", 1.);
        }
    }
);
