// SPDX-License-Identifier: GPL-3.0-only
#![no_std]

kestrel_sdk::plugin!(
    r##"{"id": "counter", "name": "Counter", "note": "Counts whatever you like.", "words": "count number tally",
         "group": "Pause menu", "sizes": ["small"]}"##,
    u32 = 0,
    |count, g, out| {
        if g.clicked("Add") {
            *count += 1;
        }
        if g.clicked("Clear") {
            *count = 0;
        }
        out.row("", *count);
        out.button("Add");
        out.button("Clear");
    }
);
