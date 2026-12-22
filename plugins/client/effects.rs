// SPDX-License-Identifier: GPL-3.0-only
#![no_std]
use kestrel_sdk::live::Clock;
const NAMES: usize = 0;

kestrel_sdk::plugin!(
    r##"{"id": "effects", "name": "Effects", "note": "Active effects such as Speed, and how long they last.", "group": "HUD", "reads": ["items"], "settings": [
    {"id": "names", "label": "Show their names", "kind": "toggle", "default": true}
]}"##,
    () = (),
    |_, g, out| {
        for e in g.items.effects.iter().filter(|e| e.id != 0) {
            let level = ["", "", " II", " III", " IV", " V"]
                .get(e.level as usize)
                .copied()
                .unwrap_or(" +");
            let name = if g.on(NAMES) { e.name.str() } else { "" };
            let level = if g.on(NAMES) { level } else { "" };
            if e.seconds > 1600 {
                out.effect(e.id, format_args!("{name}{level}"), "Long");
            } else {
                out.effect(e.id, format_args!("{name}{level}"), Clock(e.seconds));
            }
        }
    }
);
