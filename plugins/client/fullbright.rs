// SPDX-License-Identifier: GPL-3.0-only
#![no_std]

const AMOUNT: usize = 0;

kestrel_sdk::plugin!(
    r##"{"id": "fullbright", "name": "Fullbright", "note": "See in the dark as if it were day.", "group": "View", "changes": ["bright"], "settings": [
    {"id": "amount", "label": "Amount", "kind": "slider", "default": 100.0, "min": 10, "max": 100, "step": 5, "unit": "%"}
]}"##,
    () = (),
    |_, g, out| {
        out.set("bright", g.num(AMOUNT) / 100.);
    }
);
