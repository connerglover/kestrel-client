//! Fixed-step timing for offline simulation at normal speed.
//!
//! Supplied 1.8.9 references under `net/minecraft/client/`:
//! `MinecraftClient.java:213,857–878` sets the rate and consumes whole ticks.
//! `render/ClientTickTracker.java:47–57` limits the interval, retains the
//! fractional tick, then caps the work per frame. This clock accepts a monotonic
//! interval directly, without the two-clock drift correction in lines 24–45.
//! The caller excludes pauses and clock discontinuities from elapsed time.

use std::time::Duration;

const TICK_NS: u32 = 50_000_000;
const MAX_STEPS: u32 = 10;

#[derive(Debug, Default)]
pub struct Clock {
    remainder_ns: u32,
}

impl Clock {
    /// Return the number of simulation steps due. Discard excess whole steps
    /// after a stall so later frames do not inherit an unbounded backlog.
    #[must_use]
    pub fn advance(&mut self, elapsed: Duration) -> u32 {
        // One second plus the previous sub-tick remainder fits in u32.
        let elapsed_ns = elapsed.min(Duration::from_secs(1)).as_nanos() as u32;
        let total = self.remainder_ns + elapsed_ns;
        self.remainder_ns = total % TICK_NS;
        (total / TICK_NS).min(MAX_STEPS)
    }

    /// Interpolation weight in [0, 1), independent of rendering cadence.
    pub fn fraction(&self) -> f32 {
        // Rounding the last nanosecond to f32 can produce exactly 1.0.
        let ratio = f64::from(self.remainder_ns) / f64::from(TICK_NS);
        (ratio as f32).min(1.0 - f32::EPSILON / 2.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn carries_partial_time_across_frame_boundaries() {
        let mut clock = Clock::default();
        assert_eq!(clock.fraction(), 0.0);
        assert_eq!(clock.advance(Duration::from_nanos(49_999_999)), 0);
        assert!(clock.fraction() > 0.99 && clock.fraction() < 1.0);
        assert_eq!(clock.advance(Duration::from_nanos(1)), 1);
        assert_eq!(clock.fraction(), 0.0);
    }

    #[test]
    fn twenty_steps_per_second_at_uneven_frame_intervals() {
        let mut clock = Clock::default();
        let mut steps = 0;
        for _ in 0..10 {
            for ms in [7, 12, 81] {
                steps += clock.advance(Duration::from_millis(ms));
            }
        }
        assert_eq!(steps, 20);
        assert_eq!(clock.fraction(), 0.0);
    }

    #[test]
    fn catch_up_drops_only_excess_whole_steps() {
        let mut clock = Clock::default();
        assert_eq!(clock.advance(Duration::from_millis(575)), 10);
        assert_eq!(clock.fraction(), 0.5);
        assert_eq!(clock.advance(Duration::ZERO), 0);
        assert_eq!(clock.advance(Duration::MAX), 10);
        assert_eq!(clock.fraction(), 0.5);
        assert_eq!(clock.advance(Duration::from_millis(25)), 1);
        assert_eq!(clock.fraction(), 0.0);
    }
}
