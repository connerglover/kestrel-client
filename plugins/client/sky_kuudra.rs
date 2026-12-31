// SPDX-License-Identifier: GPL-3.0-only
//! Only its description. Sparrow itself does the work, in `crates/sky`.
#![no_std]

kestrel_sdk::plugin!(
    r##"{"id": "sky_kuudra", "name": "Kuudra", "note": "Supplies, pearls, the ballista, Kuudra's health, and how long each phase took.", "words": "hypixel skyblock sb crimson isle nether elle ballista stun supply pearl tentacle", "versions": ["26.4.1"], "group": "SkyBlock", "look": ["size", "back"], "reads": ["sky"], "settings": [
    {"id": "piles", "label": "Where supplies are missing", "kind": "toggle", "default": true},
    {"id": "supplies", "label": "Mark supplies in the lava", "note": "Also through walls. Hypixel doesn't clearly allow that.", "kind": "toggle", "default": false},
    {"id": "pearls", "label": "Where to aim pearls", "note": "Hypixel doesn't clearly allow solvers.", "kind": "toggle", "default": false},
    {"id": "build", "label": "Progress of the ballista", "kind": "toggle", "default": true},
    {"id": "stun", "label": "Say to go to stun at", "note": "0 is off.", "kind": "slider", "default": 80.0, "min": 0.0, "max": 100.0, "step": 5.0, "unit": "%"},
    {"id": "stunned", "label": "Say who stunned", "kind": "toggle", "default": true},
    {"id": "fuel", "label": "Mark fuel", "kind": "toggle", "default": true},
    {"id": "health", "label": "Kuudra's health", "kind": "toggle", "default": true},
    {"id": "poison", "label": "Say when arrow poison runs out", "kind": "toggle", "default": true},
    {"id": "times", "label": "Time of each phase", "kind": "toggle", "default": true},
    {"id": "team", "label": "Health of your team", "kind": "toggle", "default": false}
]}"##,
    () = (),
    |_, _, _| {}
);
