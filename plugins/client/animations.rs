// SPDX-License-Identifier: GPL-3.0-only
#![no_std]

const PARTS: [&str; 3] = ["old_swing", "old_pose", "old_third"];

kestrel_sdk::plugin!(
    r##"{"id": "animations", "name": "Old animations", "note": "Hands and items the way they looked in 1.7.", "words": "1.7 blockhit block hit swing old sword rod", "group": "View", "changes": ["old_swing", "old_pose", "old_third", "old_items"], "settings": [
    {"id": "swing", "label": "Block hitting", "note": "Your hand swings while you block, eat, drink or draw a bow, also while you break a block.", "kind": "toggle", "default": true},
    {"id": "pose", "label": "Items in your hand", "note": "Held at the place and angle of 1.7.", "kind": "toggle", "default": true},
    {"id": "third", "label": "Items in third person", "note": "The same for every player you see, with the old blocking arm.", "kind": "toggle", "default": true},
    {"id": "tools", "under": "Items", "label": "Swords and tools", "kind": "toggle", "default": true},
    {"id": "bows", "label": "Bows", "kind": "toggle", "default": true},
    {"id": "rods", "label": "Fishing rods", "kind": "toggle", "default": true},
    {"id": "food", "label": "Food", "kind": "toggle", "default": true},
    {"id": "potions", "label": "Potions", "kind": "toggle", "default": true},
    {"id": "carpets", "label": "Carpets", "note": "1.7 held them so low that you hardly saw them.", "kind": "toggle", "default": false, "versions": ["1.8.9"]},
    {"id": "others", "label": "Other flat items", "kind": "toggle", "default": true}
]}"##,
    () = (),
    |_, g, out| {
        for (at, part) in PARTS.into_iter().enumerate() {
            out.set(part, g.num(at));
        }
        // In the order of `kind` in Old.java.
        let bit = |n: usize| if g.on(PARTS.len() + n) { 1 << n } else { 0 };
        let items: i32 = (0..7).map(bit).sum();
        out.set("old_items", items as f32);
    }
);
