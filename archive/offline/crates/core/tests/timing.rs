// SPDX-License-Identifier: GPL-3.0-only
//! Synthetic frame intervals for CAT-02. No display or wall clock required.

use kestrel_core::timing::FrameHistory;
use std::time::Duration;

fn check(history: &FrameHistory, count: usize, expected: [u64; 4]) {
    let summary = history.summary().expect("expected frame samples");
    assert_eq!(summary.samples, count);
    assert_eq!(
        [
            summary.p50_us,
            summary.p95_us,
            summary.p99_us,
            summary.max_us
        ],
        expected
    );
}

#[test]
fn nearest_rank_changes_at_integer_percentile_boundaries() {
    let mut history = FrameHistory::default();
    assert!(history.summary().is_none());
    let mut elapsed = Duration::from_secs(3);
    history.observe(elapsed);
    // Reverse order makes arrival positions different from the sorted ranks.
    for micros in (1..=100).rev() {
        elapsed += Duration::from_micros(micros);
        history.observe(elapsed);
    }
    check(&history, 100, [50, 95, 99, 100]);
    history.observe(elapsed + Duration::from_millis(80));
    check(&history, 101, [51, 96, 100, 80_000]);
}

#[test]
fn resetting_after_multiple_wraps_discards_all_prior_stalls() {
    let mut history = FrameHistory::default();
    for frame in 0..=721 {
        history.observe(Duration::from_millis(90 * frame));
    }
    check(&history, 240, [90_000; 4]);
    history.reset();
    history.reset();
    assert!(history.summary().is_none());
    history.observe(Duration::ZERO);
    assert!(history.summary().is_none());
    history.observe(Duration::from_micros(607));
    check(&history, 1, [607; 4]);
}

#[test]
fn every_full_window_matches_a_sorted_copy_of_the_last_240_intervals() {
    let mut history = FrameHistory::default();
    let mut elapsed = Duration::ZERO;
    history.observe(elapsed);
    let mut intervals = Vec::new();
    for frame in 0..750 {
        let micros = if frame % 257 == 0 {
            110_000
        } else {
            1_000 + frame * 83 % 311
        };
        elapsed += Duration::from_micros(micros);
        history.observe(elapsed);
        intervals.push(micros);
        if intervals.len() >= 240 {
            let mut window = intervals[intervals.len() - 240..].to_vec();
            window.sort_unstable();
            // Nearest ranks for 240 samples are 120, 228, 238 and 240.
            let expected = [window[119], window[227], window[237], window[239]];
            check(&history, 240, expected);
            history.observe(elapsed);
            check(&history, 240, expected);
        }
    }
}

#[test]
fn a_regression_rebases_even_after_saturation_and_preserves_submicrosecond_samples() {
    let mut history = FrameHistory::default();
    history.observe(Duration::ZERO);
    history.observe(Duration::MAX);
    check(&history, 1, [u64::MAX; 4]);
    history.observe(Duration::from_nanos(999));
    assert!(history.summary().is_none());
    history.observe(Duration::from_nanos(1_001));
    history.observe(Duration::from_nanos(1_001));
    check(&history, 1, [0; 4]);
    history.observe(Duration::from_nanos(3_000));
    check(&history, 2, [0, 1, 1, 1]);
}
