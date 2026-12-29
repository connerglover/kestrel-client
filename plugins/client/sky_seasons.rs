// SPDX-License-Identifier: GPL-3.0-only
//! Only its description. Kestrel itself does the work, in `crates/sky`.
#![no_std]

kestrel_sdk::plugin!(
    r##"{"id": "sky_seasons", "name": "Seasons", "note": "Spooky chests, Jerry's Workshop, New Year Cake, bingo and the years of an animal.", "words": "hypixel skyblock sb spooky festival jerry gift reindrake bingo cake raffle halloween winter", "versions": ["26.4.1"], "group": "SkyBlock", "reads": ["sky"], "settings": [
    {"id": "spooky", "label": "Spooky Festival", "kind": "toggle", "default": true},
    {"id": "jerry", "label": "Jerry's Workshop", "kind": "toggle", "default": true},
    {"id": "cake", "label": "New Year Cake", "kind": "toggle", "default": true},
    {"id": "years", "label": "Years with their own event", "kind": "toggle", "default": true},
    {"id": "bingo", "label": "Goals of your bingo card", "kind": "toggle", "default": true}
]}"##,
    () = (),
    |_, _, _| {}
);
