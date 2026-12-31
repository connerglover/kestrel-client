// SPDX-License-Identifier: GPL-3.0-only
//! Only its description. Sparrow itself does the work, in `crates/sky`.
#![no_std]

kestrel_sdk::plugin!(
    r##"{"id": "sky_diana", "name": "Diana", "note": "Burrows of the Mythological Ritual, where the next one is, rare creatures and what you dug up.", "words": "hypixel skyblock sb griffin burrow mythological inquisitor sphinx spade warp", "versions": ["26.4.1"], "group": "SkyBlock", "screen": {"icon": "trophy", "width": 420, "height": 460}, "reads": ["sky"], "settings": [
    {"id": "burrows", "label": "Mark burrows", "kind": "toggle", "default": true},
    {"id": "guess", "label": "Point to the next burrow", "note": "Hypixel doesn't clearly allow solvers.", "kind": "toggle", "default": false},
    {"id": "near", "label": "Say which warp is closest", "kind": "toggle", "default": true},
    {"id": "warp", "label": "Go to that warp", "kind": "key", "default": 0},
    {"id": "rare", "label": "Say rare creatures", "kind": "toggle", "default": true},
    {"id": "share", "label": "Tell your party where it is", "kind": "key", "default": 0, "needs": ["rare"]},
    {"id": "sphinx", "label": "Answers for the Sphinx", "note": "Hypixel doesn't clearly allow solvers.", "kind": "toggle", "default": false},
    {"id": "pet", "label": "Say when your pet isn't a griffin", "kind": "toggle", "default": true},
    {"id": "since", "label": "Creatures since each rare one", "kind": "toggle", "default": true},
    {"id": "profit", "label": "Profit", "kind": "toggle", "default": true},
    {"id": "span", "label": "Count", "kind": "choice", "default": "This session", "choices": ["This session", "In total"], "needs": ["profit"]},
    {"id": "lines", "label": "Things listed", "kind": "slider", "default": 4.0, "min": 0.0, "max": 20.0, "step": 1.0, "needs": ["profit"]}
]}"##,
    () = (),
    |_, _, _| {}
);
