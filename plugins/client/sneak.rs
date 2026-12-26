// SPDX-License-Identifier: GPL-3.0-only
#![no_std]

const SHOW: usize = 0;

kestrel_sdk::plugin!(
    r##"{"id": "sneak", "name": "Toggle sneak", "note": "Press the game's sneak key once instead of holding it.", "words": "crouch shift togglesneak", "group": "Movement", "look": ["size", "back", "color", "shadow"], "reads": ["keys"], "changes": ["sneak"], "settings": [
    {"id": "show", "label": "Show when it is on", "kind": "toggle", "default": true}
]}"##,
    (bool, bool) = (false, false),
    |s, g, out| {
        let down = g.keys.sneak != 0;
        if down && !s.1 {
            s.0 = !s.0;
        }
        s.1 = down;
        if s.0 {
            out.set("sneak", 1.);
            if g.on(SHOW) {
                out.row("", "Sneaking");
            }
        }
    }
);
