// SPDX-License-Identifier: GPL-3.0-only
//! Exercise the real offscreen probe and embedded workers through the CLI.

use std::fs;
use std::path::Path;
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

#[track_caller]
fn run(dir: &Path, args: &[&str], success: bool) -> String {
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
    String::from_utf8(out.stdout).unwrap()
}

struct Stats {
    count: usize,
    times: [u64; 4], // median, p95, p99, maximum in microseconds
}

fn check_stats(report: &str) -> Stats {
    let completed: usize = report
        .lines()
        .find_map(|line| line.split_once(" completed GPU draws"))
        .unwrap()
        .0
        .parse()
        .unwrap();
    let (count, stats) = report
        .lines()
        .find_map(|line| line.split_once(" recent intervals in us · median "))
        .unwrap();
    let count: usize = count.parse().unwrap();
    assert!((1..=240).contains(&count));
    assert_eq!(count, completed.min(240));
    let (median, stats) = stats.split_once(" · p95 ").unwrap();
    let (p95, stats) = stats.split_once(" · p99 ").unwrap();
    let (p99, max) = stats.split_once(" · max ").unwrap();
    let times = [median, p95, p99, max].map(|field| field.parse::<u64>().unwrap());
    assert!(times.is_sorted() && times[2] > 0, "{stats}");
    Stats { count, times }
}

fn check_chart(image: &[u8], stats: Stats) {
    const WIDTH: usize = 640;
    const HEIGHT: usize = 180;
    assert_eq!(image.len(), 54 + WIDTH * HEIGHT * 3);
    assert_eq!(&image[..2], b"BM");
    let field = |pos| u32::from_le_bytes(image[pos..pos + 4].try_into().unwrap());
    assert_eq!(field(2), image.len() as u32);
    assert_eq!(field(10), 54);
    assert_eq!(field(18), WIDTH as u32);
    assert_eq!(field(22), HEIGHT as u32);
    assert_eq!(field(26), 0x0018_0001); // 1 plane, 24 bits per pixel
    assert_eq!(field(30), 0); // no compression

    // Rows are stored bottom-up in BGR. Allow a few levels of round-trip
    // error between the linear render target and the sRGB bitmap.
    let matches = |x: usize, y: usize, bgr: [u8; 3]| {
        let offset = 54 + ((HEIGHT - 1 - y) * WIDTH + x) * 3;
        image[offset..offset + 3]
            .iter()
            .zip(bgr)
            .all(|(actual, expected)| actual.abs_diff(expected) <= 3)
    };
    let background = [28, 22, 22];
    let normal = [166, 191, 99];
    let slow = [53, 124, 242];
    let mut columns = Vec::with_capacity(608);
    for x in 16..624 {
        assert!(matches(x, 133, background) && matches(x, 164, background));
        let warning = matches(x, 163, slow);
        let fill = if warning { slow } else { normal };
        let mut height = 0_u32;
        for y in 134..164 {
            if matches(x, y, fill) {
                height += 1;
            } else {
                assert!(
                    height == 0 && matches(x, y, background),
                    "gap or unexpected color at ({x}, {y})"
                );
            }
        }
        if warning {
            assert_eq!(height, 30);
        }
        columns.push((height, warning));
    }
    for y in 134..164 {
        assert!(matches(15, y, background) && matches(624, y, background));
    }

    // Bar widths vary by a pixel. Weight each interval exactly once using
    // its center column, away from shared edges even at the 240-sample cap.
    let mut heights = Vec::with_capacity(stats.count);
    let mut warnings = 0;
    for i in 0..stats.count {
        let middle = (2 * i + 1) * 608 / (2 * stats.count);
        let (height, warning) = columns[middle];
        heights.push(height);
        warnings += usize::from(warning);
    }
    let ceiling = stats.times[2].max(1);
    assert_eq!(warnings > 0, stats.times[3] > ceiling);
    assert!(warnings <= stats.count / 100);
    assert!(columns.contains(&(30, false)));
    heights.sort_unstable();
    for (percentile, micros) in [50, 95, 99, 100].into_iter().zip(stats.times) {
        let rank = (stats.count * percentile).div_ceil(100);
        let actual = heights[rank - 1];
        let expected = 30.0 * micros.min(ceiling) as f64 / ceiling as f64;
        // Rasterization rounds to pixel centers with finite edge precision.
        assert!(
            (f64::from(actual) - expected).abs() <= 0.51,
            "p{percentile} height {actual}px, expected {expected}px for {micros}us at {ceiling}us"
        );
    }
}

#[test]
fn fresh_probe_reports_completed_intervals_and_renders_the_graph_without_overwriting() {
    let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/cli-tests");
    fs::create_dir_all(&base).unwrap();
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = base.join(format!("probe-stats-{}-{stamp}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    run(&dir, &["init", "private root"], true);
    let probe = ["probe", "private root", "result.bmp"];
    let report = run(&dir, &probe, true);
    let stats = check_stats(&report);
    let output = dir.join("result.bmp");
    let image = fs::read(&output).unwrap();
    check_chart(&image, stats);

    run(&dir, &probe, false);
    assert_eq!(fs::read(&output).unwrap(), image);
    // A regular file cannot serve as a profile directory. This failure does
    // not depend on user privileges or platform-specific permission bits.
    run(&dir, &["probe", "result.bmp", "refused.bmp"], false);
    assert!(!dir.join("refused.bmp").exists());
    run(
        &dir,
        &["probe", "private root", "result.bmp/child.bmp"],
        false,
    );
    assert_eq!(fs::read(output).unwrap(), image);
    let expected = base.canonicalize().unwrap().join(dir.file_name().unwrap());
    assert_eq!(dir.canonicalize().unwrap(), expected);
    fs::remove_dir_all(expected).unwrap();
}
