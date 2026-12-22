// SPDX-License-Identifier: GPL-3.0-only
#![no_std]

const RIGHT: usize = 0;
struct Clicks {
    /// When the latest clicks of each button came.
    times: [[i32; 32]; 2],
    next: [usize; 2],
    last: [i32; 2],
    begun: bool,
}

kestrel_sdk::plugin!(
    r##"{"id": "cps", "name": "Clicks per second", "note": "How fast you click with each button.", "group": "HUD", "reads": ["keys"], "settings": [
    {"id": "right", "label": "Count the right button too", "kind": "toggle", "default": true}
]}"##,
    Clicks = Clicks {
        times: [[0; 32]; 2],
        next: [0; 2],
        last: [0; 2],
        begun: false
    },
    |s, g, out| {
        let clicks = [g.keys.attacks, g.keys.uses];
        for (side, total) in clicks.iter().enumerate() {
            let new = (*total - s.last[side]).clamp(0, 8);
            s.last[side] = *total;
            for _ in 0..if s.begun { new } else { 0 } {
                s.times[side][s.next[side]] = g.always.now;
                s.next[side] = (s.next[side] + 1) % 32;
            }
        }
        s.begun = true;
        let count = |side: usize| {
            s.times[side]
                .iter()
                .filter(|t| **t != 0 && g.always.now - **t < 1000)
                .count()
        };
        if g.on(RIGHT) {
            out.row("CPS", format_args!("{} | {}", count(0), count(1)));
        } else {
            out.row("CPS", count(0));
        }
    }
);
