// SPDX-License-Identifier: GPL-3.0-only
//! Check persisted display choices through the offscreen GPU probe.

use std::fs;
use std::path::Path;
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

#[track_caller]
fn run(dir: &Path, args: &[&str], success: bool) {
    let out = Command::new(env!("CARGO_BIN_EXE_kestrel"))
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap();
    assert_eq!(
        out.status.code(),
        Some(if success { 0 } else { 1 }),
        "{args:?}: {out:?}"
    );
    if !success {
        assert!(out.stdout.is_empty() && !out.stderr.is_empty());
    }
}

// Allow for quantization through the linear RGBA8 render target.
fn near(actual: [u8; 3], expected: [u8; 3]) -> bool {
    actual
        .into_iter()
        .zip(expected)
        .all(|(a, b)| a.abs_diff(b) <= 3)
}

fn check_frame(mode: &str, bmp: &[u8]) {
    let (width, height) = (640, 180);
    assert_eq!(&bmp[..2], b"BM");
    assert_eq!(bmp.len(), 54 + width * height * 3);
    // Top-left coordinates in the bottom-up BGR bitmap.
    let rgb = |x: usize, y: usize| {
        let i = 54 + ((height - 1 - y) * width + x) * 3;
        [bmp[i + 2], bmp[i + 1], bmp[i]]
    };
    let backdrop = rgb(0, 0);
    let hidden_rows = match mode {
        "fps" => {
            // Padding above the changing digits, then a visible white glyph.
            assert_eq!(rgb(28, 19), [255, 0, 0]);
            assert!((24..42).any(|y| (24..180).any(|x| rgb(x, y) == [255; 3])));
            72..98
        }
        "keys" => {
            for (i, key) in "WASDJLR".chars().enumerate() {
                let fill = rgb(22 + 30 * i, 74);
                if matches!(key, 'W' | 'D') {
                    assert!(near(fill, [242, 124, 54]), "{key} inactive: {fill:?}");
                } else {
                    assert_eq!(fill, [0, 255, 255], "{key}");
                }
            }
            16..50
        }
        _ => unreachable!(),
    };
    for y in hidden_rows {
        for x in 0..width {
            assert_eq!(rgb(x, y), backdrop, "{mode} unexpected pixel at {x},{y}");
        }
    }
    // The p99 interval always yields a full-height normal bar. Its column
    // depends on draw timing, so search the whole graph strip.
    assert!(
        (16..624).any(|x| (134..164).all(|y| near(rgb(x, y), [99, 191, 166]))),
        "{mode} missing timing graph"
    );
}

#[test]
fn probe_draws_only_enabled_panels_and_refuses_off_without_creating_a_bitmap() {
    let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/cli-tests");
    fs::create_dir_all(&base).unwrap();
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = base.join(format!("display-pixels-{}-{stamp}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let ok = |args: &[&str]| run(&dir, args, true);
    ok(&["init", "profiles"]);
    ok(&["set", "profiles", "fps", "background", "#ff0000"]);
    ok(&["set", "profiles", "keys", "background", "#00ffff"]);
    for (mode, file) in [("fps", "fps.bmp"), ("keys", "keys.bmp")] {
        ok(&["displays", "profiles", mode]);
        ok(&["probe", "profiles", file]);
        check_frame(mode, &fs::read(dir.join(file)).unwrap());
    }
    ok(&["displays", "profiles", "off"]);
    run(&dir, &["probe", "profiles", "off.bmp"], false);
    assert!(!dir.join("off.bmp").try_exists().unwrap());

    let expected = base.canonicalize().unwrap().join(dir.file_name().unwrap());
    assert_eq!(dir.canonicalize().unwrap(), expected);
    fs::remove_dir_all(expected).unwrap();
}
