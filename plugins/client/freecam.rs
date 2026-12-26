// SPDX-License-Identifier: GPL-3.0-only
#![no_std]

const KEY: usize = 0;
const STEER: usize = 1;
const TRIPODS: usize = 2;
const STYLE: usize = 3;
const SPEED: usize = 4;
const RISE: usize = 5;
const THROUGH: usize = 6;
const VIEW: usize = 7;
const PLAYER: usize = 8;
const HAND: usize = 9;
const BRIGHT: usize = 10;
const HURT: usize = 11;
const FREEZE: usize = 12;
const TOUCH: usize = 13;

kestrel_sdk::plugin!(
    r##"{"id": "freecam", "name": "Freecam", "note": "Fly around with the camera while you stay where you are.", "words": "free camera spectator fly drone tripod", "group": "View", "changes": ["free_camera", "free_steer", "free_style", "free_speed", "free_rise", "free_through", "free_view", "free_set"], "settings": [
    {"id": "key", "label": "Start and stop", "kind": "key", "default": 62},
    {"id": "steer", "label": "Move yourself", "note": "The camera stays where it is, and the keys and mouse move you until you press this again.", "kind": "key", "default": 0},
    {"id": "tripods", "label": "Nine cameras", "note": "Hold the first key and press 1 to 9. Each camera stays where you left it.", "kind": "toggle", "default": true},
    {"id": "style", "under": "Flying", "label": "Movement", "kind": "choice", "default": "Direct", "choices": ["Direct", "Gliding"]},
    {"id": "speed", "label": "Speed", "note": "Sprinting doubles it.", "kind": "slider", "default": 1.0, "min": 0.1, "max": 5, "step": 0.1, "unit": "x"},
    {"id": "rise", "label": "Speed up and down", "kind": "slider", "default": 1.0, "min": 0.1, "max": 5, "step": 0.1, "unit": "x"},
    {"id": "through", "label": "Flies through", "kind": "choice", "default": "Everything", "choices": ["Everything", "Glass and doors", "Nothing"]},
    {"id": "view", "label": "Starts", "kind": "choice", "default": "In your eyes", "choices": ["In your eyes", "Behind you", "In front of you"]},
    {"id": "player", "under": "What you see", "label": "Show yourself", "kind": "toggle", "default": true},
    {"id": "hand", "label": "Show your hand", "kind": "toggle", "default": false},
    {"id": "bright", "label": "Full brightness", "kind": "toggle", "default": false},
    {"id": "hurt", "under": "Meanwhile", "label": "Stop when you take damage", "kind": "toggle", "default": true},
    {"id": "freeze", "label": "Hold yourself in place", "note": "You don't fall or drift. Only in your own worlds.", "kind": "toggle", "default": false},
    {"id": "touch", "label": "Use and break things", "note": "What you yourself look at, and not the camera.", "kind": "toggle", "default": false}
]}"##,
    () = (),
    |_, g, out| {
        out.set("free_camera", g.held(KEY) as u8 as f32);
        out.set("free_steer", g.held(STEER) as u8 as f32);
        out.set("free_style", g.choice(STYLE) as f32);
        out.set("free_speed", g.num(SPEED));
        out.set("free_rise", g.num(RISE));
        out.set("free_through", g.choice(THROUGH) as f32);
        out.set("free_view", g.choice(VIEW) as f32);
        // One bit for each, in the order that Free.java has.
        let all = [PLAYER, HAND, BRIGHT, HURT, FREEZE, TOUCH, TRIPODS];
        let set = all.iter().rev().fold(0, |n, i| n * 2 + g.on(*i) as i32);
        out.set("free_set", set as f32);
    }
);
