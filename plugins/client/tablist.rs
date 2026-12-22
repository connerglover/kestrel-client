// SPDX-License-Identifier: GPL-3.0-only
#![no_std]

kestrel_sdk::plugin!(
    r##"{"id": "tablist", "name": "Player list", "note": "Show each player's ping as a number.", "group": "Looks", "changes": ["ping_numbers"]}"##,
    () = (),
    |_, _, out| {
        out.set("ping_numbers", 1.);
    }
);
