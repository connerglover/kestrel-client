//! Rolling dispatch limits from docs/design.md, “Limits and containment”.
//! One probe activation may run one private pump per distinct display role
//! (FPS and keys), with one slot per budget and no restart. Translating a
//! monotonic clock's origin preserves every rolling one-second interval, so
//! the sum of the two per-slot ceilings bounds each shared interval.
//!
//! A third independent role could exceed the event ceiling. Before adding
//! roles, parallel copies or restarts, share one ledger across all dispatchers
//! and retain charges through replacement until they expire. Queue limits,
//! scheduling, CPU accounting and the wall watchdog remain separate controls.

use std::collections::VecDeque;
use std::sync::Arc;
use std::time::Duration;

const SLOTS: usize = 8;
const CALL_FUEL: u64 = 50_000;
const SLOT_FUEL: u64 = 2_000_000;
const TOTAL_FUEL: u64 = 8_000_000;
const SLOT_EVENTS: usize = 512;
const TOTAL_EVENTS: usize = 1_024;

const PRIVATE_ROLES: usize = 2;
const _: () = {
    assert!(PRIVATE_ROLES <= SLOTS);
    assert!(PRIVATE_ROLES * SLOT_EVENTS <= TOTAL_EVENTS);
    assert!(PRIVATE_ROLES as u64 * SLOT_FUEL <= TOTAL_FUEL);
};

/// One dispatch in one budget. Dropping a ticket leaves its full charge in place.
#[derive(Debug)]
pub struct Ticket {
    owner: Arc<()>,
    sequence: u64,
}

struct Dispatch {
    time: Duration,
    slot: usize,
    used: Option<u64>,
}

#[derive(Default)]
struct Charges {
    events: usize,
    fuel: u64,
}

#[derive(Default)]
pub struct Budget {
    owner: Arc<()>,
    last: Duration,
    next: u64,
    window: VecDeque<Dispatch>,
    slots: [Charges; SLOTS],
    total_fuel: u64,
}

impl Budget {
    /// Charge one event and its maximum fuel before dispatch. Use elapsed time
    /// from one monotonic origin per ledger, including on denied attempts.
    pub fn reserve(&mut self, slot: usize, now: Duration) -> Option<Ticket> {
        if now < self.last {
            return None;
        }
        self.last = now;
        while let Some(oldest) = self.window.front() {
            if now - oldest.time < Duration::from_secs(1) {
                break;
            }
            let fuel = oldest.used.unwrap_or(CALL_FUEL);
            let charges = &mut self.slots[oldest.slot];
            charges.events -= 1;
            charges.fuel -= fuel;
            self.total_fuel -= fuel;
            self.window.pop_front();
        }

        let charges = self.slots.get_mut(slot)?;
        if charges.events >= SLOT_EVENTS
            || self.window.len() >= TOTAL_EVENTS
            || charges.fuel + CALL_FUEL > SLOT_FUEL
            || self.total_fuel + CALL_FUEL > TOTAL_FUEL
        {
            return None;
        }

        let sequence = self.next;
        self.next = sequence.checked_add(1)?;
        charges.events += 1;
        charges.fuel += CALL_FUEL;
        self.total_fuel += CALL_FUEL;
        self.window.push_back(Dispatch {
            time: now,
            slot,
            used: None,
        });
        Some(Ticket {
            owner: Arc::clone(&self.owner),
            sequence,
        })
    }

    /// Refund only unused fuel. Even a zero-cost reply consumes its event.
    /// Invalid usage burns the reservation and signals failure to the caller.
    pub fn settle(&mut self, ticket: Ticket, used: u64) -> bool {
        if !Arc::ptr_eq(&self.owner, &ticket.owner) {
            return false;
        }
        // Successful reservations are consecutive. Only the oldest expire.
        let first = self.next - self.window.len() as u64;
        let Some(index) = ticket.sequence.checked_sub(first) else {
            return false;
        };
        let Some(dispatch) = self.window.get_mut(index as usize) else {
            return false;
        };
        if dispatch.used.is_some() {
            return false;
        }
        let charged = used.min(CALL_FUEL);
        dispatch.used = Some(charged);
        let refund = CALL_FUEL - charged;
        self.slots[dispatch.slot].fuel -= refund;
        self.total_fuel -= refund;
        used <= CALL_FUEL
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const START: Duration = Duration::ZERO;

    #[test]
    fn private_role_event_bursts_share_the_same_rolling_ceiling() {
        let mut fps = Budget::default();
        let mut keys = Budget::default();
        // Keys started 350 ms later. Dispatch both bursts at the same instant.
        let offset = Duration::from_millis(350);
        for _ in 0..512 {
            let frame = fps.reserve(0, offset).unwrap();
            let mask = keys.reserve(1, START).unwrap();
            assert!(fps.settle(frame, 1));
            assert!(keys.settle(mask, 1));
        }
        let second = Duration::from_secs(1);
        let before = second - Duration::from_nanos(1);
        assert!(fps.reserve(0, offset + before).is_none());
        assert!(keys.reserve(1, before).is_none());
        assert_eq!(fps.window.len() + keys.window.len(), 1_024);
        assert!(fps.reserve(0, offset + second).is_some());
        assert!(keys.reserve(1, second).is_some());
        assert_eq!(fps.window.len() + keys.window.len(), 2);
    }

    #[test]
    fn private_roles_retain_failed_fuel_charges_and_expire_independently() {
        let mut fps = Budget::default();
        let mut keys = Budget::default();
        let later = Duration::from_millis(100);
        for _ in 0..40 {
            let frame = fps.reserve(0, START).unwrap();
            let mask = keys.reserve(1, later).unwrap();
            // A ticket from the other pump cannot free either reservation.
            assert!(!keys.settle(frame, 0));
            assert!(keys.settle(mask, 50_000));
        }
        assert!(fps.reserve(0, later).is_none());
        assert!(keys.reserve(1, later).is_none());
        assert_eq!(fps.total_fuel + keys.total_fuel, 4_000_000);
        let second = Duration::from_secs(1);
        assert!(fps.reserve(0, second).is_some());
        assert!(keys.reserve(1, second).is_none());
        assert_eq!(fps.total_fuel + keys.total_fuel, 2_050_000);
        assert!(keys.reserve(1, second + later).is_some());
    }

    #[test]
    fn event_limits_survive_full_refunds_and_roll_individually() {
        let mut budget = Budget::default();
        let later = Duration::from_millis(600);
        for slot in [0, 7] {
            let ticket = budget.reserve(slot, START).unwrap();
            assert!(budget.settle(ticket, 0));
        }
        for slot in [0, 7] {
            for _ in 1..512 {
                let ticket = budget.reserve(slot, later).unwrap();
                assert!(budget.settle(ticket, 0));
            }
            assert!(budget.reserve(slot, later).is_none());
        }
        assert!(
            budget
                .reserve(1, Duration::from_nanos(999_999_999))
                .is_none()
        );
        let boundary = Duration::from_secs(1);
        assert!(budget.reserve(0, boundary).is_some());
        assert!(budget.reserve(0, boundary).is_none());
        assert!(budget.reserve(7, boundary).is_some());
        assert!(budget.reserve(1, boundary).is_none());
    }

    #[test]
    fn combined_and_individual_fuel_limits_include_unsettled_work() {
        let mut budget = Budget::default();
        let first = budget.reserve(0, START).unwrap();
        for _ in 1..40 {
            assert!(budget.reserve(0, START).is_some());
        }
        assert!(budget.reserve(0, START).is_none());
        for slot in 1..4 {
            for _ in 0..40 {
                assert!(budget.reserve(slot, START).is_some());
            }
        }
        assert!(budget.reserve(4, START).is_none());
        assert!(budget.settle(first, 0));
        assert!(budget.reserve(4, START).is_some());
        assert!(budget.reserve(0, START).is_none());
        assert!(budget.reserve(0, Duration::MAX).is_some());
    }

    #[test]
    fn out_of_order_replies_refund_exactly_once() {
        let mut budget = Budget::default();
        let first = budget.reserve(0, START).unwrap();
        let second = budget.reserve(0, START).unwrap();
        let replay = Ticket {
            owner: Arc::clone(&second.owner),
            sequence: second.sequence,
        };
        for _ in 2..40 {
            assert!(budget.reserve(0, START).is_some());
        }
        assert!(budget.settle(second, 1));
        assert!(!budget.settle(replay, 0));
        assert!(budget.reserve(0, START).is_none());
        assert!(budget.settle(first, 49_999));
        assert!(budget.reserve(0, START).is_some());
        assert!(budget.reserve(0, START).is_none());
    }

    #[test]
    fn rejects_foreign_expired_and_excessive_replies() {
        let mut budget = Budget::default();
        let other = Budget::default().reserve(0, START).unwrap();
        let old = budget.reserve(0, START).unwrap();
        assert!(!budget.settle(other, 0));
        let now = Duration::from_secs(1);
        let current = budget.reserve(0, now).unwrap();
        assert!(!budget.settle(old, 0));
        assert!(!budget.settle(current, u64::MAX));
        for _ in 1..40 {
            let ticket = budget.reserve(0, now).unwrap();
            assert!(budget.settle(ticket, 50_000));
        }
        assert!(budget.reserve(0, now).is_none());
        assert!(budget.reserve(1, START).is_none());
        assert!(budget.reserve(8, now).is_none());
        assert!(budget.reserve(usize::MAX, now).is_none());
        assert!(budget.reserve(7, now).is_some());
    }

    #[test]
    fn rolling_limits_match_recomputed_dispatch_ledger() {
        // Independent oracle in integer microseconds, keyed by attempt number
        // rather than ticket sequence. Recompute all charges before each call.
        struct Row {
            attempt: usize,
            expires: u64,
            slot: usize,
            fuel: u64,
        }
        let mut ledger = Vec::<Row>::new();
        let mut replies = Vec::new();
        let mut budget = Budget::default();
        let mut clock = 0;
        let mut saturated = [false; 4];
        let mut expired = 0;

        for attempt in 0..16_384_usize {
            // Alternate bursts on one worker and across eight workers. Cheap
            // and expensive phases stress the event and fuel ceilings in turn.
            let phase = (attempt / 2048) % 4;
            let slot = if phase % 2 == 0 { 3 } else { attempt % 8 };
            let mut now = attempt as u64 * 500;
            if attempt % 131 == 130 {
                now -= 1_000;
            }
            let monotonic = now >= clock;
            clock = clock.max(now);
            ledger.retain(|entry| entry.expires > clock);
            let (mut events, mut fuel, mut total) = (0, 0, 0);
            for entry in &ledger {
                total += entry.fuel;
                if entry.slot == slot {
                    events += 1;
                    fuel += entry.fuel;
                }
            }
            let full = [
                events >= 512,
                ledger.len() >= 1024,
                fuel > 1_950_000,
                total > 7_950_000,
            ];
            let ticket = budget.reserve(slot, Duration::from_micros(now));
            let expected = monotonic && !full.contains(&true);
            assert_eq!(ticket.is_some(), expected, "reservation {attempt}");
            if monotonic && full.iter().filter(|&&hit| hit).count() == 1 {
                saturated[full.iter().position(|&hit| hit).unwrap()] = true;
            }
            if let Some(ticket) = ticket {
                ledger.push(Row {
                    attempt,
                    expires: clock + 1_000_000,
                    slot,
                    fuel: 50_000,
                });
                // Replies arrive out of order, occasionally after expiry.
                let delay = if attempt % 97 == 0 {
                    2010
                } else {
                    attempt % 11
                };
                let used = match (attempt % 67, phase) {
                    (0, _) => 50_001,
                    (_, 0 | 1) => attempt as u64 % 127,
                    _ => 32_768 + attempt as u64 % 16_384,
                };
                replies.push((attempt + delay, attempt, ticket, used));
            }

            for index in (0..replies.len()).rev() {
                if replies[index].0 != attempt {
                    continue;
                }
                let (_, id, ticket, used) = replies.swap_remove(index);
                let valid = if let Some(entry) = ledger.iter_mut().find(|e| e.attempt == id) {
                    entry.fuel = used.min(50_000);
                    used <= 50_000
                } else {
                    expired += 1;
                    false
                };
                assert_eq!(
                    budget.settle(ticket, used),
                    valid,
                    "reply {id} at {attempt}"
                );
            }
        }
        assert_eq!(saturated, [true; 4], "exercise each ceiling independently");
        assert!(expired > 0);
    }
}
