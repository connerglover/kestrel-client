// SPDX-License-Identifier: GPL-3.0-only
#![no_std]

const HALF: usize = 0;

kestrel_sdk::plugin!(
    r##"{"id": "clock", "name": "Clock", "note": "The time where you live.", "words": "time real watch hour", "group": "HUD", "settings": [
    {"id": "half", "label": "Use AM and PM", "kind": "toggle", "default": true}
]}"##,
    () = (),
    |_, g, out| {
        let a = &g.always;
        let zero = if a.minute < 10 { "0" } else { "" };
        if g.on(HALF) {
            let hour = if a.hour % 12 == 0 { 12 } else { a.hour % 12 };
            let half = if a.hour < 12 { "AM" } else { "PM" };
            out.row("Time", format_args!("{hour}:{zero}{} {half}", a.minute));
        } else {
            out.row("Time", format_args!("{}:{zero}{}", a.hour, a.minute));
        }
    }
);
