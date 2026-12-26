// SPDX-License-Identifier: GPL-3.0-only
#![no_std]
use kestrel_sdk::live::Fixed;
struct Last {
    x: f64,
    z: f64,
    now: i32,
    speed: f64,
}
fn root(n: f64) -> f64 {
    let mut guess = if n > 1. { n } else { 1. };
    for _ in 0..24 {
        guess = (guess + n / guess) / 2.;
    }
    guess
}

kestrel_sdk::plugin!(
    r##"{"id": "speed", "name": "Speed", "note": "How fast you move, in blocks per second.", "words": "bps blocks per second velocity", "group": "HUD", "unit": "blocks/s", "nameless": true, "reads": ["player"]}"##,
    Last = Last {
        x: 0.,
        z: 0.,
        now: 0,
        speed: 0.
    },
    |s, g, out| {
        let (p, now) = (&g.player, g.always.now);
        let passed = now - s.now;
        if passed >= 200 {
            let (x, z) = (p.x - s.x, p.z - s.z);
            let far = root(x * x + z * z);
            // A longer jump than this is a teleport.
            if passed < 2000 && far < 40. {
                s.speed = far * 1000. / f64::from(passed);
            }
            (s.x, s.z, s.now) = (p.x, p.z, now);
        }
        out.measure(None, "Speed", Fixed(s.speed, 1), "blocks/s");
    }
);
