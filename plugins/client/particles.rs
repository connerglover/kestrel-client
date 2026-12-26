// SPDX-License-Identifier: GPL-3.0-only
#![no_std]

const AMOUNT: usize = 0;
const ALWAYS: usize = 1;
const MAGIC: usize = 2;

kestrel_sdk::plugin!(
    r##"{"id": "particles", "name": "Particles", "note": "More or fewer particles on critical and enchanted hits.", "words": "crits criticals sharpness multiplier", "group": "World", "changes": ["particles", "always_hits"], "settings": [
    {"id": "amount", "label": "Amount", "kind": "slider", "default": 2.0, "min": 0, "max": 10, "step": 1, "unit": "x"},
    {"id": "always", "under": "On every hit", "label": "Critical ones", "note": "Also when the hit wasn't critical, so they no longer tell you.", "kind": "toggle", "default": false},
    {"id": "magic", "label": "Enchanted ones", "kind": "toggle", "default": false}
]}"##,
    () = (),
    |_, g, out| {
        out.set("particles", g.num(AMOUNT));
        out.set("always_hits", g.num(ALWAYS) + 2. * g.num(MAGIC));
    }
);
