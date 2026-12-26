// SPDX-License-Identifier: GPL-3.0-only
#![no_std]

const BEAM: usize = 0;
const SIZE: usize = 1;
const COLOR: usize = 2;
const FAR: usize = 3;

// Kestrel's add-on draws them. The names and places go straight to it. See `marks` in host.rs.
kestrel_sdk::plugin!(
    r##"{"id": "waypoints", "name": "Waypoints", "note": "Places from your notes stand in the world, with their name and how far away they are.", "words": "waypoint markers points beacon location", "group": "World", "changes": ["marks", "marks_beam", "marks_size", "marks_color", "marks_far"], "settings": [
    {"id": "beam", "label": "Beam of light", "kind": "toggle", "default": true},
    {"id": "size", "label": "Scale of the names", "kind": "slider", "default": 100.0, "min": 50, "max": 200, "step": 10, "unit": "%"},
    {"id": "color", "label": "Color", "kind": "color", "default": "#ffd27a"},
    {"id": "far", "label": "Hide those farther away than", "note": "0 shows all of them.", "kind": "slider", "default": 0.0, "min": 0, "max": 10000, "step": 100, "unit": " m"}
]}"##,
    () = (),
    |_, g, out| {
        out.set("marks", 1.);
        out.set("marks_beam", g.num(BEAM));
        out.set("marks_size", g.num(SIZE) / 100.);
        out.set("marks_color", g.num(COLOR));
        out.set("marks_far", g.num(FAR));
    }
);
