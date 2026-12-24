// SPDX-License-Identifier: GPL-3.0-only
#![no_std]

const ARROWS: usize = 0;
const POTIONS: usize = 1;
const SOUP: usize = 2;
const APPLES: usize = 3;
const PEARLS: usize = 4;
const BLOCKS: usize = 5;

kestrel_sdk::plugin!(
    r##"{"id": "supplies", "name": "Supplies", "note": "How many arrows, potions, soups, apples and pearls you carry.", "group": "HUD", "look": ["size", "back", "color", "shadow"], "reads": ["items"], "settings": [
    {"id": "arrows", "label": "Arrows", "kind": "toggle", "default": true},
    {"id": "potions", "label": "Healing potions", "kind": "toggle", "default": true},
    {"id": "soup", "label": "Mushroom stew", "kind": "toggle", "default": true},
    {"id": "apples", "label": "Golden apples", "kind": "toggle", "default": true},
    {"id": "pearls", "label": "Ender pearls", "kind": "toggle", "default": true},
    {"id": "blocks", "label": "Wool", "kind": "toggle", "default": false}
]}"##,
    () = (),
    |_, g, out| {
        let wanted = [
            (ARROWS, 262, false),
            (POTIONS, 373, true),
            (SOUP, 282, false),
            (APPLES, 322, false),
            (PEARLS, 368, false),
            (BLOCKS, 35, false),
        ];
        for (setting, id, healing) in wanted {
            if !g.on(setting) {
                continue;
            }
            let mut kind = 0;
            let mut count = 0;
            for slot in g.items.slots.iter().filter(|s| s.id == id) {
                // Splash potions of healing have these bits set.
                if !healing || slot.kind & 0x400f == 0x4005 {
                    (count, kind) = (count + slot.count, slot.kind);
                }
            }
            if count > 0 {
                out.item(id, kind, 1., count);
            }
        }
    }
);
