// SPDX-License-Identifier: GPL-3.0-only
#![no_std]

const NUMBERS: usize = 0;
const HIDE: usize = 1;
const SIZE: usize = 2;

kestrel_sdk::plugin!(
    r##"{"id": "scoreboard", "name": "Scoreboard", "note": "The list at the side that servers use.", "words": "sidebar score board", "group": "Game HUD", "on": true, "changes": ["board_hidden", "board_numbers"], "settings": [
    {"id": "numbers", "label": "Show the numbers", "kind": "toggle", "default": true},
    {"id": "hide", "label": "Hide all of it", "kind": "toggle", "default": false},
    {"id": "size", "label": "Scale", "kind": "slider", "default": 1.0, "min": 0.5, "max": 2.0, "step": 0.05, "unit": "x"},
    {"id": "color", "label": "Numbers", "kind": "color", "default": "#ff5555"},
    {"id": "back", "label": "Background", "kind": "slider", "default": 100.0, "min": 0, "max": 100, "step": 5, "unit": "%"}
]}"##,
    () = (),
    |_, g, out| {
        if g.on(HIDE) {
            out.set("board_hidden", 1.);
        }
        out.row("size", g.num(SIZE));
        out.row("number", u8::from(g.on(NUMBERS)));
        out.row("hide", u8::from(g.on(HIDE)));
        out.set("board_numbers", f32::from(u8::from(g.on(NUMBERS))));
    }
);
