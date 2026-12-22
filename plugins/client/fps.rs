// SPDX-License-Identifier: GPL-3.0-only
#![no_std]

kestrel_sdk::plugin!(
    r##"{"id": "fps", "name": "FPS counter", "note": "Frames drawn each second.", "group": "HUD", "on": true}"##,
    () = (),
    |_, g, out| {
        out.row("FPS", g.always.fps);
    }
);
