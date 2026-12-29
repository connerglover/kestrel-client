// SPDX-License-Identifier: GPL-3.0-only
#![no_std]
use kestrel_sdk::live::Fixed;

const PART: usize = 0;

kestrel_sdk::plugin!(
    r##"{"id": "sky_pet", "name": "SkyBlock pet", "note": "Your pet, its level and how far it is to the next.", "words": "hypixel skyblock sb autopet companion", "versions": ["26.4.1"], "group": "SkyBlock", "unit": "%", "reads": ["sky"], "settings": [
    {"id": "part", "label": "Next level", "kind": "toggle", "default": true},
    {"id": "full", "label": "Say when it has its last level", "kind": "toggle", "default": true},
    {"id": "wrong", "label": "Say when it doesn't fit", "kind": "toggle", "default": false},
    {"id": "candy", "label": "Candy it was given", "kind": "toggle", "default": true},
    {"id": "cost", "label": "What it still needs", "kind": "toggle", "default": true}
]}"##,
    () = (),
    |_, g, out| {
        let s = &g.sky;
        if s.on == 0 {
            return;
        }
        if s.pet.str().is_empty() {
            return;
        }
        out.row(s.pet.str(), format_args!("Lvl {}", s.pet_level));
        if g.on(PART) && s.pet_part < 1. {
            out.measure(
                None,
                "Next level",
                Fixed(f64::from(s.pet_part) * 100., 1),
                "%",
            );
        }
    }
);
