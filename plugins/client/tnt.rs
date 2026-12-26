// SPDX-License-Identifier: GPL-3.0-only
#![no_std]

kestrel_sdk::plugin!(
    r##"{"id": "tnt", "name": "TNT timer", "note": "Shows above lit TNT how many seconds are left.", "words": "explosive fuse countdown", "group": "View", "changes": ["tnt_timer"]}"##,
    () = (),
    |_, _, out| {
        out.set("tnt_timer", 1.);
    }
);
