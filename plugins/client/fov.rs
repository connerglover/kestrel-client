// SPDX-License-Identifier: GPL-3.0-only
#![no_std]

kestrel_sdk::plugin!(
    r##"{"id": "fov", "name": "Steady view", "note": "Sprinting, effects, bows and steps move your view less, or not at all.", "words": "field of view changer dynamic bobbing", "group": "View", "changes": ["fov_sprint", "fov_speed", "fov_bow", "fov_fly", "bob_view"], "settings": [
    {"id": "sprint", "label": "Sprinting", "kind": "slider", "default": 0.0, "min": 0, "max": 100, "step": 10, "unit": "%"},
    {"id": "speed", "label": "Speed and Slowness", "kind": "slider", "default": 0.0, "min": 0, "max": 100, "step": 10, "unit": "%"},
    {"id": "bow", "label": "Drawing a bow", "kind": "slider", "default": 0.0, "min": 0, "max": 100, "step": 10, "unit": "%"},
    {"id": "fly", "label": "Flying", "kind": "slider", "default": 0.0, "min": 0, "max": 100, "step": 10, "unit": "%"},
    {"id": "bob", "label": "The world moves with your steps", "note": "Your hand moves on. Turn off View bobbing in the settings to keep it still too.", "kind": "slider", "default": 100.0, "min": 0, "max": 100, "step": 10, "unit": "%"}
]}"##,
    () = (),
    |_, g, out| {
        let all = ["fov_sprint", "fov_speed", "fov_bow", "fov_fly", "bob_view"];
        for (at, change) in all.iter().enumerate() {
            out.set(change, g.num(at) / 100.);
        }
    }
);
