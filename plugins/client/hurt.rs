// SPDX-License-Identifier: GPL-3.0-only
#![no_std]

const AMOUNT: usize = 0;

kestrel_sdk::plugin!(
    r##"{"id": "hurt", "name": "Hurt shake", "note": "Lower how much the view tilts when you are hit.", "group": "View", "changes": ["hurt_shake"], "settings": [
    {"id": "amount", "label": "Tilt", "kind": "slider", "default": 0.0, "min": 0, "max": 100, "step": 5, "unit": "%"}
]}"##,
    () = (),
    |_, g, out| {
        out.set("hurt_shake", g.num(AMOUNT) / 100.);
    }
);
