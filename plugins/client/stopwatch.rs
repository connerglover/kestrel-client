// SPDX-License-Identifier: GPL-3.0-only
#![no_std]
use kestrel_sdk::live::Clock;
const KEY: usize = 0;
struct Watch {
    /// 0 is clear, 1 is running and 2 is stopped.
    state: u8,
    start: i32,
    total: i32,
    down: bool,
}

kestrel_sdk::plugin!(
    r##"{"id": "stopwatch", "name": "Stopwatch", "note": "Starts, stops and clears with one key.", "words": "timer chronometer speedrun", "group": "HUD", "nameless": true, "look": ["size", "word", "back", "color", "shadow"], "settings": [
    {"id": "key", "label": "Key", "kind": "key", "default": 25}
]}"##,
    Watch = Watch {
        state: 0,
        start: 0,
        total: 0,
        down: false
    },
    |s, g, out| {
        let down = g.held(KEY);
        if down && !s.down {
            s.state = (s.state + 1) % 3;
            match s.state {
                1 => s.start = g.always.now,
                2 => s.total = g.always.now - s.start,
                _ => s.total = 0,
            }
        }
        s.down = down;
        let total = if s.state == 1 {
            g.always.now - s.start
        } else {
            s.total
        };
        let tenth = total / 100 % 10;
        out.row("Stopwatch", format_args!("{}.{tenth}", Clock(total / 1000)));
    }
);
