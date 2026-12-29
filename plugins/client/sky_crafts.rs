// SPDX-License-Identifier: GPL-3.0-only
//! Only its description. Kestrel itself does the work, in `crates/sky`.
#![no_std]

kestrel_sdk::plugin!(
    r##"{"id": "sky_crafts", "name": "Craft helper", "note": "What is still missing to make something, from everything you own, and what minions earn.", "words": "hypixel skyblock sb recipe tree forge minion profit goal materials", "versions": ["26.4.1"], "group": "SkyBlock", "screen": {"icon": "check", "width": 520, "height": 520}, "reads": ["sky"], "settings": [
    {"id": "goal", "label": "What you want", "kind": "toggle", "default": true},
    {"id": "lines", "label": "Missing parts listed", "kind": "slider", "default": 6.0, "min": 0.0, "max": 20.0, "step": 1.0},
    {"id": "cost", "label": "Cost of the rest", "kind": "toggle", "default": true},
    {"id": "bazaar", "label": "Stop at what the bazaar sells", "kind": "toggle", "default": true},
    {"id": "minions", "label": "What minions earn", "kind": "toggle", "default": true}
]}"##,
    () = (),
    |_, _, _| {}
);
