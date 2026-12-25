// SPDX-License-Identifier: GPL-3.0-only
#![no_std]

const WHOSE: usize = 0;

kestrel_sdk::plugin!(
    r##"{"id": "hide_names", "name": "Hide names", "note": "Shows You and Player instead of names, for streaming and recording. Skins stay.", "group": "View", "changes": ["hide_names"], "settings": [
    {"id": "whose", "label": "Hide", "kind": "choice", "default": "Everyone's", "choices": ["Mine", "Everyone's"]}
]}"##,
    () = (),
    |_, g, out| {
        out.set("hide_names", (g.choice(WHOSE) + 1) as f32);
    }
);
