// SPDX-License-Identifier: GPL-3.0-only
//! Only its description. Sparrow itself does the work, in `crates/sky`.
#![no_std]

kestrel_sdk::plugin!(
    r##"{"id": "sky_fishing", "name": "Fishing", "note": "When something bites, rare sea creatures, trophy fish, bait, and what all of it is worth.", "words": "hypixel skyblock sb sea creature trophy lava rod hook bait hotspot shark totem", "versions": ["26.4.1"], "group": "SkyBlock", "screen": {"icon": "stats", "width": 460, "height": 440}, "reads": ["sky"], "settings": [
    {"id": "hook", "label": "Time above the hook", "kind": "toggle", "default": true},
    {"id": "bite", "label": "Ring when something bites", "kind": "toggle", "default": true},
    {"id": "rare", "label": "Say rare sea creatures", "kind": "toggle", "default": true},
    {"id": "mark", "label": "Mark rare sea creatures you see", "kind": "toggle", "default": true},
    {"id": "share", "label": "How far loot is shared", "kind": "toggle", "default": false},
    {"id": "barn", "label": "Say that yours wait for", "note": "0 is off.", "kind": "slider", "default": 5.0, "min": 0.0, "max": 10.0, "step": 1.0, "unit": " min"},
    {"id": "bait", "label": "Bait", "kind": "toggle", "default": true},
    {"id": "trophies", "label": "Trophy fish", "kind": "toggle", "default": true},
    {"id": "spots", "label": "Mark hotspots", "kind": "toggle", "default": true},
    {"id": "totems", "label": "Totems of Corruption", "kind": "toggle", "default": true},
    {"id": "weather", "label": "Rain", "kind": "toggle", "default": true},
    {"id": "since", "label": "Catches since each rare one", "kind": "toggle", "default": false},
    {"id": "profit", "label": "Profit", "kind": "toggle", "default": true},
    {"id": "span", "label": "Count", "kind": "choice", "default": "This session", "choices": ["This session", "In total"], "needs": ["profit"]},
    {"id": "lines", "label": "Things listed", "kind": "slider", "default": 4.0, "min": 0.0, "max": 20.0, "step": 1.0, "needs": ["profit"]}
]}"##,
    () = (),
    |_, _, _| {}
);
