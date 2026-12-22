// SPDX-License-Identifier: GPL-3.0-only
#![no_std]

kestrel_sdk::plugin!(
    r##"{"id": "memory", "name": "Memory", "note": "How much memory the game uses.", "group": "HUD"}"##,
    () = (),
    |_, g, out| {
        out.row(
            "Memory",
            format_args!("{}%", g.always.memory * 100 / g.always.memory_most.max(1)),
        );
    }
);
