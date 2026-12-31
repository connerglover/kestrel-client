// SPDX-License-Identifier: GPL-3.0-only
//! Only its description. Sparrow itself does the work, in `crates/sky`.
#![no_std]

kestrel_sdk::plugin!(
    r##"{"id": "sky_puzzles", "name": "Dungeon puzzles", "note": "Answers for the puzzles of the Catacombs and the terminals of floor 7, and practice for them.", "words": "hypixel skyblock sb solver terminal weirdos blaze quiz water board boulder maze catacombs simon", "versions": ["26.4.1"], "group": "SkyBlock", "screen": {"icon": "trophy", "width": 420, "height": 520}, "reads": ["sky"], "settings": [
    {"id": "weirdos", "label": "Three Weirdos", "note": "Hypixel doesn't clearly allow solvers. That goes for all of these.", "kind": "toggle", "default": false},
    {"id": "blaze", "label": "Blaze", "kind": "toggle", "default": false},
    {"id": "beams", "label": "Creeper beams", "kind": "toggle", "default": false},
    {"id": "quiz", "label": "Quiz", "kind": "toggle", "default": false},
    {"id": "tictactoe", "label": "Tic-tac-toe", "kind": "toggle", "default": false},
    {"id": "water", "label": "Water board", "kind": "toggle", "default": false},
    {"id": "ice", "label": "Ice fill", "kind": "toggle", "default": false},
    {"id": "path", "label": "Ice path", "kind": "toggle", "default": false},
    {"id": "boulder", "label": "Boulder", "kind": "toggle", "default": false},
    {"id": "maze", "label": "Teleport maze", "kind": "toggle", "default": false},
    {"id": "terminals", "label": "Terminals of floor 7", "kind": "toggle", "default": false},
    {"id": "stop", "label": "Stop wrong clicks in terminals", "kind": "toggle", "default": false, "needs": ["terminals"]},
    {"id": "lights", "label": "Device with buttons", "kind": "toggle", "default": false},
    {"id": "arrows", "label": "Device with arrows", "kind": "toggle", "default": false},
    {"id": "shots", "label": "Device to shoot at", "kind": "toggle", "default": false}
]}"##,
    () = (),
    |_, _, _| {}
);
