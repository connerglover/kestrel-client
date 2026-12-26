// SPDX-License-Identifier: GPL-3.0-only
#![no_std]
use kestrel_sdk::live::Fixed;

kestrel_sdk::plugin!(
    r##"{"id": "food", "name": "Food detail", "note": "Your hidden saturation, which is used up before hunger.", "words": "saturation appleskin hunger", "group": "HUD", "reads": ["player"]}"##,
    () = (),
    |_, g, out| {
        out.row("Saturation", Fixed(g.player.saturation.into(), 1));
    }
);
