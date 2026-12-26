// SPDX-License-Identifier: GPL-3.0-only
#![no_std]

kestrel_sdk::plugin!(
    r##"{"id": "memory", "name": "Memory", "note": "How much memory the game uses.", "words": "ram usage", "group": "HUD", "unit": "%"}"##,
    () = (),
    |_, g, out| {
        out.measure(None, "Memory", g.always.memory * 100 / g.always.memory_most.max(1), "%");
    }
);
