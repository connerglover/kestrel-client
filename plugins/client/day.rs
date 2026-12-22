// SPDX-License-Identifier: GPL-3.0-only
#![no_std]

kestrel_sdk::plugin!(
    r##"{"id": "day", "name": "World day", "note": "Days since the world began.", "group": "HUD", "reads": ["world"]}"##,
    () = (),
    |_, g, out| {
        out.row("Day", g.world.age / 24000 + 1);
    }
);
