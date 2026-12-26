// SPDX-License-Identifier: GPL-3.0-only
#![no_std]

kestrel_sdk::plugin!(
    r##"{"id": "capes", "name": "Wavy capes", "note": "Capes move like cloth instead of a stiff board.", "words": "cloak cloth physics", "group": "View", "changes": ["cape_wave"], "settings": [
    {"id": "wave", "label": "How much", "kind": "slider", "default": 100.0, "min": 20, "max": 200, "step": 10, "unit": "%"}
]}"##,
    () = (),
    |_, g, out| {
        out.set("cape_wave", g.num(0) / 100.);
    }
);
