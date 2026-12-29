// SPDX-License-Identifier: GPL-3.0-only
//! Only its description. Kestrel itself does the work, in `crates/sky`.
#![no_std]

kestrel_sdk::plugin!(
    r##"{"id": "sky_guard", "name": "Item guard", "note": "Keeps you from dropping, selling or overpaying by mistake. It only stops clicks, and never makes one more.", "words": "hypixel skyblock sb lock slot protect bind drop sell salvage locking binding", "versions": ["26.4.1"], "group": "SkyBlock", "reads": ["sky"], "settings": [
    {"id": "lock", "label": "Lock the slot under the mouse", "kind": "key", "default": 0},
    {"id": "protect", "label": "Protect the item under the mouse", "kind": "key", "default": 0},
    {"id": "bind", "label": "Tie two slots together", "note": "Press it on both. Shift and a click then changes their places.", "kind": "key", "default": 0},
    {"id": "show", "label": "Color locked and tied slots", "kind": "toggle", "default": true},
    {"id": "tint", "label": "Color of tied slots", "kind": "color", "default": "#5599ff"},
    {"id": "rare", "label": "Ask before you drop or sell rare items", "note": "The same click again within four seconds is let through.", "kind": "toggle", "default": true},
    {"id": "least", "label": "Ask above", "note": "0 asks for nothing by its price.", "kind": "slider", "default": 1.0, "min": 0.0, "max": 100.0, "step": 0.5, "unit": "M coins"},
    {"id": "far", "label": "Ask when a price is off by", "note": "Compared with the bazaar and the lowest auction. 0 never asks.", "kind": "slider", "default": 50.0, "min": 0.0, "max": 300.0, "step": 5.0, "unit": "%"}
]}"##,
    () = (),
    |_, _, _| {}
);
