// SPDX-License-Identifier: GPL-3.0-only
#![no_std]

const RIGHT: usize = 0;

kestrel_sdk::plugin!(
    r##"{"id": "cps", "name": "Clicks per second", "note": "How fast you click with each button.", "group": "HUD", "reads": ["keys"], "settings": [
    {"id": "right", "label": "Count the right button too", "kind": "toggle", "default": true}
]}"##,
    kestrel_sdk::live::Clicks = kestrel_sdk::live::Clicks::new(),
    |s, g, out| {
        let [left, right] = s.count([g.keys.attacks, g.keys.uses], g.always.now);
        if g.on(RIGHT) {
            out.row("CPS", format_args!("{left} | {right}"));
        } else {
            out.row("CPS", left);
        }
    }
);
