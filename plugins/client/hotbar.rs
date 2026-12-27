// SPDX-License-Identifier: GPL-3.0-only
//! The theme draws it. This says whether it shows and how.
#![no_std]

kestrel_sdk::plugin!(
    r##"{"id": "hotbar", "name": "Hotbar", "note": "The items in your first row and the one you hold.", "words": "slots items inventory bar", "group": "Game HUD", "changes": ["wheel_way", "hotbar_moves", "hotbar_much", "hotbar_chosen", "hotbar_tilt"], "on": true, "settings": [
    {"id": "size", "label": "Scale", "kind": "slider", "default": 1.0, "min": 0.5, "max": 2.0, "step": 0.05, "unit": "x"},
    {"id": "keys", "label": "Show the number of each place", "kind": "toggle", "default": false},
    {"id": "wheel", "label": "Mouse wheel", "kind": "choice", "default": "As usual", "choices": ["As usual", "The other way", "Off", "Stop at the ends"]},
    {"id": "slide", "label": "Slide to the chosen place", "kind": "toggle", "default": false},
    {"id": "chosen", "label": "Size of the chosen item", "kind": "slider", "default": 1.0, "min": 1.0, "max": 1.5, "step": 0.05, "unit": "x"},
    {"id": "moves", "under": "Movement", "label": "Items move", "note": "When you pick them up, use them, place them or switch to them.", "kind": "choice", "default": "As in Minecraft", "choices": ["As in Minecraft", "Smooth", "Bouncy"]},
    {"id": "much", "label": "How far", "kind": "slider", "default": 1.0, "min": 0.25, "max": 2.0, "step": 0.05, "unit": "x"},
    {"id": "tilt", "label": "Tilt the way you switch", "kind": "toggle", "default": true}
]}"##,
    () = (),
    |_, g, out| {
        out.row("size", g.num(0));
        out.row("keys", u8::from(g.on(1)));
        out.row("moves", g.choice(5));
        out.set("wheel_way", g.num(2));
        out.set("hotbar_chosen", g.num(4));
        out.set("hotbar_moves", g.choice(5) as f32);
        out.set("hotbar_much", g.num(6));
        out.set("hotbar_tilt", g.on(7) as u8 as f32);
    }
);
