// SPDX-License-Identifier: GPL-3.0-only
//! Check selective style exchange at the final offscreen GPU output.

use std::fs;
use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

type Rgb = [u8; 3];

#[track_caller]
fn cli(dir: &Path, args: &[&str], stdin: &[u8]) -> Vec<u8> {
    let mut child = Command::new(env!("CARGO_BIN_EXE_kestrel"))
        .current_dir(dir)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(stdin).unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success(), "{args:?}: {out:?}");
    out.stdout
}

fn backgrounds(dir: &Path, file: &str) -> [Rgb; 2] {
    cli(dir, &["probe", "recipient", file], &[]);
    let bmp = fs::read(dir.join(file)).unwrap();
    let (width, height) = (640, 180);
    assert_eq!(&bmp[..2], b"BM");
    assert_eq!(bmp.len(), 54 + width * height * 3);
    // Read top-left coordinates from the bottom-up, 24-bit BGR bitmap.
    let rgb = |x: usize, y: usize| {
        let index = 54 + ((height - 1 - y) * width + x) * 3;
        [bmp[index + 2], bmp[index + 1], bmp[index]]
    };
    // Sample padding above the changing rate and above inactive A (the
    // fixture holds W+D). Both regions are well above the frame graph.
    [(28, 19), (52, 74)].map(|(x, y)| {
        let color = rgb(x, y);
        assert_ne!(color, rgb(0, 0), "missing panel at {x},{y}");
        for dy in 0..3 {
            for dx in 0..5 {
                assert_eq!(rgb(x + dx, y + dy), color, "panel at {x},{y}");
            }
        }
        color
    })
}

#[test]
fn selected_backgrounds_render_with_builtin_defaults_for_omitted_panels() {
    let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/cli-tests");
    fs::create_dir_all(&base).unwrap();
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = base.join(format!("share-pixels-{}-{stamp}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let run = |args: &[&str]| cli(&dir, args, &[]);
    run(&["init", "sender"]);
    run(&["init", "recipient"]);
    // Capture the built-in translucent fill after actual GPU blending and
    // sRGB conversion. Opaque primary colors below round-trip exactly.
    let [default_fps, default_keys] = backgrounds(&dir, "builtin.bmp");
    for (root, fps, keys) in [
        ("sender", "#ff0000", "#00ffff"),
        ("recipient", "#00ff00", "#ffff00"),
    ] {
        run(&["set", root, "fps", "background", fps]);
        run(&["set", root, "keys", "background", keys]);
    }
    let fps_only = run(&["export-style", "sender", "fps"]);
    let both = run(&["export-style", "sender"]);
    cli(&dir, &["import-style", "recipient", "FPS only"], &fps_only);
    cli(
        &dir,
        &["import-style", "recipient", "Keys only", "keys"],
        &both,
    );
    assert_eq!(backgrounds(&dir, "local.bmp"), [[0, 255, 0], [255, 255, 0]]);

    run(&["select", "recipient", "2"]);
    assert_eq!(backgrounds(&dir, "fps.bmp"), [[255, 0, 0], default_keys]);
    run(&["select", "recipient", "3"]);
    assert_eq!(backgrounds(&dir, "keys.bmp"), [default_fps, [0, 255, 255]]);

    let expected = base.canonicalize().unwrap().join(dir.file_name().unwrap());
    assert_eq!(dir.canonicalize().unwrap(), expected);
    fs::remove_dir_all(expected).unwrap();
}
