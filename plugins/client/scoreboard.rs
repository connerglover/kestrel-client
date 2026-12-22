// SPDX-License-Identifier: GPL-3.0-only
#![no_std]

const NUMBERS: usize = 0;
const HIDE: usize = 1;

kestrel_sdk::plugin!(
    r##"{"id": "scoreboard", "name": "Scoreboard", "note": "Hide the list at the side, or only its red numbers.", "group": "Looks", "changes": ["board_hidden", "board_numbers"], "settings": [
    {"id": "numbers", "label": "Show the red numbers", "kind": "toggle", "default": false},
    {"id": "hide", "label": "Hide all of it", "kind": "toggle", "default": false}
]}"##,
    () = (),
    |_, g, out| {
        if g.on(HIDE) {
            out.set("board_hidden", 1.);
        }
        out.set("board_numbers", f32::from(u8::from(g.on(NUMBERS))));
    }
);
