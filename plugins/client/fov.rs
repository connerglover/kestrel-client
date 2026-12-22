// SPDX-License-Identifier: GPL-3.0-only
#![no_std]

kestrel_sdk::plugin!(
    r##"{"id": "fov", "name": "Steady view", "note": "Stop sprinting, Speed and bows from changing your field of view.", "group": "View", "changes": ["fov_steady"]}"##,
    () = (),
    |_, _, out| {
        out.set("fov_steady", 1.);
    }
);
