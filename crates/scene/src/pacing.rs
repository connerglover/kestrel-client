//! Rolling CPU-side cadence of completed application present calls.
//! Intervals include waits and stalls. They measure neither CPU busy time nor
//! GPU execution, display refresh, physical latency or game performance.
//! The live window cannot replace a complete comparison trace.

use std::time::Duration;

const WINDOW: usize = 2_000;

/// Statistics over the most recent 2,000 complete intervals, or all available
/// intervals if fewer. Percentiles and low FPS follow docs/benchmarks.md.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PacingSummary {
    pub intervals: usize,
    pub elapsed: Duration,
    pub average_fps: f64,
    pub p50: Duration,
    pub p95: Duration,
    pub p99: Duration,
    /// FPS from the slowest 1% of intervals. Requires at least 100 intervals.
    pub low_1_percent_fps: Option<f64>,
    /// FPS from the slowest 0.1% of intervals. Requires at least 1,000 intervals.
    pub low_0_1_percent_fps: Option<f64>,
    pub stalls_over_50_ms: usize,
}

/// Allocates the interval ring once, at construction.
pub struct FramePacing {
    last: Option<Duration>,
    intervals: Vec<Duration>,
    oldest: usize,
    elapsed: Duration,
}

impl Default for FramePacing {
    fn default() -> Self {
        Self {
            last: None,
            intervals: Vec::with_capacity(WINDOW),
            oldest: 0,
            elapsed: Duration::ZERO,
        }
    }
}

impl FramePacing {
    /// Record one successful present return using a common monotonic origin.
    /// The first timestamp only establishes a boundary. Reject duplicate or
    /// backward timestamps without changing the window or its last boundary.
    #[must_use]
    pub fn record(&mut self, at: Duration) -> bool {
        if let Some(last) = self.last {
            if at <= last {
                return false;
            }
            let interval = at - last;
            if self.intervals.len() == WINDOW {
                self.elapsed -= self.intervals[self.oldest];
                self.intervals[self.oldest] = interval;
                self.oldest = (self.oldest + 1) % WINDOW;
            } else {
                self.intervals.push(interval);
            }
            // The sum of consecutive intervals is bounded by the timestamp.
            self.elapsed += interval;
        }
        self.last = Some(at);
        true
    }

    /// Start a new series after suspension, trace loss or a clock change.
    pub fn reset(&mut self) {
        self.last = None;
        self.intervals.clear();
        self.oldest = 0;
        self.elapsed = Duration::ZERO;
    }

    /// Constant-time rate for live readers. Two presentations are required.
    pub fn average_fps(&self) -> Option<f64> {
        (!self.intervals.is_empty())
            .then_some(self.intervals.len() as f64 / self.elapsed.as_secs_f64())
    }

    /// Sort a stack copy on demand, preserving the ring's eviction order.
    pub fn summary(&self) -> Option<PacingSummary> {
        let average_fps = self.average_fps()?;
        let intervals = self.intervals.len();
        let mut scratch = [Duration::ZERO; WINDOW];
        let sorted = &mut scratch[..intervals];
        sorted.copy_from_slice(&self.intervals);
        sorted.sort_unstable();
        let percentile = |p: usize| sorted[(intervals * p).div_ceil(100) - 1];
        let low_fps = |denominator: usize| {
            (intervals >= denominator).then(|| {
                let count = intervals.div_ceil(denominator);
                let elapsed: Duration = sorted[intervals - count..].iter().sum();
                count as f64 / elapsed.as_secs_f64()
            })
        };
        Some(PacingSummary {
            intervals,
            elapsed: self.elapsed,
            average_fps,
            p50: percentile(50),
            p95: percentile(95),
            p99: percentile(99),
            low_1_percent_fps: low_fps(100),
            low_0_1_percent_fps: low_fps(1_000),
            stalls_over_50_ms: intervals
                - sorted.partition_point(|&d| d <= Duration::from_millis(50)),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejected_timestamps_preserve_both_series_and_origin() {
        let mut pacing = FramePacing::default();
        assert_eq!(pacing.summary(), None);
        assert!(pacing.record(Duration::from_secs(9)));
        assert_eq!(pacing.average_fps(), None);
        assert!(pacing.record(Duration::from_secs(10)));
        let before = pacing.summary();
        assert!(!pacing.record(Duration::from_secs(10)));
        assert!(!pacing.record(Duration::ZERO));
        assert_eq!(pacing.summary(), before);
        assert!(pacing.record(Duration::from_secs(11)));
        assert_eq!(pacing.average_fps(), Some(1.0));
        pacing.reset();
        assert!(pacing.record(Duration::ZERO));
        assert_eq!(pacing.summary(), None);
        assert!(pacing.record(Duration::from_nanos(1)));
        assert!(pacing.record(Duration::MAX));
        let summary = pacing.summary().unwrap();
        assert_eq!(summary.elapsed, Duration::MAX);
        assert_eq!(summary.intervals, 2);
    }

    #[test]
    fn complete_intervals_measure_fractional_millisecond_rates() {
        for fps in [30, 60, 144, 240, 360] {
            let mut pacing = FramePacing::default();
            for frame in 0..=fps {
                assert!(pacing.record(Duration::from_secs_f64(frame as f64 / fps as f64)));
            }
            let summary = pacing.summary().unwrap();
            assert_eq!(summary.intervals, fps);
            assert_eq!(summary.elapsed, Duration::from_secs(1));
            assert_eq!(summary.average_fps, fps as f64);
            assert_eq!(summary.stalls_over_50_ms, 0);
        }
    }

    /// One interval of each length from 1 ms through n ms.
    fn ramp(n: u64) -> PacingSummary {
        let mut pacing = FramePacing::default();
        let mut at = Duration::ZERO;
        assert!(pacing.record(at));
        for ms in 1..=n {
            at += Duration::from_millis(ms);
            assert!(pacing.record(at));
        }
        pacing.summary().unwrap()
    }

    #[test]
    fn nearest_rank_and_strict_stall_threshold() {
        let summary = ramp(100);
        assert_eq!(summary.p50, Duration::from_millis(50));
        assert_eq!(summary.p95, Duration::from_millis(95));
        assert_eq!(summary.p99, Duration::from_millis(99));
        assert_eq!(summary.stalls_over_50_ms, 50);
        assert_eq!(summary.average_fps, 100.0 / 5.05);
        let summary = ramp(101);
        assert_eq!(summary.p95, Duration::from_millis(96));
        assert_eq!(summary.p99, Duration::from_millis(100));
    }

    #[test]
    fn lows_use_rounded_up_counts_and_reciprocal_mean_time() {
        assert_eq!(ramp(99).low_1_percent_fps, None);
        assert_eq!(ramp(100).low_1_percent_fps, Some(10.0));
        assert_eq!(ramp(101).low_1_percent_fps, Some(2.0 / 0.201));
        assert_eq!(ramp(999).low_0_1_percent_fps, None);
        assert_eq!(ramp(1_000).low_0_1_percent_fps, Some(1.0));
        let summary = ramp(1_001);
        assert_eq!(summary.low_0_1_percent_fps, Some(2.0 / 2.001));
        assert_eq!(summary.low_1_percent_fps, Some(11.0 / 10.956));
    }

    #[test]
    fn summary_preserves_eviction_order_and_stall_expires_on_wrap() {
        let mut pacing = FramePacing::default();
        assert!(pacing.record(Duration::ZERO));
        let mut at = Duration::from_millis(100);
        assert!(pacing.record(at));
        for _ in 1..WINDOW {
            at += Duration::from_millis(10);
            assert!(pacing.record(at));
        }
        let summary = pacing.summary().unwrap();
        assert_eq!(summary.stalls_over_50_ms, 1);
        assert_eq!(summary.low_0_1_percent_fps, Some(2.0 / 0.110));
        at += Duration::from_millis(10);
        assert!(pacing.record(at));
        let summary = pacing.summary().unwrap();
        assert_eq!(summary.intervals, WINDOW);
        assert_eq!(summary.stalls_over_50_ms, 0);
        assert_eq!(summary.average_fps, 100.0);
        assert_eq!(summary.low_0_1_percent_fps, Some(100.0));
    }

    #[test]
    fn repeated_wrap_and_reset_reuse_the_same_buffer() {
        let mut pacing = FramePacing::default();
        let buffer = pacing.intervals.as_ptr();
        for step in [1, 2] {
            pacing.reset();
            for i in 0..=(3 * WINDOW + 7) {
                assert!(pacing.record(Duration::from_millis(i as u64 * step)));
            }
            let summary = pacing.summary().unwrap();
            assert_eq!(summary.intervals, WINDOW);
            assert_eq!(summary.average_fps, 1_000.0 / step as f64);
            assert_eq!(pacing.intervals.as_ptr(), buffer);
        }
    }
}
