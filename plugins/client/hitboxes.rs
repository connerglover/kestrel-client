// SPDX-License-Identifier: GPL-3.0-only
#![no_std]

const COLOR: usize = 0;
const WIDTH: usize = 1;
const EYES: usize = 2;
const LOOK: usize = 3;
const KINDS: usize = 4;

kestrel_sdk::plugin!(
    r##"{"id": "hitboxes", "name": "Hitboxes", "note": "Show the box around creatures, like F3 and B.", "words": "hit box boxes f3 b entity", "group": "View", "changes": ["hitboxes", "hitbox_parts", "hitbox_kinds", "hitbox_color", "hitbox_width"], "settings": [
    {"id": "color", "label": "Color", "kind": "color", "default": "#ffffff"},
    {"id": "width", "label": "Thickness", "kind": "slider", "default": 2.0, "min": 1, "max": 6, "step": 0.5},
    {"id": "eyes", "label": "Line at the height of the eyes", "kind": "toggle", "default": true},
    {"id": "look", "label": "Line where they look", "kind": "toggle", "default": true},
    {"id": "players", "under": "Around", "label": "Players", "kind": "toggle", "default": true},
    {"id": "creatures", "label": "Creatures", "kind": "toggle", "default": true},
    {"id": "items", "label": "Dropped items", "kind": "toggle", "default": true},
    {"id": "things", "label": "Arrows and other things", "kind": "toggle", "default": true}
]}"##,
    () = (),
    |_, g, out| {
        out.set("hitboxes", 1.);
        out.set("hitbox_color", g.num(COLOR));
        out.set("hitbox_width", g.num(WIDTH));
        let bit = |at: usize, by: i32| if g.on(at) { by } else { 0 };
        out.set("hitbox_parts", (1 + bit(EYES, 2) + bit(LOOK, 4)) as f32);
        let kinds: i32 = (0..4).map(|i| bit(KINDS + i, 1 << i)).sum();
        out.set("hitbox_kinds", kinds as f32);
    }
);
