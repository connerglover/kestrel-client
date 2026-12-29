// SPDX-License-Identifier: GPL-3.0-only
#![no_std]
use kestrel_sdk::live::Fixed;

const READY: usize = 0;

kestrel_sdk::plugin!(
    r##"{"id": "shield", "name": "Shield", "note": "Whether your shield is ready, up or knocked away by an axe.", "words": "shield disabled cooldown axe stun block 1.9 pvp", "versions": ["26.4.1"], "group": "HUD", "reads": ["duel"], "look": ["size", "back", "color", "shadow"], "settings": [
    {"id": "ready", "label": "Stay visible while it is ready", "kind": "toggle", "default": true}
]}"##,
    () = (),
    |_, g, out| {
        let shield = &g.duel.shield;
        if shield.id == 0 {
            return;
        }
        let waits = g.duel.waits.iter();
        let wait = { waits }.find(|w| w.id == shield.id && w.left > 0.);
        if let Some(w) = wait {
            let left = w.left / w.whole.max(0.05);
            out.item_measure(shield.id, shield.kind, left, Fixed(w.left.into(), 1), "s");
        } else if g.duel.raised != 0 {
            out.item(shield.id, shield.kind, 1., "Up");
        } else if g.on(READY) {
            out.item(shield.id, shield.kind, 1., "Ready");
        }
    }
);
