// SPDX-License-Identifier: GPL-3.0-only
#![no_std]
use kestrel_sdk::live::{Fixed, GOOD};

const ALWAYS: usize = 0;
/// The mace needs more than this to smash.
const LEAST: f32 = 1.5;

kestrel_sdk::plugin!(
    r##"{"id": "mace", "name": "Mace", "note": "How far you fell and how much harder the mace hits for it.", "words": "smash density breach wind charge fall height damage 1.21 pvp", "versions": ["26.4.1"], "group": "HUD", "unit": "blocks", "reads": ["duel"], "settings": [
    {"id": "always", "label": "Fall height without a mace too", "kind": "toggle", "default": false}
]}"##,
    () = (),
    |_, g, out| {
        let d = &g.duel;
        if d.fell > LEAST && d.gliding == 0 && (d.smash > 0. || g.on(ALWAYS)) {
            out.measure(None, "Fall", Fixed(d.fell.into(), 1), "blocks");
            if d.smash > 0. {
                out.row_in(Some(GOOD), "Smash", Fixed(d.smash.into(), 1));
            }
        }
    }
);
