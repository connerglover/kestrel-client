// SPDX-License-Identifier: GPL-3.0-only
#![no_std]

const KINDS: usize = 7;

kestrel_sdk::plugin!(
    r##"{"id": "gestures", "name": "Third person animations", "note": "What players do shows on their arms and legs, for everyone you see.", "words": "not enough animations nea eating map ladder rowing horse reins pose", "group": "View", "on": true, "changes": ["limbs", "limbs_glide"], "settings": [
    {"id": "eat", "label": "Eating and drinking", "note": "The hand goes to the mouth.", "kind": "toggle", "default": true},
    {"id": "map", "label": "Maps", "note": "Held in both hands, with what is on them if the server showed you the map.", "kind": "toggle", "default": true},
    {"id": "climb", "label": "Ladders and vines", "note": "Hands and feet climb, and the body faces the ladder.", "kind": "toggle", "default": true},
    {"id": "horse", "label": "Horses", "note": "The hands hold the reins.", "kind": "toggle", "default": true},
    {"id": "boat", "label": "Boats", "note": "The arms row while the boat moves.", "kind": "toggle", "default": true},
    {"id": "look", "label": "Compass and clock", "note": "Held up to look at.", "kind": "toggle", "default": true},
    {"id": "turn", "label": "Body turns with bows and blocking", "kind": "toggle", "default": true},
    {"id": "glide", "under": "Movement", "label": "Change of pose", "note": "How long arms and legs take from one pose to the next. At 0 they jump.", "kind": "slider", "default": 150.0, "min": 0, "max": 400, "step": 10, "unit": " ms"}
]}"##,
    () = (),
    |_, g, out| {
        // In the order of the bits in Limbs.java.
        let bit = |n: usize| if g.on(n) { 1 << n } else { 0 };
        let kinds: i32 = (0..KINDS).map(bit).sum();
        out.set("limbs", kinds as f32);
        out.set("limbs_glide", g.num(KINDS));
    }
);
