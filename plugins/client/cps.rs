// SPDX-License-Identifier: GPL-3.0-only
#![no_std]

const RIGHT: usize = 1;
const LEFT: usize = 0;
const BETWEEN: usize = 2;
const IDLE: usize = 3;

kestrel_sdk::plugin!(
    r##"{"id": "cps", "name": "Clicks per second", "note": "How fast you click with each button.", "words": "cps clicks clicker autoclicker mouse", "group": "HUD", "unit": "CPS", "nameless": true, "reads": ["keys"], "settings": [
    {"id": "left", "label": "Left button", "kind": "toggle", "default": true},
    {"id": "right", "label": "Right button", "kind": "toggle", "default": true},
    {"id": "between", "label": "Between the two", "kind": "choice", "default": "|", "choices": ["|", "/", "-", ":"]},
    {"id": "idle", "label": "Show 0 while you don't click", "kind": "toggle", "default": true}
]}"##,
    kestrel_sdk::live::Clicks = kestrel_sdk::live::Clicks::new(),
    |s, g, out| {
        let [left, right] = s.count([g.keys.attacks, g.keys.uses], g.always.now);
        let between = ["|", "/", "-", ":"][g.choice(BETWEEN).min(3)];
        match (g.on(LEFT), g.on(RIGHT)) {
            _ if left + right == 0 && !g.on(IDLE) => {}
            (true, true) => out.measure(None, "Clicks", format_args!("{left} {between} {right}"), "CPS"),
            (false, true) => out.measure(None, "Clicks", right, "CPS"),
            (true, false) => out.measure(None, "Clicks", left, "CPS"),
            _ => {}
        }
    }
);
