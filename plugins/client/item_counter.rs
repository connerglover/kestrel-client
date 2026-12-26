// SPDX-License-Identifier: GPL-3.0-only
#![no_std]

const NONE: usize = 1;

// Only the game can find items by their names, so it counts them. See `wishes` in Extras.java.
kestrel_sdk::plugin!(
    r##"{"id": "item_counter", "name": "Item counter", "note": "How many of any items you carry.", "words": "blocks count wool amount", "group": "HUD", "reads": ["items"], "look": ["size", "back", "color", "shadow"], "settings": [
    {"id": "items", "label": "Items", "note": "Up to eight names with commas between them, such as arrow, light blue wool.", "kind": "text", "default": "golden apple, arrow"},
    {"id": "none", "label": "Show those you have none of", "kind": "toggle", "default": false}
]}"##,
    () = (),
    |_, g, out| {
        for item in g.extra.counted.iter().filter(|i| i.id > 0) {
            if item.count > 0 || g.on(NONE) {
                out.item(item.id, item.kind, 1., item.count);
            }
        }
    }
);
