// SPDX-License-Identifier: GPL-3.0-only
#![no_std]

const MOUSE: usize = 0;
const JUMP: usize = 1;
const SNEAK: usize = 2;

kestrel_sdk::plugin!(
    r##"{"id": "keystrokes", "name": "Keystrokes", "note": "Your movement keys and mouse buttons as you press them.", "group": "HUD", "reads": ["keys"], "on": true, "settings": [
    {"id": "mouse", "label": "Show the mouse buttons", "kind": "toggle", "default": true},
    {"id": "jump", "label": "Show jump", "kind": "toggle", "default": true},
    {"id": "sneak", "label": "Show sneak", "kind": "toggle", "default": false}
]}"##,
    () = (),
    |_, g, out| {
        let k = &g.keys;
        out.key("forward", k.forward != 0);
        out.key("left", k.left != 0);
        out.key("back", k.back != 0);
        out.key("right", k.right != 0);
        if g.on(MOUSE) {
            out.key("attack", k.attack != 0);
            out.key("use", k.use_item != 0);
        }
        if g.on(JUMP) {
            out.key("jump", k.jump != 0);
        }
        if g.on(SNEAK) {
            out.key("sneak", k.sneak != 0);
        }
    }
);
