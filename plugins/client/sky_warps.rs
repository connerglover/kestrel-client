// SPDX-License-Identifier: GPL-3.0-only
//! Only its description. Kestrel itself does the work, in `crates/sky`.
#![no_std]

kestrel_sdk::plugin!(
    r##"{"id": "sky_warps", "name": "Warps and map", "note": "Every warp, a map of the island you are on, and the way to any place or person.", "words": "hypixel skyblock sb travel map npc portal guide path navigation island find", "versions": ["26.4.1"], "group": "SkyBlock", "screen": {"icon": "world", "width": 480, "height": 560}, "reads": ["sky"], "settings": [
    {"id": "map", "label": "Map", "kind": "toggle", "default": true},
    {"id": "wide", "label": "Large map", "kind": "toggle", "default": false, "needs": ["map"]},
    {"id": "reach", "label": "Blocks to its edge", "kind": "slider", "default": 60.0, "min": 20.0, "max": 200.0, "step": 10.0, "unit": "blocks", "needs": ["map"]},
    {"id": "people", "label": "People", "kind": "toggle", "default": true, "needs": ["map"]},
    {"id": "portals", "label": "Portals and warps", "kind": "toggle", "default": true, "needs": ["map"]},
    {"id": "open", "label": "Open the list", "kind": "key", "default": 0},
    {"id": "warp", "label": "Warp close to where you go", "kind": "key", "default": 0}
]}"##,
    () = (),
    |_, _, _| {}
);
