// SPDX-License-Identifier: GPL-3.0-only
#![no_std]

const TIME: usize = 0;
const HALF: usize = 1;

kestrel_sdk::plugin!(
    r##"{"id": "day", "name": "World day", "note": "Days since the world began.", "words": "days counter age", "group": "HUD", "reads": ["world"], "settings": [
    {"id": "time", "label": "Time of day there", "kind": "toggle", "default": false},
    {"id": "half", "label": "Use AM and PM", "kind": "toggle", "default": true, "needs": ["time"]}
]}"##,
    () = (),
    |_, g, out| {
        out.row("Day", g.world.age / 24000 + 1);
        if g.on(TIME) {
            // Days begin at six in the morning.
            let minutes = (g.world.time * 60 / 1000 + 360) % 1440;
            let (hour, minute) = (minutes / 60, minutes % 60);
            if g.on(HALF) {
                let half = if hour < 12 { "AM" } else { "PM" };
                let hour = if hour % 12 == 0 { 12 } else { hour % 12 };
                out.row("", format_args!("{hour}:{minute:02} {half}"));
            } else {
                out.row("", format_args!("{hour}:{minute:02}"));
            }
        }
    }
);
