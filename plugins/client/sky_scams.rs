// SPDX-License-Identifier: GPL-3.0-only
//! Only its description. Sparrow itself does the work, in `crates/sky`.
#![no_std]

kestrel_sdk::plugin!(
    r##"{"id": "sky_scams", "name": "Scam warnings", "note": "Warns you about typical scams, and before you use /coopadd.", "words": "hypixel skyblock sb scam coop phishing link safety", "versions": ["26.4.1"], "group": "SkyBlock", "reads": ["sky"], "settings": [
    {"id": "color", "label": "Color messages like that", "kind": "toggle", "default": true},
    {"id": "public", "label": "Also in public chat", "kind": "toggle", "default": true},
    {"id": "loud", "label": "Also in the middle", "kind": "toggle", "default": false}
]}"##,
    () = (),
    |_, _, _| {}
);
