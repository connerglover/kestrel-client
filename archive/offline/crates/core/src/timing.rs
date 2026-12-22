// SPDX-License-Identifier: GPL-3.0-only
//! Local frame-completion diagnostics. These measure the caller's completion
//! point, not display presentation, input latency or comparative performance.

use std::time::Duration;

const CAPACITY: usize = 240;

/// Distribution of the most recent completed-frame intervals in microseconds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Summary {
    pub samples: usize,
    pub p50_us: u64,
    pub p95_us: u64,
    pub p99_us: u64,
    pub max_us: u64,
}

/// Fixed storage for 240 intervals. Recording does not allocate or sort.
pub struct FrameHistory {
    previous: Option<Duration>,
    intervals: [u64; CAPACITY],
    next: usize,
    len: usize,
}

impl Default for FrameHistory {
    fn default() -> Self {
        Self {
            previous: None,
            intervals: [0; CAPACITY],
            next: 0,
            len: 0,
        }
    }
}

impl FrameHistory {
    /// Pass one timestamp per completed frame, measured from a common origin.
    /// The first establishes the baseline. Ignore duplicate timestamps and
    /// restart the history at a clock regression. Include stalls in full.
    pub fn observe(&mut self, elapsed: Duration) {
        let Some(previous) = self.previous.replace(elapsed) else {
            return;
        };
        let Some(delta) = elapsed.checked_sub(previous) else {
            self.len = 0;
            self.next = 0;
            return;
        };
        if delta.is_zero() {
            return;
        }
        // Truncate fractional microseconds after subtracting the timestamps.
        // Saturate intervals too large to represent rather than wrapping.
        self.intervals[self.next] = u64::try_from(delta.as_micros()).unwrap_or(u64::MAX);
        self.next = (self.next + 1) % CAPACITY;
        self.len = (self.len + 1).min(CAPACITY);
    }

    /// Call on resume, renderer replacement or a change in timing source.
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// Copy up to 240 recorded intervals for a local graph, oldest first.
    /// The snapshot has no padding, even after a reset or clock regression.
    pub fn samples_us(&self) -> Vec<u64> {
        // Until the first wrap, next == len and the older slice is empty.
        let (newer, older) = self.intervals[..self.len].split_at(self.next);
        [older, newer].concat()
    }

    /// Use nearest rank (ceil of fraction times count, one-based) on a copy
    /// so that a summary cannot disturb eviction order. Empty until two
    /// distinct increasing timestamps have been observed.
    pub fn summary(&self) -> Option<Summary> {
        if self.len == 0 {
            return None;
        }
        let mut copy = self.intervals;
        let sorted = &mut copy[..self.len];
        sorted.sort_unstable();
        let percentile = |p: usize| sorted[(self.len * p).div_ceil(100) - 1];
        Some(Summary {
            samples: self.len,
            p50_us: percentile(50),
            p95_us: percentile(95),
            p99_us: percentile(99),
            max_us: sorted[self.len - 1],
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn baseline_and_duplicates_do_not_invent_intervals() {
        let mut history = FrameHistory::default();
        assert_eq!(history.summary(), None);
        let start = Duration::from_nanos(12_999);
        history.observe(start);
        history.observe(start);
        assert_eq!(history.summary(), None);
        history.observe(start + Duration::from_nanos(1_501));
        assert_eq!(
            history.summary(),
            Some(Summary {
                samples: 1,
                p50_us: 1,
                p95_us: 1,
                p99_us: 1,
                max_us: 1,
            })
        );
    }

    #[test]
    fn nearest_rank_retains_stalls_and_evicts_in_time_order_after_summary() {
        let mut history = FrameHistory::default();
        let mut elapsed = Duration::ZERO;
        history.observe(elapsed);
        for us in (1..=240).rev() {
            elapsed += Duration::from_micros(us * 1000);
            history.observe(elapsed);
        }
        let full = Summary {
            samples: 240,
            p50_us: 120_000,
            p95_us: 228_000,
            p99_us: 238_000,
            max_us: 240_000,
        };
        assert_eq!(history.summary(), Some(full));
        assert_eq!(history.summary(), Some(full));
        elapsed += Duration::from_micros(1);
        history.observe(elapsed);
        assert_eq!(history.summary().unwrap().max_us, 239_000);
        for _ in 0..500 {
            elapsed += Duration::from_micros(17);
            history.observe(elapsed);
        }
        let steady = history.summary().unwrap();
        assert_eq!(steady.samples, 240);
        assert_eq!(steady.p50_us, 17);
        assert_eq!(steady.max_us, 17);
    }

    #[test]
    fn clock_regression_and_explicit_reset_do_not_mix_sessions() {
        let mut history = FrameHistory::default();
        for us in [100, 260, 320, 10] {
            history.observe(Duration::from_micros(us));
        }
        assert_eq!(history.summary(), None);
        history.observe(Duration::from_micros(50));
        assert_eq!(history.summary().unwrap().max_us, 40);
        history.reset();
        history.observe(Duration::from_secs(99));
        assert_eq!(history.summary(), None);
    }

    #[test]
    fn extreme_timestamp_does_not_wrap() {
        let mut history = FrameHistory::default();
        history.observe(Duration::ZERO);
        history.observe(Duration::MAX);
        assert_eq!(history.summary().unwrap().max_us, u64::MAX);
    }

    #[test]
    fn graph_preserves_order_and_matches_summary_across_repeated_wraps() {
        let mut history = FrameHistory::default();
        let mut elapsed = Duration::ZERO;
        history.observe(elapsed);
        for us in (1..=517).rev() {
            elapsed += Duration::from_micros(us);
            history.observe(elapsed);
            if us == 278 || us == 38 || us == 1 {
                let mut graph = history.samples_us();
                assert_eq!(graph, (us..us + 240).rev().collect::<Vec<_>>());
                let summary = history.summary().unwrap();
                assert_eq!(graph.len(), summary.samples);
                graph.sort_unstable();
                assert_eq!(graph[119], summary.p50_us);
                assert_eq!(graph[227], summary.p95_us);
                assert_eq!(graph[237], summary.p99_us);
                assert_eq!(graph[239], summary.max_us);
                assert_eq!(history.samples_us()[0], us + 239);
            }
        }
    }

    #[test]
    fn graph_excludes_stale_slots_and_preserves_real_zeroes() {
        let mut history = FrameHistory::default();
        assert!(history.samples_us().is_empty());
        for us in 0..=250 {
            history.observe(Duration::from_micros(us));
        }
        history.observe(Duration::ZERO);
        assert!(history.samples_us().is_empty());
        for ns in [999, 999, 5_999, 7_000] {
            history.observe(Duration::from_nanos(ns));
        }
        assert_eq!(history.samples_us(), [0, 5, 1]);
        history.reset();
        assert!(history.samples_us().is_empty());
        history.observe(Duration::from_secs(1));
        assert!(history.samples_us().is_empty());
        history.observe(Duration::from_secs(2));
        assert_eq!(history.samples_us(), [1_000_000]);
    }
}
