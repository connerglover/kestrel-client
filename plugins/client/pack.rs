// SPDX-License-Identifier: GPL-3.0-only
#![no_std]

kestrel_sdk::plugin!(
    r##"{"id": "pack", "name": "Resource pack", "note": "The name of the pack in use.", "words": "texture pack textures", "group": "HUD", "nameless": true, "look": ["size", "word", "back", "color", "shadow"], "reads": ["world"]}"##,
    () = (),
    |_, g, out| {
        out.row("Pack", g.world.pack.str());
    }
);
