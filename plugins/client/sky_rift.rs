// SPDX-License-Identifier: GPL-3.0-only
//! Only its description. Sparrow itself does the work, in `crates/sky`.
#![no_std]

kestrel_sdk::plugin!(
    r##"{"id": "sky_rift", "name": "Rift helper", "note": "Enigma souls, effigies, the Mirrorverse, vermin and what else the Rift has.", "words": "hypixel skyblock sb enigma soul effigy mirrorverse dance vermin berberis living metal bacte motes", "versions": ["26.4.1"], "group": "SkyBlock", "reads": ["sky"], "settings": [
    {"id": "souls", "label": "Enigma souls", "note": "At their fixed places, also through walls.", "kind": "toggle", "default": false},
    {"id": "effigies", "label": "Effigies", "kind": "toggle", "default": true},
    {"id": "mirror", "label": "Ways through the Mirrorverse", "note": "Also through walls.", "kind": "toggle", "default": false},
    {"id": "dance", "label": "Next step of the dance", "kind": "toggle", "default": false},
    {"id": "buttons", "label": "Wooden buttons", "note": "Also through walls.", "kind": "toggle", "default": false},
    {"id": "race", "label": "Way of the race", "kind": "toggle", "default": false},
    {"id": "berberis", "label": "Next wilted berberis", "kind": "toggle", "default": false},
    {"id": "metal", "label": "Living metal", "kind": "toggle", "default": true},
    {"id": "timite", "label": "Time of timite and its panes", "kind": "toggle", "default": true},
    {"id": "snakes", "label": "Snakes of the Living Cave", "kind": "toggle", "default": true},
    {"id": "vermin", "label": "Vermin", "kind": "toggle", "default": true},
    {"id": "span", "label": "Count", "kind": "choice", "default": "This session", "choices": ["This session", "In total"], "needs": ["vermin"]},
    {"id": "lines", "label": "Things listed", "kind": "slider", "default": 3.0, "min": 0.0, "max": 20.0, "step": 1.0, "needs": ["vermin"]},
    {"id": "shy", "label": "Say when to look away", "kind": "toggle", "default": true},
    {"id": "bacte", "label": "Help with Bacte", "kind": "toggle", "default": true},
    {"id": "time", "label": "Say when time runs out", "kind": "toggle", "default": true}
]}"##,
    () = (),
    |_, _, _| {}
);
