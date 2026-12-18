// SPDX-License-Identifier: GPL-3.0-only
//! Synthetic completion timestamps exercise both local HUD signals together.
//! These fixtures do not measure rendering throughput or display timing.

use kestrel_core::{signals::FrameRate, timing::FrameHistory};
use std::time::Duration;

#[test]
fn two_minutes_at_each_cadence_preserve_rate_and_last_240_intervals() {
    for hz in [30_u64, 60, 90, 120, 144, 165, 240, 360] {
        let mut meter = FrameRate::default();
        let mut history = FrameHistory::default();
        let timestamp = |frame| Duration::from_nanos(frame * 1_000_000_000_u64 / hz);
        let frames_per_report = hz.div_ceil(4);
        let last = hz * 120;
        for frame in 0..=last {
            let now = timestamp(frame);
            history.observe(now);
            let sample = meter.observe(now, frame);
            if frame > 0 && frame.is_multiple_of(frames_per_report) {
                assert_eq!(sample.map(u64::from), Some(hz));
            } else {
                assert_eq!(sample, None);
            }
        }
        let expected: Vec<_> = (last - 239..=last)
            .map(|frame| (timestamp(frame) - timestamp(frame - 1)).as_micros() as u64)
            .collect();
        assert_eq!(history.samples_us(), expected);
        assert_eq!(history.summary().unwrap().samples, 240);
    }
}

#[test]
fn periodic_stutters_affect_the_rate_window_and_remain_in_the_graph() {
    let mut meter = FrameRate::default();
    let mut history = FrameHistory::default();
    let mut now = Duration::ZERO;
    let mut completed = 350_u64;
    history.observe(now);
    assert_eq!(meter.observe(now, completed), None);
    // Each half second starts with 20 even frames, then nine short frames
    // and one 160 ms stall. Both windows end exactly on a quarter second.
    for _ in 0..240 {
        for frame in 1..=30 {
            let micros = match frame {
                1..=20 => 12_500,
                21..=29 => 10_000,
                _ => 160_000,
            };
            now += Duration::from_micros(micros);
            completed += 1;
            history.observe(now);
            let expected = match frame {
                20 => Some(80),
                30 => Some(40),
                _ => None,
            };
            assert_eq!(meter.observe(now, completed), expected);
        }
    }
    assert_eq!(now, Duration::from_secs(120));
    let stats = history.summary().unwrap();
    assert_eq!(stats.samples, 240);
    assert_eq!(stats.p50_us, 12_500);
    assert_eq!(stats.p95_us, 12_500);
    assert_eq!(stats.p99_us, 160_000);
    assert_eq!(stats.max_us, 160_000);
    for cycle in history.samples_us().as_chunks::<30>().0 {
        assert_eq!(&cycle[..20], &[12_500; 20]);
        assert_eq!(&cycle[20..29], &[10_000; 9]);
        assert_eq!(cycle[29], 160_000);
    }
}

#[test]
fn polling_during_a_freeze_does_not_add_graph_samples_and_resume_starts_fresh() {
    let mut meter = FrameRate::default();
    let mut history = FrameHistory::default();
    let ms = Duration::from_millis;
    for frame in 0..=25 {
        let now = ms(frame * 10);
        history.observe(now);
        assert_eq!(meter.observe(now, frame), (frame == 25).then_some(100));
    }
    // A supervisor may still poll the counter but only completions enter the graph.
    for poll in 2..=5 {
        assert_eq!(meter.observe(ms(poll * 250), 25), Some(0));
    }
    assert_eq!(history.summary().unwrap().samples, 25);
    history.observe(ms(1260));
    assert_eq!(meter.observe(ms(1260), 26), None);
    assert_eq!(history.samples_us().last(), Some(&1_010_000));

    meter.reset();
    history.reset();
    assert_eq!(history.summary(), None);
    for frame in 0..=50 {
        let now = Duration::from_secs(180) + ms(frame * 5);
        history.observe(now);
        assert_eq!(meter.observe(now, frame), (frame == 50).then_some(200));
    }
    assert_eq!(history.samples_us(), vec![5_000; 50]);
}
