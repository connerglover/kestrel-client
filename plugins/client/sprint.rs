// SPDX-License-Identifier: GPL-3.0-only
#![no_std]

const SHOW: usize = 0;

kestrel_sdk::plugin!(
    r##"{"id": "sprint", "name": "Toggle sprint", "note": "Press the game's sprint key once instead of holding it.", "group": "Movement", "reads": ["keys"], "changes": ["sprint"], "settings": [
    {"id": "show", "label": "Show when it is on", "kind": "toggle", "default": true}
]}"##,
    (bool, bool) = (false, false),
    |s, g, out| {
        let down = g.keys.sprint != 0;
        if down && !s.1 {
            s.0 = !s.0;
        }
        s.1 = down;
        if s.0 {
            out.set("sprint", 1.);
            if g.on(SHOW) {
                out.row("", "Sprinting");
            }
        }
    }
);
