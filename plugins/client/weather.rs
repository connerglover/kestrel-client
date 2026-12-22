// SPDX-License-Identifier: GPL-3.0-only
#![no_std]

kestrel_sdk::plugin!(
    r##"{"id": "weather", "name": "Clear weather", "note": "Hide rain, snow and storms.", "group": "View", "changes": ["rain"]}"##,
    () = (),
    |_, _, out| {
        out.set("rain", 0.);
    }
);
