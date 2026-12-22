use super::tick;
use std::time::Duration;

#[test]
fn advances_only_after_each_complete_tick() {
    for (nanos, expected) in [
        (0, 0),
        (49_999_999, 0),
        (50_000_000, 1),
        (50_000_001, 1),
        (99_999_999, 1),
        (100_000_000, 2),
        (999_999_999, 19),
        (1_000_000_000, 20),
    ] {
        assert_eq!(tick(0, Duration::from_nanos(nanos)), expected, "{nanos} ns");
    }
}

#[test]
fn wraps_both_the_starting_day_and_elapsed_days() {
    assert_eq!(tick(23_999, Duration::from_millis(49)), 23_999);
    assert_eq!(tick(23_999, Duration::from_millis(50)), 0);
    assert_eq!(tick(24_000, Duration::ZERO), 0);
    assert_eq!(tick(72_005, Duration::from_secs(1_200)), 5);
    assert_eq!(tick(71_999, Duration::new(2_400, 100_000_000)), 1);
}

#[test]
fn negative_times_freeze_at_their_unsigned_magnitude() {
    for (day, expected) in [
        (-1, 1),
        (-23_999, 23_999),
        (-24_000, 0),
        (-72_005, 5),
        (i64::MIN, 7_808),
    ] {
        for elapsed in [Duration::ZERO, Duration::from_millis(50), Duration::MAX] {
            assert_eq!(tick(day, elapsed), expected, "{day} at {elapsed:?}");
        }
    }
}

#[test]
fn extreme_times_preserve_the_day_phase_without_overflow() {
    assert_eq!(tick(i64::MAX, Duration::ZERO), 7_807);
    assert_eq!(tick(i64::MAX, Duration::from_millis(50)), 7_808);
    // u64::MAX seconds leaves 15 seconds in a 1,200-second day.
    // The final 999,999,999 ns add another 19 whole ticks.
    assert_eq!(tick(0, Duration::MAX), 319);
    assert_eq!(tick(i64::MAX, Duration::MAX), 8_126);
}
