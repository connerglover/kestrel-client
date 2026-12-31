// SPDX-License-Identifier: GPL-3.0-only
//! Only its description. Sparrow itself does the work, in `crates/sky`.
#![no_std]

kestrel_sdk::plugin!(
    r##"{"id": "sky_bazaar", "name": "Bazaar", "note": "Your orders, when someone beats them, and what the market looks like.", "words": "hypixel skyblock sb order buy sell offer flip outbid price", "versions": ["26.4.1"], "group": "SkyBlock", "screen": {"icon": "stats", "width": 520, "height": 440}, "reads": ["sky"], "settings": [
    {"id": "orders", "label": "Your orders", "note": "As you saw them last in the bazaar", "kind": "toggle", "default": true},
    {"id": "beaten", "label": "Say when an order is beaten", "kind": "toggle", "default": true},
    {"id": "filled", "label": "Say when an order is filled", "kind": "toggle", "default": true},
    {"id": "best", "label": "Best way to sell", "kind": "toggle", "default": true},
    {"id": "traded", "label": "How much is traded", "kind": "toggle", "default": false},
    {"id": "book", "label": "Orders and offers listed", "kind": "slider", "default": 0.0, "min": 0.0, "max": 8.0, "step": 1.0},
    {"id": "limit", "label": "Daily limit", "kind": "toggle", "default": true},
    {"id": "left", "label": "Copy what is left of a cancelled order", "kind": "toggle", "default": true}
]}"##,
    () = (),
    |_, _, _| {}
);
