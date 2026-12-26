// SPDX-License-Identifier: GPL-3.0-only
#![no_std]
use kestrel_sdk::live::{FRAMES, Fixed};

const SECONDS: usize = 0;
const SLOW: usize = 1;
const BARS: usize = 60;
struct Graph {
    /// The slowest frame in each slice of time. Slices follow one another in a ring.
    slices: [f32; BARS],
    /// The slice in use, counted since the game started.
    slice: i32,
    long: i32,
    count: i32,
    begun: bool,
}

kestrel_sdk::plugin!(
    r##"{"id": "frame_graph", "name": "Frame graph", "note": "Shows how even your frames are.", "words": "frametime stutter lag fps", "group": "HUD", "colors": "Slow frames stand out.", "look": ["size", "back"], "reads": ["frames"], "settings": [
    {"id": "seconds", "label": "Time shown", "kind": "slider", "default": 5.0, "min": 2, "max": 20, "step": 1, "unit": " s"},
    {"id": "slow", "label": "Mark slow frames", "note": "Above twice the usual time", "kind": "toggle", "default": true}
]}"##,
    Graph = Graph {
        slices: [0.; BARS],
        slice: 0,
        long: 0,
        count: 0,
        begun: false
    },
    |s, g, out| {
        let f = &g.frames;
        let long = (g.num(SECONDS) * 1000.) as i32 / BARS as i32;
        let slice = g.always.now / long.max(1);
        if long != s.long || !s.begun {
            (s.slices, s.long, s.begun) = ([0.; BARS], long, true);
            (s.slice, s.count) = (slice, f.count);
        }
        let new = slice.wrapping_sub(s.slice).clamp(0, BARS as i32);
        for i in 0..new {
            s.slices[(slice - i).rem_euclid(BARS as i32) as usize] = 0.;
        }
        s.slice = slice;
        let now = &mut s.slices[slice.rem_euclid(BARS as i32) as usize];
        for i in 0..f.count.wrapping_sub(s.count).clamp(0, FRAMES as i32) {
            *now = now.max(f.times[(f.count - 1 - i).rem_euclid(FRAMES as i32) as usize]);
        }
        s.count = f.count;

        // What a frame usually takes, from the frames themselves. One slow
        // frame in a slice doesn't change it.
        let known = (f.count.max(0) as usize).min(FRAMES);
        let usual = f.times[..known].iter().sum::<f32>() / known.max(1) as f32;
        let slowest = s.slices.iter().fold(0f32, |a, b| a.max(*b));
        if slowest <= 0. {
            return;
        }
        let top = slowest.max(usual * 2.5);
        out.bars((1..=BARS as i32).map(|i| {
            let time = s.slices[(slice + i).rem_euclid(BARS as i32) as usize];
            (time / top, g.on(SLOW) && time > usual * 2.)
        }));
        out.measure(None, "", g.always.fps, "FPS");
        out.measure(None, "Slowest", Fixed(slowest.into(), u32::from(slowest < 10.)), "ms");
    }
);
