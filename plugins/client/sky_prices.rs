// SPDX-License-Identifier: GPL-3.0-only
//! Only its description. Sparrow itself does the work, in `crates/sky`.
#![no_std]

kestrel_sdk::plugin!(
    r##"{"id": "sky_prices", "name": "Item prices", "note": "What things are worth, below what they say and for whole chests and trades.", "words": "hypixel skyblock sb price bazaar auction bin lowest value networth tooltip craft cost", "versions": ["26.4.1"], "group": "SkyBlock", "on": true, "screen": {"icon": "stats", "width": 460, "height": 420}, "reads": ["sky"], "settings": [
    {"id": "bazaar", "label": "Bazaar", "kind": "toggle", "default": true},
    {"id": "auction", "label": "Lowest auction", "kind": "toggle", "default": true},
    {"id": "usual", "label": "Usual price", "note": "The middle of the last seven days you played", "kind": "toggle", "default": true},
    {"id": "npc", "label": "What a shop pays", "kind": "toggle", "default": true},
    {"id": "craft", "label": "Craft cost", "note": "Buying or making each part, whichever is cheaper", "kind": "toggle", "default": true},
    {"id": "motes", "label": "Motes", "kind": "toggle", "default": true},
    {"id": "star", "label": "Next star", "kind": "toggle", "default": true},
    {"id": "item", "label": "With upgrades", "note": "The item and everything that was put into it", "kind": "toggle", "default": true},
    {"id": "parts", "label": "Upgrades listed", "kind": "slider", "default": 4.0, "min": 0.0, "max": 15.0, "step": 1.0, "needs": ["item"]},
    {"id": "all", "label": "Price of the whole stack", "kind": "toggle", "default": true},
    {"id": "chest", "label": "Worth of an open chest", "kind": "toggle", "default": true},
    {"id": "trade", "label": "Both sides of a trade", "kind": "toggle", "default": true},
    {"id": "lines", "label": "Things listed", "kind": "slider", "default": 6.0, "min": 0.0, "max": 20.0, "step": 1.0},
    {"id": "count", "label": "Count things as", "kind": "choice", "default": "Sell offer", "choices": ["Sell offer", "Selling at once"]},
    {"id": "auctions", "label": "Read the auction house", "note": "About 60 MB each hour, only while you are on SkyBlock", "kind": "toggle", "default": true}
]}"##,
    () = (),
    |_, _, _| {}
);
