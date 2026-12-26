// SPDX-License-Identifier: GPL-3.0-only
#![no_std]

const HEIGHT: usize = 0;
const SAFE: usize = 1;
const FIRE_RESISTANCE: i32 = 12;

kestrel_sdk::plugin!(
    r##"{"id": "fire", "name": "Low fire", "note": "Lower the flames that cover the view when you burn.", "words": "flames burning overlay", "group": "View", "reads": ["items"], "changes": ["fire_height"], "settings": [
    {"id": "height", "label": "Height", "kind": "slider", "default": 45.0, "min": 0, "max": 100, "step": 5, "unit": "%"},
    {"id": "safe", "label": "Hide them with Fire Resistance", "note": "They blink in its last five seconds.", "kind": "toggle", "default": true}
]}"##,
    () = (),
    |_, g, out| {
        let effect = g.items.effects.iter().find(|e| e.id == FIRE_RESISTANCE);
        let safe = g.on(SAFE)
            && effect.is_some_and(|e| e.seconds >= 5 || g.always.now / 400 % 2 == 0);
        let height = if safe { 0. } else { g.num(HEIGHT) / 100. };
        out.set("fire_height", height);
    }
);
