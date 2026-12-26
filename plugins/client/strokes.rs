// SPDX-License-Identifier: GPL-3.0-only
#![no_std]

const REACH: usize = 0;
const TRAIL: usize = 1;
const STEPS: usize = 12;

struct Was {
    yaw: f32,
    pitch: f32,
    begun: bool,
    now: i32,
    at: [f32; 2],
    trail: [[f32; 2]; STEPS],
}

// The theme draws a dot at each place. `at` runs from left to right and the name from top to bottom.
kestrel_sdk::plugin!(
    r##"{"id": "strokes", "name": "Mouse strokes", "note": "Shows how you move the mouse, beside your keystrokes.", "words": "mouse movement trail", "group": "HUD", "reads": ["player"], "look": ["size", "back", "color"], "quick": true, "settings": [
    {"id": "reach", "label": "Sensitivity", "kind": "slider", "default": 100.0, "min": 20, "max": 300, "step": 10, "unit": "%"},
    {"id": "trail", "label": "Leave a trail", "kind": "toggle", "default": true}
]}"##,
    Was = Was {
        yaw: 0.,
        pitch: 0.,
        begun: false,
        now: 0,
        at: [0.; 2],
        trail: [[0.; 2]; STEPS]
    },
    |was, g, out| {
        let p = &g.player;
        let past = (g.always.now - was.now).clamp(1, 200) as f32;
        let mut by = [p.yaw - was.yaw, p.pitch - was.pitch];
        // A jump this large is a teleport and not the mouse.
        if !was.begun || by[0].abs() > 90. {
            by = [0.; 2];
        }
        (was.yaw, was.pitch, was.begun, was.now) = (p.yaw, p.pitch, true, g.always.now);
        was.trail.copy_within(..STEPS - 1, 1);
        was.trail[0] = was.at;
        // It springs back to the middle, by half in about 70 milliseconds.
        let kept = 1. / (1. + past * 0.0143);
        for (at, by) in was.at.iter_mut().zip(by) {
            *at = (*at * kept + by * g.num(REACH) * 0.0004).clamp(-0.5, 0.5);
        }
        if g.on(TRAIL) {
            for [x, y] in was.trail.iter().rev() {
                out.mark(x + 0.5, "trail", ((y + 0.5) * 100.) as i32);
            }
        }
        out.mark(was.at[0] + 0.5, "dot", ((was.at[1] + 0.5) * 100.) as i32);
    }
);
