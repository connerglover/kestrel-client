// SPDX-License-Identifier: GPL-3.0-only
//! Only its description. Sparrow itself does the work, in `crates/sky`.
#![no_std]

kestrel_sdk::plugin!(
    r##"{"id": "sky_look", "name": "Item look", "note": "Your own name, picture, color, trim and shine for your items. Only you see it.", "words": "hypixel skyblock sb custom rename skin dye model glint armor", "versions": ["26.4.1"], "group": "SkyBlock", "screen": {"icon": "star", "width": 420, "height": 360}, "reads": ["sky"], "settings": [

]}"##,
    () = (),
    |_, _, _| {}
);
