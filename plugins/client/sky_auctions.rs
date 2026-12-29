// SPDX-License-Identifier: GPL-3.0-only
//! Only its description. Kestrel itself does the work, in `crates/sky`.
#![no_std]

kestrel_sdk::plugin!(
    r##"{"id": "sky_auctions", "name": "Auction house", "note": "Search everything that is for sale, see what sold, and what is cheap.", "words": "hypixel skyblock sb ah bin auction search sold outbid accessory magical power", "versions": ["26.4.1"], "group": "SkyBlock", "screen": {"icon": "stats", "width": 520, "height": 560}, "reads": ["sky"], "settings": [
    {"id": "sold", "label": "Say when something sells", "kind": "toggle", "default": true},
    {"id": "outbid", "label": "Say when someone bids more", "kind": "toggle", "default": true},
    {"id": "colors", "label": "Color sold and expired auctions", "kind": "toggle", "default": true},
    {"id": "under", "label": "Color yours when others ask less", "kind": "toggle", "default": true},
    {"id": "cheap", "label": "Color cheap auctions", "kind": "toggle", "default": true},
    {"id": "total", "label": "Coins to collect", "kind": "toggle", "default": true},
    {"id": "points", "label": "Coins for a point of power", "note": "For accessories", "kind": "toggle", "default": true},
    {"id": "copy", "label": "Copy a price to sell for", "kind": "key", "default": 0}
]}"##,
    () = (),
    |_, _, _| {}
);
