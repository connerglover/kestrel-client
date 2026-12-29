// SPDX-License-Identifier: GPL-3.0-only
#![no_std]

const AMOUNT: usize = 0;
const SIDE: usize = 1;

kestrel_sdk::plugin!(
    r##"{"id": "hurt", "name": "Hurt shake", "note": "How the view tilts when you are hit.", "words": "damage tilt hurtcam hurt cam shake no", "group": "View", "changes": ["hurt_shake", "tilt_side"], "settings": [
    {"id": "amount", "label": "Tilt", "kind": "slider", "default": 0.0, "min": 0, "max": 100, "step": 5, "unit": "%"},
    {"id": "side", "label": "Tilt towards the hit", "note": "Minecraft always tilts to the same side.", "kind": "toggle", "default": false, "versions": ["1.8.9"]}
]}"##,
    () = (),
    |_, g, out| {
        out.set("hurt_shake", g.num(AMOUNT) / 100.);
        out.set("tilt_side", g.num(SIDE));
    }
);
