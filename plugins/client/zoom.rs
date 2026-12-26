// SPDX-License-Identifier: GPL-3.0-only
#![no_std]

const KEY: usize = 0;
const POWER: usize = 1;
const SMOOTH: usize = 2;
const PACE: usize = 3;
const STAY: usize = 4;
const WHEEL: usize = 5;
const SLOW: usize = 6;
const GLIDE: usize = 7;
struct Zoom {
    now: f32,
    when: i32,
    down: bool,
    on: bool,
    turned: i32,
    /// How much the wheel changed it since it began.
    by: f32,
}

kestrel_sdk::plugin!(
    r##"{"id": "zoom", "name": "Zoom", "note": "Look closer with a key.", "words": "optifine spyglass magnify", "group": "View", "reads": ["wheel"], "changes": ["zoom", "zoom_slow", "zoom_glide", "zoom_wheel"], "settings": [
    {"id": "key", "label": "Key", "kind": "key", "default": 46},
    {"id": "power", "label": "Zoom", "kind": "slider", "default": 4.0, "min": 1.5, "max": 12, "step": 0.5, "unit": "x"},
    {"id": "smooth", "label": "Glide in and out", "kind": "toggle", "default": true},
    {"id": "pace", "label": "Time to glide", "kind": "slider", "default": 200.0, "min": 50, "max": 1000, "step": 50, "unit": " ms", "needs": ["smooth"]},
    {"id": "stay", "label": "Press once instead of holding", "kind": "toggle", "default": false},
    {"id": "wheel", "label": "Change it with the mouse wheel", "note": "The hotbar stays where it is meanwhile. The next zoom starts as usual again.", "kind": "toggle", "default": true},
    {"id": "slow", "under": "Mouse", "label": "Slow the mouse down", "note": "At 100% it feels as fast as without the zoom.", "kind": "slider", "default": 100.0, "min": 0, "max": 100, "step": 5, "unit": "%"},
    {"id": "glide", "label": "Smooth camera", "note": "Like the camera of a film. It follows the mouse a little later.", "kind": "toggle", "default": false}
]}"##,
    Zoom = Zoom {
        now: 1.,
        when: 0,
        down: false,
        on: false,
        turned: 0,
        by: 1.
    },
    |s, g, out| {
        let down = g.held(KEY);
        let before = s.on;
        s.on = if g.on(STAY) {
            s.on != (down && !s.down)
        } else {
            down
        };
        s.down = down;
        if s.on && !before {
            s.by = 1.;
        }
        let steps = (g.wheel.turned - s.turned).clamp(-8, 8);
        s.turned = g.wheel.turned;
        if s.on && g.on(WHEEL) {
            for _ in 0..steps.abs() {
                let next = s.by * if steps > 0 { 1.2 } else { 1. / 1.2 };
                if (1.1..=50.).contains(&(next * g.num(POWER))) {
                    s.by = next;
                }
            }
            out.set("zoom_wheel", 1.);
        }
        // Glide there, at the same speed for every frame rate.
        let passed = (g.always.now - s.when).clamp(0, 100) as f32;
        s.when = g.always.now;
        let goal = if s.on { g.num(POWER) * s.by } else { 1. };
        // It is within a few percent after this time.
        let part = if g.on(SMOOTH) {
            (passed * 3.2 / g.num(PACE).max(1.)).min(1.)
        } else {
            1.
        };
        s.now += (goal - s.now) * part;
        if s.now > 1.01 {
            out.set("zoom", s.now);
            out.set("zoom_slow", g.num(SLOW) / 100.);
            if g.on(GLIDE) && s.on {
                out.set("zoom_glide", 1.);
            }
        }
    }
);
