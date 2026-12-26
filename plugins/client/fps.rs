// SPDX-License-Identifier: GPL-3.0-only
#![no_std]
use kestrel_sdk::live::{FRAMES, grade};
const LOW: usize = 0;
const SHADES: usize = 1;

const KEPT: usize = 1000;
struct Kept {
    times: [f32; KEPT],
    seen: i32,
    when: i32,
    low: i32,
}

kestrel_sdk::plugin!(
    r##"{"id": "fps", "name": "FPS counter", "note": "Frames drawn each second.", "words": "frames framerate performance", "group": "HUD", "unit": "FPS", "nameless": true, "colors": "Green, orange or red, by how fast it is.", "reads": ["frames"], "on": true, "settings": [
    {"id": "low", "label": "Slowest 1% too", "note": "The rate of the slowest of the last 1000 frames. It shows stutters that the average hides.", "kind": "toggle", "default": false},
    {"id": "shades", "label": "Color by speed", "kind": "toggle", "default": false}
]}"##,
    Kept = Kept {
        times: [0.; KEPT],
        seen: 0,
        when: 0,
        low: 0
    },
    |s, g, out| {
        let f = &g.frames;
        for n in s.seen.max(f.count - FRAMES as i32)..f.count {
            s.times[n as usize % KEPT] = f.times[n as usize % FRAMES];
        }
        s.seen = f.count;
        if g.on(LOW) && g.always.now - s.when > 500 {
            s.when = g.always.now;
            // The ten longest, smallest first.
            let mut worst = [0f32; KEPT / 100];
            for time in s.times {
                if time > worst[0] {
                    worst[0] = time;
                    let mut at = 0;
                    while at + 1 < worst.len() && worst[at] > worst[at + 1] {
                        worst.swap(at, at + 1);
                        at += 1;
                    }
                }
            }
            let all: f32 = worst.iter().sum();
            s.low = (1000. * worst.len() as f32 / all.max(0.1)) as i32;
        }
        let tint = |n| g.on(SHADES).then(|| grade(n, [119, 59, 29]));
        out.measure(tint(g.always.fps), "Frame rate", g.always.fps, "FPS");
        if g.on(LOW) {
            out.measure(tint(s.low), "1% low", s.low, "FPS");
        }
    }
);
