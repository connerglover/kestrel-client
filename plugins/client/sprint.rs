// SPDX-License-Identifier: GPL-3.0-only
#![no_std]

const SHOW: usize = 0;
const OTHER: usize = 1;
const HOW: usize = 2;
const FLY: usize = 3;
const RIDE: usize = 4;

kestrel_sdk::plugin!(
    r##"{"id": "sprint", "name": "Toggle sprint", "note": "Press the game's sprint key once instead of holding it.", "words": "togglesprint run autosprint", "group": "Movement", "reads": ["keys", "player"], "changes": ["sprint"], "look": ["size", "back", "color", "shadow"], "settings": [
    {"id": "show", "label": "Show when it is on", "kind": "toggle", "default": true},
    {"id": "other", "label": "Show other sprinting too", "note": "Such as after pressing forward twice.", "kind": "toggle", "default": false},
    {"id": "how", "label": "Say how", "note": "Sprinting (toggled), for example.", "kind": "toggle", "default": false},
    {"id": "fly", "label": "Show flying", "kind": "toggle", "default": false},
    {"id": "ride", "label": "Show riding", "kind": "toggle", "default": false}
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
        }
        let toggled = s.0 && g.on(SHOW);
        let text = if g.on(FLY) && g.player.flying != 0 {
            "Flying"
        } else if g.on(RIDE) && g.player.riding != 0 {
            "Riding"
        } else if toggled && g.on(HOW) {
            "Sprinting (toggled)"
        } else if toggled {
            "Sprinting"
        } else if g.on(OTHER) && g.player.sprinting != 0 && !s.0 {
            if g.on(HOW) {
                "Sprinting (game)"
            } else {
                "Sprinting"
            }
        } else {
            return;
        };
        out.row("", text);
    }
);
