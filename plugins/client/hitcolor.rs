// SPDX-License-Identifier: GPL-3.0-only
#![no_std]

const COLOR: usize = 0;
const STRENGTH: usize = 1;
const PLAYERS: usize = 2;
const THEIRS: usize = 3;

kestrel_sdk::plugin!(
    r##"{"id": "hitcolor", "name": "Hit color", "note": "The color creatures and players flash when hit.", "words": "hit colour damage red flash tint", "group": "View", "changes": ["hurt_color", "hurt_strength", "hurt_players"], "settings": [
    {"id": "color", "label": "Color", "kind": "color", "default": "#ff0000"},
    {"id": "strength", "label": "Strength", "kind": "slider", "default": 30.0, "min": 0, "max": 100, "step": 5, "unit": "%"},
    {"id": "players", "label": "Another color for players", "kind": "toggle", "default": false},
    {"id": "theirs", "label": "Color for players", "kind": "color", "default": "#ff9500", "needs": ["players"]}
]}"##,
    () = (),
    |_, g, out| {
        out.set("hurt_color", g.num(COLOR));
        out.set("hurt_strength", g.num(STRENGTH) / 100.);
        if g.on(PLAYERS) {
            out.set("hurt_players", g.num(THEIRS));
        }
    }
);
