// SPDX-License-Identifier: GPL-3.0-only
#![no_std]
use kestrel_sdk::live::Fixed;

const SHIELD: usize = 0;

kestrel_sdk::plugin!(
    r##"{"id": "waits", "name": "Item cooldowns", "note": "How long until you can use an item again.", "words": "timer pearl ender pearl wind charge chorus shield cooldown", "versions": ["26.4.1"], "group": "HUD", "unit": "s", "reads": ["duel"], "look": ["size", "back", "color", "shadow"], "settings": [
    {"id": "shield", "label": "Shield too", "kind": "toggle", "default": true}
]}"##,
    () = (),
    |_, g, out| {
        for w in g.duel.waits.iter().filter(|w| w.id != 0 && w.left > 0.) {
            if w.id != g.duel.shield.id || g.on(SHIELD) {
                let left = w.left / w.whole.max(0.05);
                out.item_measure(w.id, w.kind, left, Fixed(w.left.into(), 1), "s");
            }
        }
    }
);
