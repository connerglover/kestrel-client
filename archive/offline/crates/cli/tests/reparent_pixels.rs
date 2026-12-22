// SPDX-License-Identifier: GPL-3.0-only
//! Probe the selected descendant through a parent change and detach.

use std::fs;
use std::path::Path;
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

#[track_caller]
fn cli(dir: &Path, args: &[&str]) {
    let out = Command::new(env!("CARGO_BIN_EXE_kestrel"))
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap();
    assert!(out.status.success(), "{args:?}: {out:?}");
}

fn check_leaf(dir: &Path, file: &str, expected: [u8; 3]) {
    cli(dir, &["probe", "profiles", file]);
    let bmp = fs::read(dir.join(file)).unwrap();
    let (width, height) = (640, 180);
    assert_eq!(&bmp[..2], b"BM");
    assert_eq!(bmp.len(), 54 + width * height * 3);
    // The probe writes bottom-up BGR24. Sample padding above inactive A,
    // away from W+D and the timing graph. Opaque primaries round-trip exactly.
    let rgb = |x: usize, y: usize| {
        let i = 54 + ((height - 1 - y) * width + x) * 3;
        [bmp[i + 2], bmp[i + 1], bmp[i]]
    };
    for y in 74..77 {
        for x in 52..57 {
            assert_eq!(rgb(x, y), expected, "{file} at ({x},{y})");
        }
    }
    // Only the selected leaf disabled FPS. Style changes must keep that choice.
    assert_eq!(rgb(28, 19), rgb(0, 0), "{file} unexpectedly shows FPS");
}

#[test]
fn rendered_descendant_follows_new_parent_edits_until_branch_detaches() {
    let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/cli-tests");
    fs::create_dir_all(&base).unwrap();
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = base.join(format!("reparent-pixels-{}-{stamp}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let run = |args: &[&str]| cli(&dir, args);
    run(&["init", "profiles"]);
    run(&["set", "profiles", "keys", "background", "#ff0000"]);
    run(&["duplicate", "profiles", "1", "Alternate"]);
    run(&["create", "profiles", "Branch", "1"]);
    run(&["create", "profiles", "Leaf", "3"]);
    run(&["select", "profiles", "4"]);
    run(&["displays", "profiles", "keys"]);
    check_leaf(&dir, "before.bmp", [255, 0, 0]);

    // Both roots are initially red. Editing after the move distinguishes
    // live inheritance from copying the new parent's style during the move.
    run(&["reparent", "profiles", "3", "2"]);
    run(&["select", "profiles", "2"]);
    run(&["set", "profiles", "keys", "background", "#00ff00"]);
    run(&["select", "profiles", "4"]);
    check_leaf(&dir, "moved.bmp", [0, 255, 0]);

    run(&["reparent", "profiles", "3", "none"]);
    run(&["select", "profiles", "2"]);
    run(&["set", "profiles", "keys", "background", "#0000ff"]);
    run(&["select", "profiles", "4"]);
    check_leaf(&dir, "detached.bmp", [0, 255, 0]);

    let expected = base.canonicalize().unwrap().join(dir.file_name().unwrap());
    assert_eq!(dir.canonicalize().unwrap(), expected);
    fs::remove_dir_all(expected).unwrap();
}
