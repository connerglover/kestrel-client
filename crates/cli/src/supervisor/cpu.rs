// SPDX-License-Identifier: GPL-3.0-only
//! Per-worker execution CPU, sampled from one cumulative process counter.
//! This can detect an overshoot only once the OS reports it.

use std::{collections::VecDeque, time::Duration};

const WINDOW: Duration = Duration::from_secs(1);
const LIMIT: Duration = Duration::from_millis(20);
const MAX_CHARGES: usize = 1024;

struct Charge {
    end: Duration,
    cpu: Duration,
}

#[derive(Default)]
pub(super) struct CpuBudget {
    previous: Option<(Duration, Duration)>,
    charges: VecDeque<Charge>,
    used: Duration,
    failed: bool,
}

impl CpuBudget {
    /// Take the baseline after validating Ready. Sample before dispatch and
    /// during execution using one monotonic elapsed clock for this process.
    /// A false result retires this budget permanently.
    pub(super) fn observe(&mut self, elapsed: Duration, cpu_total: Duration) -> bool {
        if self.failed {
            return false;
        }
        let Some((last_time, last_cpu)) = self.previous.replace((elapsed, cpu_total)) else {
            return true;
        };
        if elapsed < last_time || cpu_total < last_cpu {
            self.failed = true;
            return false;
        }

        // The increase could have occurred immediately after the last reading,
        // before any charge expired. Check it against that window first. A
        // sparse or coarse counter can therefore overestimate a burst.
        let delta = cpu_total - last_cpu;
        if delta > LIMIT - self.used {
            self.failed = true;
            return false;
        }
        while let Some(oldest) = self.charges.front() {
            if elapsed - oldest.end < WINDOW {
                break;
            }
            self.used -= oldest.cpu;
            self.charges.pop_front();
        }
        if delta.is_zero() {
            return true;
        }

        // The increase could also have occurred at the very end of the
        // interval. Coalescing into the newest endpoint never drops CPU early.
        self.used += delta;
        let full = self.charges.len() == MAX_CHARGES;
        if let Some(last) = self.charges.back_mut()
            && (full || last.end == elapsed)
        {
            last.end = elapsed;
            last.cpu += delta;
        } else {
            self.charges.push_back(Charge {
                end: elapsed,
                cpu: delta,
            });
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ZERO: Duration = Duration::ZERO;
    const TICK: Duration = Duration::from_micros(15_625);
    const NS: Duration = Duration::from_nanos(1);

    #[test]
    fn admission_is_excluded_and_coarse_execution_ticks_are_charged_once() {
        let mut budget = CpuBudget::default();
        let admission = Duration::from_millis(125);
        assert!(budget.observe(admission, admission));
        for time in 126..150 {
            assert!(budget.observe(Duration::from_millis(time), admission));
        }
        assert!(budget.charges.is_empty());
        let time = Duration::from_millis(150);
        assert!(budget.observe(time, admission + TICK));
        assert!(budget.observe(time, admission + TICK));
        assert_eq!(budget.used, TICK);
        assert!(!budget.observe(time + TICK, admission + TICK * 2));
        assert!(!budget.observe(time + WINDOW * 2, admission + TICK * 2));
    }

    #[test]
    fn exact_limit_is_inclusive_and_a_single_nanosecond_over_is_terminal() {
        let mut budget = CpuBudget::default();
        assert!(budget.observe(ZERO, ZERO));
        assert!(budget.observe(LIMIT, TICK));
        assert!(budget.observe(LIMIT, LIMIT));
        assert_eq!(budget.charges.len(), 1);
        assert!(!budget.observe(LIMIT + NS, LIMIT + NS));
        assert!(!budget.observe(Duration::MAX, Duration::MAX));
    }

    #[test]
    fn clock_or_counter_rollback_and_extreme_increases_fail_closed() {
        for (elapsed, total) in [
            (WINDOW - NS, WINDOW),
            (WINDOW, WINDOW - NS),
            (Duration::MAX, Duration::MAX),
        ] {
            let mut budget = CpuBudget::default();
            assert!(budget.observe(WINDOW, WINDOW));
            assert!(!budget.observe(elapsed, total));
            assert!(!budget.observe(WINDOW * 2, WINDOW));
        }
    }

    #[test]
    fn crossing_the_cutoff_during_a_sample_cannot_hide_an_earlier_burst() {
        let mut budget = CpuBudget::default();
        assert!(budget.observe(ZERO, ZERO));
        assert!(budget.observe(TICK, TICK));
        assert!(budget.observe(TICK + WINDOW - NS, TICK));
        assert!(!budget.observe(TICK + WINDOW + TICK, TICK * 2));
    }

    #[test]
    fn expiration_uses_the_interval_end_and_a_fresh_idle_reading() {
        let mut budget = CpuBudget::default();
        assert!(budget.observe(ZERO, ZERO));
        let end = Duration::from_millis(750);
        assert!(budget.observe(end, LIMIT));
        assert!(budget.observe(end + WINDOW - NS, LIMIT));
        assert_eq!(budget.used, LIMIT);
        assert!(budget.observe(end + WINDOW, LIMIT));
        assert_eq!(budget.used, ZERO);
        assert!(budget.observe(end + WINDOW + LIMIT, LIMIT * 2));
    }

    #[test]
    fn dense_observations_coalesce_without_losing_or_expiring_cpu_early() {
        let mut budget = CpuBudget::default();
        assert!(budget.observe(ZERO, ZERO));
        let count = MAX_CHARGES as u64 * 4;
        for n in 1..=count {
            assert!(budget.observe(Duration::from_micros(n), Duration::from_nanos(n)));
        }
        let cpu = Duration::from_nanos(count);
        let end = Duration::from_micros(count);
        assert_eq!(budget.charges.len(), MAX_CHARGES);
        assert_eq!(budget.used, cpu);
        assert!(budget.observe(end + WINDOW - NS, cpu));
        assert_eq!(
            budget.used,
            cpu - Duration::from_nanos(MAX_CHARGES as u64 - 1)
        );
        assert!(budget.observe(end + WINDOW, cpu));
        assert_eq!(budget.used, ZERO);
        assert!(budget.charges.is_empty());
    }
}
