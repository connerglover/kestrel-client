// SPDX-License-Identifier: GPL-3.0-only
//! Only its description. Sparrow itself does the work, in `crates/sky`.
#![no_std]

kestrel_sdk::plugin!(
    r##"{"id": "sky_profiles", "name": "Player profiles", "note": "Skills, slayers, dungeons, worth, pets and missing accessories of any player.", "words": "hypixel skyblock sb profile viewer pv networth stats skill average accessories inspect", "versions": ["26.4.1"], "group": "SkyBlock", "screen": {"icon": "player", "width": 520, "height": 560}, "reads": ["sky"], "settings": [
    {"id": "see", "label": "Look up who you look at", "kind": "key", "default": 0}
]}"##,
    () = (),
    |_, _, _| {}
);
