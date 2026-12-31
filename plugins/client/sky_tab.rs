// SPDX-License-Identifier: GPL-3.0-only
//! Only its description. Sparrow itself does the work, in `crates/sky`.
#![no_std]

kestrel_sdk::plugin!(
    r##"{"id": "sky_tab", "name": "Tab widgets", "note": "Blocks of SkyBlock's player list on the HUD, and its people in the order you like.", "words": "hypixel skyblock sb player list widget tablist info sort", "versions": ["26.4.1"], "group": "SkyBlock", "screen": {"icon": "stats", "width": 460, "height": 420}, "reads": ["sky"], "settings": [
    {"id": "lines", "label": "Lines of each block", "note": "Open the plugin's screen to choose the blocks.", "kind": "slider", "default": 8.0, "min": 1.0, "max": 30.0, "step": 1.0, "unit": ""},
    {"id": "heads", "label": "Names of the blocks", "kind": "toggle", "default": true},
    {"id": "people", "label": "People on the server", "kind": "toggle", "default": false},
    {"id": "sort", "label": "In order of", "kind": "choice", "default": "Level", "choices": ["Level", "Name", "As they are"], "needs": ["people"]},
    {"id": "count", "label": "People listed", "kind": "slider", "default": 10.0, "min": 1.0, "max": 40.0, "step": 1.0, "needs": ["people"]}
]}"##,
    () = (),
    |_, _, _| {}
);
