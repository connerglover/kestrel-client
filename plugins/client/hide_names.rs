// SPDX-License-Identifier: GPL-3.0-only
#![no_std]

const WHOSE: usize = 0;
const SKINS: usize = 1;
const ADDRESS: usize = 2;

kestrel_sdk::plugin!(
    r##"{"id": "hide_names", "name": "Hide names", "note": "Shows You and Player instead of names, for streaming and recording.", "words": "nick streamer mode privacy anonymous", "group": "View", "changes": ["hide_names", "hide_skins", "hide_address"], "settings": [
    {"id": "whose", "label": "Hide", "kind": "choice", "default": "Everyone's", "choices": ["Mine", "Everyone's"]},
    {"id": "skins", "label": "Hide skins and capes of others", "kind": "toggle", "default": false},
    {"id": "address", "label": "Hide the server address", "note": "In Kestrel's own HUD. A server can still write it in its scoreboard.", "kind": "toggle", "default": false}
]}"##,
    () = (),
    |_, g, out| {
        out.set("hide_names", (g.choice(WHOSE) + 1) as f32);
        for (setting, change) in [(SKINS, "hide_skins"), (ADDRESS, "hide_address")] {
            if g.on(setting) {
                out.set(change, 1.);
            }
        }
    }
);
