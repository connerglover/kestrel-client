// SPDX-License-Identifier: GPL-3.0-only
#![no_std]

const MOUSE: usize = 0;
const CLICKS: usize = 1;
const WORD: usize = 2;
const IDLE: usize = 3;
const SIZE: usize = 4;
const JUMP: usize = 5;
const SNEAK: usize = 6;
const SPRINT: usize = 7;

// The theme reads the settings about keys itself.
kestrel_sdk::plugin!(
    r##"{"id": "keystrokes", "name": "Keystrokes", "note": "Your movement keys and mouse buttons as you press them.", "group": "HUD", "reads": ["keys"], "on": true, "look": ["size", "back", "color"], "settings": [
    {"id": "mouse", "label": "Show the mouse buttons", "kind": "toggle", "default": true},
    {"id": "clicks", "label": "Clicks per second under", "kind": "choice", "default": "Both buttons", "choices": ["Both buttons", "Left", "Right", "Off"]},
    {"id": "word", "label": "Write CPS after the clicks", "kind": "toggle", "default": true},
    {"id": "idle", "label": "Show 0 while you don't click", "kind": "toggle", "default": true},
    {"id": "size", "label": "Size of the clicks", "kind": "slider", "default": 10.0, "min": 8, "max": 16, "step": 1},
    {"id": "jump", "label": "Show jump", "kind": "toggle", "default": true},
    {"id": "sneak", "label": "Show sneak", "kind": "toggle", "default": false},
    {"id": "sprint", "label": "Show sprint", "kind": "toggle", "default": false},
    {"id": "arrows", "under": "Keys", "label": "Arrows instead of letters", "kind": "toggle", "default": false},
    {"id": "gap", "label": "Space between keys", "kind": "slider", "default": 3.0, "min": 0, "max": 10, "step": 1},
    {"id": "round", "label": "Round corners", "kind": "slider", "default": 6.0, "min": 0, "max": 13, "step": 1},
    {"id": "pressed", "label": "Pressed key", "kind": "color", "default": "#ffffff"},
    {"id": "pressed_text", "label": "Text of a pressed key", "kind": "color", "default": "#161616"}
]}"##,
    kestrel_sdk::live::Clicks = kestrel_sdk::live::Clicks::new(),
    |s, g, out| {
        let k = &g.keys;
        let counts = s.count([k.attacks, k.uses], g.always.now);
        let under = g.num(CLICKS) as i32;
        // First, so that the theme finds it.
        out.row("size", if under == 3 { 0 } else { g.num(SIZE) as i32 });
        out.key("forward", k.forward != 0);
        out.key("left", k.left != 0);
        out.key("back", k.back != 0);
        out.key("right", k.right != 0);
        if g.on(MOUSE) {
            let buttons = [("attack", k.attack, 1), ("use", k.use_item, 2)];
            for ((name, held, side), count) in buttons.into_iter().zip(counts) {
                let shown = (under == 0 || under == side) && (count > 0 || g.on(IDLE));
                match (shown, g.on(WORD)) {
                    (false, _) => out.key(name, held != 0),
                    (true, true) => out.key_note(name, held != 0, format_args!("{count} CPS")),
                    (true, false) => out.key_note(name, held != 0, count),
                }
            }
        }
        if g.on(JUMP) {
            out.key("jump", k.jump != 0);
        }
        if g.on(SNEAK) {
            out.key("sneak", k.sneak != 0);
        }
        if g.on(SPRINT) {
            out.key("sprint", k.sprint != 0);
        }
    }
);
