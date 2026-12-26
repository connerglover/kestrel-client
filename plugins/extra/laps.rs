// SPDX-License-Identifier: GPL-3.0-only
#![no_std]
use kestrel_sdk::live::{Clock, GOOD};
const BEST: usize = 0;
const LAPS: usize = 30;

struct Laps {
    running: bool,
    /// When it started, and what had passed before. In milliseconds.
    start: i32,
    before: i32,
    laps: [i32; LAPS],
    count: usize,
}
const NEW: Laps = Laps {
    running: false,
    start: 0,
    before: 0,
    laps: [0; LAPS],
    count: 0,
};
/// A time with tenths of a second.
struct Time(i32);
impl core::fmt::Display for Time {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "{}.{}", Clock(self.0 / 1000), self.0 / 100 % 10)
    }
}

kestrel_sdk::plugin!(
    r##"{"id": "laps", "name": "Laps", "note": "A stopwatch that keeps each lap.", "words": "timer split speedrun", "group": "Pause menu", "author": "Kestrel examples", "version": "1.0",
    "sizes": ["small", "wide"], "screen": {"icon": "clock", "width": 400, "height": 470, "key": "open"}, "settings": [
    {"id": "best", "label": "Mark the fastest lap", "kind": "toggle", "default": true},
    {"id": "open", "label": "Key for its screen", "kind": "key", "default": 38}
]}"##,
    Laps = NEW,
    |s, g, out| {
        let now = g.always.now;
        if g.clicked("Start") {
            (s.running, s.start) = (true, now);
        }
        let time = s.before + if s.running { now - s.start } else { 0 };
        if g.clicked("Stop") {
            (s.running, s.before) = (false, time);
        }
        if g.clicked("Lap") && s.count < LAPS {
            s.laps[s.count] = time - s.laps[..s.count].iter().sum::<i32>();
            s.count += 1;
        }
        if g.clicked("Clear") {
            *s = NEW;
        }
        let time = if s.running { time } else { s.before };
        // The same for the widget and the screen.
        for screen in [false, true] {
            if screen {
                if !g.open() {
                    return;
                }
                out.screen();
            }
            out.huge(Time(time));
            out.main_button(if s.running { "Stop" } else { "Start" });
            if s.running {
                out.button("Lap");
            } else if time > 0 {
                out.button("Clear");
            }
        }
        let laps = &s.laps[..s.count];
        if laps.is_empty() {
            out.nothing("Laps show up here.");
            return;
        }
        let best = laps.iter().min().copied().unwrap_or(0);
        out.head(&[&"Lap", &"Time"]);
        for (i, lap) in laps.iter().enumerate().rev() {
            let marked = g.on(BEST) && laps.len() > 1 && *lap == best;
            let name = format_args!("Lap {}", i + 1);
            out.line(marked.then_some(GOOD), &[&name, &Time(*lap)]);
        }
    }
);
