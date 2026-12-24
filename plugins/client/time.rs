// SPDX-License-Identifier: GPL-3.0-only
#![no_std]

const WHEN: usize = 0;
const EXACT: usize = 1;

kestrel_sdk::plugin!(
    r##"{"id": "time", "name": "Time changer", "note": "Pick the time of day you see. The world keeps its own.", "group": "World", "changes": ["time"], "settings": [
    {"id": "when", "label": "Time", "kind": "choice", "default": "Morning", "choices": ["Morning", "Noon", "Sunset", "Midnight", "Sunrise", "Exact"]},
    {"id": "exact", "label": "Exact hour", "kind": "slider", "default": 6.0, "min": 0, "max": 24, "step": 0.5, "unit": "", "note": "Used when the time is Exact. 0 is sunrise and 6 is noon."}
]}"##,
    () = (),
    |_, g, out| {
        let time = [1000., 6000., 12500., 18000., 23000.];
        if g.choice(WHEN) == 5 {
            out.set("time", g.num(EXACT) * 1000.);
        } else {
            out.set("time", time[g.choice(WHEN).min(4)]);
        }
    }
);
