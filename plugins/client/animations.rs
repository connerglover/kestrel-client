// SPDX-License-Identifier: GPL-3.0-only
#![no_std]

kestrel_sdk::plugin!(
    r##"{"id": "animations", "name": "Old animations", "note": "Swing, block and eat the way it looked in 1.7.", "group": "View", "changes": ["old_swing"]}"##,
    () = (),
    |_, _, out| {
        out.set("old_swing", 1.);
    }
);
