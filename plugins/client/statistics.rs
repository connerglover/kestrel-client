// SPDX-License-Identifier: GPL-3.0-only
#![no_std]

const ALL: [&str; 8] = [
    "Played",
    "Deaths",
    "Mobs killed",
    "Players killed",
    "Travelled",
    "Alive for",
    "Jumps",
    "Damage dealt",
];

// Only the game knows the numbers, so it sends those that show. See `pinned` in Records.java.
kestrel_sdk::plugin!(
    r##"{"id": "statistics", "name": "Statistics", "note": "Numbers of this world or server on the HUD. The page about progress has all of them.", "words": "stats deaths kills played jumps distance pin", "group": "HUD", "changes": ["stats_shown"], "settings": [
    {"id": "played", "label": "Time played", "kind": "toggle", "default": true},
    {"id": "deaths", "label": "Deaths", "kind": "toggle", "default": false},
    {"id": "mobs", "label": "Mobs killed", "kind": "toggle", "default": false},
    {"id": "players", "label": "Players killed", "kind": "toggle", "default": false},
    {"id": "travelled", "label": "Distance travelled", "kind": "toggle", "default": false},
    {"id": "alive", "label": "Time since your last death", "kind": "toggle", "default": false},
    {"id": "jumps", "label": "Jumps", "kind": "toggle", "default": false},
    {"id": "dealt", "label": "Damage dealt", "kind": "toggle", "default": false}
]}"##,
    () = (),
    |_, g, out| {
        let mut shown = 0;
        for (i, name) in ALL.iter().enumerate().filter(|(i, _)| g.on(*i)) {
            shown |= 1 << i;
            out.row(name, 0);
        }
        out.set("stats_shown", shown as f32);
    }
);
