// SPDX-License-Identifier: GPL-3.0-only
#![no_std]

const AMOUNT: usize = 0;

kestrel_sdk::plugin!(
    r##"{"id": "particles", "name": "Particles", "note": "More or fewer particles on critical and enchanted hits.", "group": "World", "changes": ["particles"], "settings": [
    {"id": "amount", "label": "Amount", "kind": "slider", "default": 2.0, "min": 0, "max": 10, "step": 1, "unit": "x"}
]}"##,
    () = (),
    |_, g, out| {
        out.set("particles", g.num(AMOUNT));
    }
);
