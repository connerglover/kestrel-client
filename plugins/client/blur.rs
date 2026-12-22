// SPDX-License-Identifier: GPL-3.0-only
#![no_std]

const AMOUNT: usize = 0;

kestrel_sdk::plugin!(
    r##"{"id": "blur", "name": "Motion blur", "note": "Blend each frame into the next.", "group": "View", "changes": ["blur"], "settings": [
    {"id": "amount", "label": "Amount", "kind": "slider", "default": 40.0, "min": 5, "max": 90, "step": 5, "unit": "%"}
]}"##,
    () = (),
    |_, g, out| {
        out.set("blur", g.num(AMOUNT) / 100.);
    }
);
