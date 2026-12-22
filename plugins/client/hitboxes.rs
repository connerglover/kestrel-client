// SPDX-License-Identifier: GPL-3.0-only
#![no_std]

kestrel_sdk::plugin!(
    r##"{"id": "hitboxes", "name": "Hitboxes", "note": "Show the box around every creature, like F3 and B.", "group": "Looks", "changes": ["hitboxes"]}"##,
    () = (),
    |_, _, out| {
        out.set("hitboxes", 1.);
    }
);
