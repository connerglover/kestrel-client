// SPDX-License-Identifier: GPL-3.0-only
#![no_std]

const ROWS: usize = 0;
const HIDE: usize = 1;

kestrel_sdk::plugin!(
    r##"{"id": "inventory", "name": "Inventory", "note": "Your bag while you play.", "words": "backpack bag items storage", "group": "HUD", "look": ["size", "back"], "reads": ["items"], "settings": [
    {"id": "rows", "label": "Rows", "kind": "choice", "default": "Bag", "choices": ["Bag", "Bag and hotbar"]},
    {"id": "hide", "label": "Hide empty slots", "kind": "toggle", "default": false}
]}"##,
    () = (),
    |_, g, out| {
        // The hotbar comes first in the game and last on the screen.
        let (hotbar, bag) = g.items.slots.split_at(9);
        let hotbar = if g.choice(ROWS) == 1 { hotbar } else { &[] };
        for slot in bag.iter().chain(hotbar) {
            if slot.id != 0 || !g.on(HIDE) {
                out.slot(slot.id, slot.kind, slot.count);
            }
        }
    }
);
