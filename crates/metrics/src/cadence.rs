//! Software timing between completed window presents. No display or GPU
//! timestamps are available. Use the interval definitions in docs/benchmarks.md.
use crate::{Log, Source};

pub(super) fn describe(log: &Log) -> String {
    if matches!(log.source, Source::Offscreen) {
        return "Offscreen run | no window presents".into();
    }
    // The recorder already excludes gaps across pauses and invalid frames.
    // A complete interval can survive eviction of its starting frame.
    let mut intervals: Vec<_> = log.frames.iter().filter_map(|f| f.interval_ns).collect();
    summary(&mut intervals)
}

fn fps(intervals: &[u64]) -> f64 {
    // All intervals are positive in a validated log. Sum across segments
    // without assuming their combined duration fits a single u64.
    let ns: u128 = intervals.iter().copied().map(u128::from).sum();
    intervals.len() as f64 * 1e9 / ns as f64
}

fn summary(intervals: &mut [u64]) -> String {
    let n = intervals.len();
    if n == 0 {
        return "Software present cadence | intervals 0 | unavailable".into();
    }
    intervals.sort_unstable();
    let ms = |rank: usize| intervals[(n * rank).div_ceil(100) - 1] as f64 / 1e6;
    let stalls = n - intervals.partition_point(|&ns| ns <= 50_000_000);
    let low = |denominator: usize| {
        if n < denominator {
            return format!("unavailable (need {denominator} intervals)");
        }
        let count = n.div_ceil(denominator);
        format!("{:.2}", fps(&intervals[n - count..]))
    };
    format!(
        "Software present cadence | intervals {n} | p50 {:.3} ms | p95 {:.3} ms | p99 {:.3} ms | stalls >50 ms {stalls}\n\
         Application FPS | average {:.2} | 1% low {} | 0.1% low {}",
        ms(50),
        ms(95),
        ms(99),
        fps(intervals),
        low(100),
        low(1000)
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Recorder, Stages};
    use std::time::{Duration, Instant};

    #[test]
    fn no_cadence_for_offscreen_or_no_intervals() {
        let empty = |source| describe(&Recorder::new(source).finish(true));
        assert_eq!(
            empty(Source::Offscreen),
            "Offscreen run | no window presents"
        );
        assert_eq!(
            empty(Source::Window),
            "Software present cadence | intervals 0 | unavailable"
        );
    }

    #[test]
    fn pauses_do_not_create_stalls_and_offscreen_waits_do_not_create_fps() {
        let origin = Instant::now();
        let frame = |ms| {
            let at = origin + Duration::from_millis(ms);
            Stages {
                start: at,
                acquired: at,
                simulated: at,
                drawn: at,
                submitted: at,
                end: at,
                ticks: 0,
            }
        };
        let mut recorder = Recorder::new(Source::Window);
        recorder.frame(frame(0));
        recorder.frame(frame(10));
        recorder.pause();
        recorder.frame(frame(1000));
        recorder.frame(frame(1030));
        let mut log = recorder.finish(true);
        let result = describe(&log);
        assert!(result.contains("intervals 2 | p50 10.000 ms | p95 30.000 ms"));
        assert!(result.contains("stalls >50 ms 0"));
        assert!(result.contains("average 50.00"));
        log.source = Source::Offscreen;
        assert_eq!(describe(&log), "Offscreen run | no window presents");
    }

    #[test]
    fn nearest_rank_and_strict_stall_threshold() {
        let mut ramp: Vec<_> = (1..=100).rev().map(|n| n * 1_000_000).collect();
        assert_eq!(
            summary(&mut ramp),
            "Software present cadence | intervals 100 | p50 50.000 ms | p95 95.000 ms | p99 99.000 ms | stalls >50 ms 50\n\
             Application FPS | average 19.80 | 1% low 10.00 | 0.1% low unavailable (need 1000 intervals)"
        );
        assert!(summary(&mut [50_000_000, 50_000_001]).contains("stalls >50 ms 1"));
    }

    #[test]
    fn lows_require_coverage_and_use_the_mean_of_rounded_up_tails() {
        let mut intervals = [10_000_000; 1001];
        intervals[..2].copy_from_slice(&[110_000_000, 90_000_000]);
        // Sort copies since every sample set must include both slow frames.
        let report = |n| summary(&mut intervals[..n].to_vec());
        assert!(report(99).contains("1% low unavailable (need 100 intervals)"));
        assert!(report(101).contains("1% low 10.00"));
        assert!(report(999).contains("0.1% low unavailable"));
        assert!(report(1000).ends_with("0.1% low 9.09"));
        assert!(report(1001).ends_with("1% low 37.93 | 0.1% low 10.00"));
    }

    #[test]
    fn rates_accept_independent_long_intervals() {
        assert_eq!(fps(&[u64::MAX, u64::MAX]), fps(&[u64::MAX]));
    }
}
