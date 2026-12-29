// SPDX-License-Identifier: GPL-3.0-only
//! Only its description. Kestrel itself does the work, in `crates/sky`.
#![no_std]

kestrel_sdk::plugin!(
    r##"{"id": "sky_bosses", "name": "SkyBlock bosses", "note": "Health of bosses, dragons, Arachne, zealots, ghosts and the bosses of the Crimson Isle.", "words": "hypixel skyblock sb dragon arachne broodmother zealot ghost ashfang bladesoul endstone protector bestiary", "versions": ["26.4.1"], "group": "SkyBlock", "screen": {"icon": "shield", "width": 420, "height": 420}, "reads": ["sky"], "settings": [
    {"id": "health", "label": "Health", "kind": "toggle", "default": true},
    {"id": "damage", "label": "Damage in a second", "kind": "toggle", "default": true},
    {"id": "mark", "label": "Mark bosses", "kind": "toggle", "default": true},
    {"id": "spiders", "label": "Arachne and Broodmother", "kind": "toggle", "default": true},
    {"id": "end", "label": "Dragons, zealots and the protector", "kind": "toggle", "default": true},
    {"id": "weight", "label": "How well you did against a dragon", "kind": "toggle", "default": true, "needs": ["end"]},
    {"id": "ghosts", "label": "Ghosts", "kind": "toggle", "default": true},
    {"id": "nether", "label": "When bosses of the Crimson Isle return", "kind": "toggle", "default": true},
    {"id": "ashfang", "label": "Ashfang", "kind": "toggle", "default": true},
    {"id": "bestiary", "label": "Progress in the bestiary", "kind": "toggle", "default": true},
    {"id": "span", "label": "Count", "kind": "choice", "default": "This session", "choices": ["This session", "In total"]},
    {"id": "lines", "label": "Things listed", "kind": "slider", "default": 4.0, "min": 0.0, "max": 20.0, "step": 1.0}
]}"##,
    () = (),
    |_, _, _| {}
);
