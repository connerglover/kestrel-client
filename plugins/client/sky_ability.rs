// SPDX-License-Identifier: GPL-3.0-only
#![no_std]
use kestrel_sdk::live::{Text, Wire};

const COUNT: usize = 0;

struct Was {
    all: i32,
    name: Text<28>,
    times: i32,
    at: i32,
}

kestrel_sdk::plugin!(
    r##"{"id": "sky_ability", "name": "SkyBlock abilities", "note": "The last ability you used and its mana.", "words": "hypixel skyblock sb item ability instant transmission wither impact mana use", "versions": ["26.4.1"], "group": "SkyBlock", "unit": "mana", "reads": ["sky"], "settings": [
    {"id": "count", "label": "How often you used it", "kind": "toggle", "default": false},
    {"id": "items", "label": "Seconds left on the items", "kind": "toggle", "default": true},
    {"id": "ready", "label": "Say when a long one is ready", "kind": "toggle", "default": false},
    {"id": "saves", "label": "Masks and Phoenix", "kind": "toggle", "default": true},
    {"id": "gyro", "label": "Range of the Gyrokinetic Wand", "kind": "toggle", "default": true},
    {"id": "ether", "label": "Where Etherwarp goes", "note": "While you sneak with it. Red means you don't fit there.", "kind": "toggle", "default": true},
    {"id": "veil", "label": "Range of Fire Veil", "kind": "toggle", "default": false},
    {"id": "souls", "label": "Summoned souls", "kind": "toggle", "default": true}
]}"##,
    Was = Was {
        all: 0,
        name: <Text<_> as Wire>::EMPTY,
        times: 0,
        at: 0,
    },
    |was, g, out| {
        let s = &g.sky;
        if s.on == 0 {
            return;
        }
        let now = g.always.now;
        if s.abilities != was.all {
            let same = was.name == s.ability;
            (was.all, was.name, was.at) = (s.abilities, s.ability, now);
            was.times = if same { was.times + 1 } else { 1 };
        }
        if s.ability.str().is_empty() || now - was.at > 5000 {
            return;
        }
        out.measure(None, s.ability.str(), s.ability_mana, "mana");
        if g.on(COUNT) {
            out.row("Used", was.times);
        }
    }
);
