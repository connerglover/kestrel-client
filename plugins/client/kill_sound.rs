// SPDX-License-Identifier: GPL-3.0-only
#![no_std]

const SOUND: usize = 0;

kestrel_sdk::plugin!(
    r##"{"id": "kill_sound", "name": "Kill sound", "note": "A sound when you defeat something.", "words": "killsound death ding effect", "group": "World", "changes": ["kill_sound"], "settings": [
    {"id": "sound", "label": "Sound", "kind": "choice", "default": "Experience", "choices": ["Experience", "Level up", "Bell", "Anvil", "Pop", "Firework", "Thunder"]}
]}"##,
    () = (),
    |_, g, out| {
        out.set("kill_sound", g.choice(SOUND) as f32);
    }
);
