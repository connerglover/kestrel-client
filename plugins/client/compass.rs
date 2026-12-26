// SPDX-License-Identifier: GPL-3.0-only
#![no_std]

const WIDTH: usize = 0;
const DEGREES: usize = 1;
const PLACES: usize = 2;
/// Degrees from the middle to each end.
const HALF: f32 = 75.;
const NAMES: [&str; 8] = ["N", "NE", "E", "SE", "S", "SW", "W", "NW"];

/// The nearest way around from one direction to another.
fn turn(from: f32, to: f32) -> f32 {
    let mut by = (to - from) % 360.;
    if by > 180. {
        by -= 360.;
    } else if by < -180. {
        by += 360.;
    }
    by
}
/// The direction of a place, where 0 is north and 90 is east. Accurate to a
/// quarter of a degree, which is far less than one letter.
fn toward(x: f32, z: f32) -> f32 {
    let (across, up) = (x.abs(), z.abs());
    let most = across.max(up);
    if most == 0. {
        return 0.;
    }
    let r = across.min(up) / most;
    let part = r * (45. + 15.66 * (1. - r));
    let angle = if across > up { 90. - part } else { part };
    match (x >= 0., z <= 0.) {
        (true, true) => angle,
        (true, false) => 180. - angle,
        (false, false) => 180. + angle,
        (false, true) => 360. - angle,
    }
}

kestrel_sdk::plugin!(
    r##"{"id": "compass", "name": "Compass", "note": "A strip with directions at the top.", "words": "direction heading bearing north", "group": "HUD", "colors": "Places from your notes stand out.", "look": ["size", "color"], "quick": true, "reads": ["player", "places"], "settings": [
    {"id": "width", "label": "Width", "kind": "slider", "default": 340.0, "min": 160, "max": 600, "step": 10, "unit": " px"},
    {"id": "degrees", "label": "Show degrees", "kind": "toggle", "default": true},
    {"id": "places", "label": "Mark places from your notes", "kind": "toggle", "default": false}
]}"##,
    () = (),
    |_, g, out| {
        let p = &g.player;
        // The game counts from south.
        let facing = ((p.yaw + 180.) % 360. + 360.) % 360.;
        out.row("width", g.num(WIDTH) as i32);
        // A line every 5 degrees, with a number or a name at every third.
        for step in 0..72 {
            let by = turn(facing, step as f32 * 5.);
            if by.abs() > HALF {
                continue;
            }
            let at = 0.5 + by / HALF / 2.;
            if step % 9 == 0 {
                out.mark(at, "way", NAMES[step / 9]);
            } else if step % 3 == 0 && g.on(DEGREES) {
                out.mark(at, "number", step * 5);
            } else {
                out.mark(at, "line", "");
            }
        }
        if g.on(DEGREES) {
            out.mark(
                0.5,
                "here",
                format_args!("{}°", (facing + 0.5) as i32 % 360),
            );
        }
        if g.on(PLACES) {
            for place in g.places.list.iter().filter(|l| !l.name.str().is_empty()) {
                let x = (place.x as f64 + 0.5 - p.x) as f32;
                let z = (place.z as f64 + 0.5 - p.z) as f32;
                let by = turn(facing, toward(x, z));
                if by.abs() <= HALF && x.abs() + z.abs() > 2. {
                    out.mark(0.5 + by / HALF / 2., "place", place.name.str());
                }
            }
        }
    }
);
