// SPDX-License-Identifier: GPL-3.0-only
//! In-process freshness checks for trusted presentation code. This module cannot
//! authenticate input, grant access or execute an action. Keep it off guest APIs.

use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

const MAX_PENDING: usize = 32;
/// Upper bound on trusted control bindings retained for one presented frame.
pub const MAX_BINDINGS: usize = 256;

/// Local revision counters only. Never pass account identifiers or credentials.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Scope {
    pub identity: u64,
    pub profile: u64,
    pub destination: u64,
    pub policy: u64,
}

/// An exact host-owned mapping, including the slot when applicable.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Binding {
    pub surface: u64,
    pub control: u64,
    pub operation: u64,
    pub slot: Option<u32>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Epoch(u64);

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Presented {
    epoch: Epoch,
    number: u64,
}

/// Issued only for a focused, hit-tested event. Never serialize this handle.
#[must_use = "accept the ticket or cancel it to free the pending slot"]
pub struct Ticket {
    frame: Presented,
    event: u64,
}

/// Host-local pointer identity and button. Use the same increasing sequence
/// for both edges, misses and one-frame events, never raw guest input.
#[derive(Clone, Copy)]
pub struct PointerEvent {
    pub sequence: u64,
    pub pointer: u64,
    pub button: u16,
}

/// A press that may span redraws while the original binding remains available.
#[must_use = "release or cancel this press to free the pending slot"]
pub struct Press {
    epoch: Epoch,
    event: u64,
}

struct Pending {
    event: u64,
    // Only pointer presses can outlive the frame in which they started.
    contact: Option<(u64, u16)>,
    binding: Binding,
    expires: Duration,
}

struct Session {
    epoch: Epoch,
    scope: Scope,
    frame: Option<Presented>,
    controls: Vec<Binding>,
    pending: Vec<Pending>,
    last_event: Option<u64>,
    clock: Duration,
}

impl Session {
    fn drop_contact(&mut self, event: PointerEvent) -> bool {
        let contact = Some((event.pointer, event.button));
        let before = self.pending.len();
        self.pending.retain(|item| item.contact != contact);
        before != self.pending.len()
    }

    fn reserve(&mut self, item: Pending) -> Option<()> {
        if item.expires <= self.clock
            || self.pending.len() >= MAX_PENDING
            || self.controls.binary_search(&item.binding).is_err()
        {
            return None;
        }
        self.pending.push(item);
        Some(())
    }

    fn take_pending(&mut self, ticket: Ticket) -> Option<Pending> {
        if self.frame != Some(ticket.frame) {
            return None;
        }
        let index = self
            .pending
            .iter()
            .position(|item| item.event == ticket.event && item.contact.is_none())?;
        Some(self.pending.swap_remove(index))
    }

    fn take_press(&mut self, press: Press) -> Option<Pending> {
        if press.epoch != self.epoch {
            return None;
        }
        let index = self
            .pending
            .iter()
            .position(|item| item.event == press.event && item.contact.is_some())?;
        Some(self.pending.swap_remove(index))
    }
}

/// Start closed. Invalidate before draining, on focus loss, device or policy
/// changes, and before any identity switch. Only begin after clean handoff.
#[derive(Default)]
pub struct Activation {
    active: Option<Session>,
}

impl Activation {
    pub(crate) fn is_active(&self) -> bool {
        self.active.is_some()
    }

    /// Consume a missed hit so the event cannot be rebound later.
    pub(crate) fn miss(&mut self, scope: Scope, frame: Presented, event: u64, now: Duration) {
        let _ = self.next_event(scope, frame, event, now);
    }

    /// Never reuse an epoch, even across independent supervisors in this process.
    pub fn begin(&mut self, scope: Scope) -> Option<Epoch> {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        if self.active.is_some() {
            return None;
        }
        let epoch = Epoch(
            NEXT.fetch_update(Ordering::Relaxed, Ordering::Relaxed, |n| n.checked_add(1))
                .ok()?,
        );
        self.active = Some(Session {
            epoch,
            scope,
            frame: None,
            controls: Vec::new(),
            pending: Vec::new(),
            last_event: None,
            clock: Duration::ZERO,
        });
        Some(epoch)
    }

    pub fn invalidate(&mut self) {
        self.active = None;
    }

    /// Call after presentation, never at submission. Delayed notifications for
    /// older frames or epochs are ignored. If presentation fails, or the visible
    /// frame changed and this returns None, the caller must [invalidate](Self::invalidate)
    /// before processing input. Restart the epoch before frame numbers wrap.
    /// Supply enabled, visible bindings on every presentation. Omitting or
    /// changing a binding cancels its presses, even if restored on a later frame.
    pub fn present(
        &mut self,
        epoch: Epoch,
        number: u64,
        controls: &[Binding],
    ) -> Option<Presented> {
        let session = self.active.as_mut()?;
        if session.epoch != epoch || session.frame.is_some_and(|frame| number <= frame.number) {
            return None;
        }
        if controls.len() > MAX_BINDINGS {
            self.invalidate();
            return None;
        }
        session.controls.clear();
        session.controls.extend_from_slice(controls);
        session.controls.sort_unstable();
        if session.controls.windows(2).any(|pair| {
            let (a, b) = (pair[0], pair[1]);
            (a.surface, a.control, a.operation) == (b.surface, b.control, b.operation)
        }) {
            self.invalidate();
            return None;
        }
        session.pending.retain(|item| {
            item.contact.is_some() && session.controls.binary_search(&item.binding).is_ok()
        });
        let frame = Presented { epoch, number };
        session.frame = Some(frame);
        Some(frame)
    }

    // Pass live scope from the supervisor, never a copy supplied by a reply.
    fn current(&mut self, scope: Scope, frame: Presented, now: Duration) -> Option<&mut Session> {
        let session = self.active.as_ref()?;
        // A different frame or supervisor cannot advance or roll back this clock.
        if session.frame != Some(frame) {
            return None;
        }
        if session.scope != scope || now < session.clock {
            self.invalidate();
            return None;
        }
        let session = self.active.as_mut()?;
        session.clock = now;
        session.pending.retain(|item| now < item.expires);
        Some(session)
    }

    fn next_event(
        &mut self,
        scope: Scope,
        frame: Presented,
        event: u64,
        now: Duration,
    ) -> Option<&mut Session> {
        let session = self.active.as_mut()?;
        if session.epoch != frame.epoch {
            return None;
        }
        // A late event in this epoch must not be rebound to a newer frame.
        let duplicate = session.last_event.is_some_and(|last| event <= last);
        if !duplicate {
            session.last_event = Some(event);
        }
        let session = self.current(scope, frame, now)?;
        (!duplicate).then_some(session)
    }

    /// Use a strictly increasing event sequence for the entire epoch. Times
    /// share one monotonic origin. Even a denied current event cannot be retried.
    pub fn issue(
        &mut self,
        scope: Scope,
        frame: Presented,
        event: u64,
        binding: Binding,
        now: Duration,
        expires: Duration,
    ) -> Option<Ticket> {
        self.next_event(scope, frame, event, now)?
            .reserve(Pending {
                event,
                contact: None,
                binding,
                expires,
            })?;
        Some(Ticket { frame, event })
    }

    // A second down, or an up paired with the wrong handle, breaks contact
    // continuity. Even a late event does this, without advancing the clock.
    // Foreign epochs and replayed sequences cannot cancel other contacts.
    fn pointer_edge(
        &mut self,
        scope: Scope,
        frame: Presented,
        event: PointerEvent,
        now: Duration,
    ) -> Option<&mut Session> {
        if let Some(session) = self.active.as_mut()
            && session.epoch == frame.epoch
            && session.frame != Some(frame)
            && session.last_event.is_none_or(|last| event.sequence > last)
        {
            session.drop_contact(event);
        }
        let session = self.next_event(scope, frame, event.sequence, now)?;
        (!session.drop_contact(event)).then_some(session)
    }

    /// Start a gesture on the topmost enabled binding of the presented snapshot.
    /// Pass None on misses or disabled overlays. Invalidate on focus loss.
    pub fn press(
        &mut self,
        scope: Scope,
        frame: Presented,
        event: PointerEvent,
        hit: Option<Binding>,
        now: Duration,
        expires: Duration,
    ) -> Option<Press> {
        let session = self.pointer_edge(scope, frame, event, now)?;
        session.reserve(Pending {
            event: event.sequence,
            contact: Some((event.pointer, event.button)),
            binding: hit?,
            expires,
        })?;
        Some(Press {
            epoch: frame.epoch,
            event: event.sequence,
        })
    }

    /// Re-pick using the currently presented snapshot. Never reuse the press
    /// hit or fall through an obscuring control. Every attempt consumes the
    /// handle. A match establishes freshness only and performs no action.
    #[must_use]
    pub fn release(
        &mut self,
        scope: Scope,
        frame: Presented,
        event: PointerEvent,
        press: Press,
        hit: Option<Binding>,
        now: Duration,
    ) -> bool {
        let Some(session) = self.active.as_mut() else {
            return false;
        };
        if press.epoch != session.epoch {
            return false;
        }
        // Remove first so a stale frame or duplicate event cannot leak a slot.
        let held = session.take_press(press);
        self.pointer_edge(scope, frame, event, now).is_some()
            && held.is_some_and(|item| {
                now < item.expires
                    && item.contact == Some((event.pointer, event.button))
                    && hit == Some(item.binding)
            })
    }

    /// Drop a held pointer without activation, e.g. after pointer capture loss.
    #[must_use]
    pub fn cancel_press(&mut self, press: Press) -> bool {
        self.active
            .as_mut()
            .and_then(|session| session.take_press(press))
            .is_some()
    }

    /// Abandon an event, for example on release outside all controls. Returns
    /// true only if a pending entry was removed. Cancellation never authorizes
    /// an action or makes its event number reusable.
    #[must_use]
    pub fn cancel(&mut self, ticket: Ticket) -> bool {
        self.active
            .as_mut()
            .and_then(|session| session.take_pending(ticket))
            .is_some()
    }

    /// Recheck the current allowed binding at dispatch. For release-triggered
    /// actions use the release hit, never a cached press target. If no target
    /// qualifies, [cancel](Self::cancel). A mismatch consumes the request.
    /// A match establishes freshness only.
    #[must_use]
    pub fn accept(
        &mut self,
        scope: Scope,
        ticket: Ticket,
        current: Binding,
        now: Duration,
    ) -> bool {
        self.accept_hit(scope, ticket, Some(current), now)
    }

    /// A missed hit consumes the ticket and checks the same clock as a hit.
    #[must_use]
    pub(crate) fn accept_hit(
        &mut self,
        scope: Scope,
        ticket: Ticket,
        current: Option<Binding>,
        now: Duration,
    ) -> bool {
        self.current(scope, ticket.frame, now)
            .and_then(|session| session.take_pending(ticket))
            .is_some_and(|item| Some(item.binding) == current)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCOPE: Scope = Scope {
        identity: 1,
        profile: 2,
        destination: 3,
        policy: 4,
    };
    const CONTROL: Binding = Binding {
        surface: 9,
        control: 10,
        operation: 11,
        slot: Some(0),
    };
    const NOW: Duration = Duration::from_millis(1);
    const END: Duration = Duration::from_millis(2);

    fn setup() -> (Activation, Presented) {
        let mut gate = Activation::default();
        let epoch = gate.begin(SCOPE).unwrap();
        let frame = gate.present(epoch, 1, &[CONTROL]).unwrap();
        (gate, frame)
    }

    fn pointer(sequence: u64) -> PointerEvent {
        PointerEvent {
            sequence,
            pointer: 3,
            button: 1,
        }
    }

    fn held(gate: &mut Activation, frame: Presented) -> Press {
        gate.press(SCOPE, frame, pointer(1), Some(CONTROL), NOW, END)
            .unwrap()
    }

    #[test]
    fn redraws_keep_only_continuously_bound_presses_and_never_extend_expiry() {
        for release in [END - Duration::from_nanos(1), END] {
            let (mut gate, first) = setup();
            let press = held(&mut gate, first);
            let once = gate.issue(SCOPE, first, 2, CONTROL, NOW, END).unwrap();
            let mut frame = first;
            for n in 2..=120 {
                let other = Binding {
                    control: 100 + n,
                    ..CONTROL
                };
                frame = gate.present(first.epoch, n, &[other, CONTROL]).unwrap();
            }
            assert!(!gate.accept(SCOPE, once, CONTROL, NOW));
            assert_eq!(
                gate.release(SCOPE, frame, pointer(3), press, Some(CONTROL), release),
                release < END
            );
            assert!(
                gate.issue(SCOPE, frame, 3, CONTROL, release, END + NOW)
                    .is_none()
            );
        }
    }

    #[test]
    fn a_missing_or_rebound_control_cannot_revive_a_press() {
        for replacement in [
            None,
            Some(Binding {
                surface: 90,
                ..CONTROL
            }),
            Some(Binding {
                control: 91,
                ..CONTROL
            }),
            Some(Binding {
                operation: 92,
                ..CONTROL
            }),
            Some(Binding {
                slot: Some(93),
                ..CONTROL
            }),
        ] {
            let (mut gate, first) = setup();
            let press = held(&mut gate, first);
            gate.present(first.epoch, 2, replacement.as_slice())
                .unwrap();
            let restored = gate.present(first.epoch, 3, &[CONTROL]).unwrap();
            assert!(!gate.release(SCOPE, restored, pointer(2), press, Some(CONTROL), NOW));
            assert!(gate.issue(SCOPE, restored, 2, CONTROL, NOW, END).is_none());
        }
    }

    #[test]
    fn mismatched_pointer_button_event_or_release_hit_consumes_the_press() {
        for (event, hit) in [
            (
                PointerEvent {
                    pointer: 4,
                    ..pointer(2)
                },
                Some(CONTROL),
            ),
            (
                PointerEvent {
                    button: 2,
                    ..pointer(2)
                },
                Some(CONTROL),
            ),
            (pointer(1), Some(CONTROL)),
            (pointer(2), None),
            (
                pointer(2),
                Some(Binding {
                    slot: None,
                    ..CONTROL
                }),
            ),
        ] {
            let (mut gate, frame) = setup();
            let press = held(&mut gate, frame);
            assert!(!gate.release(SCOPE, frame, event, press, hit, NOW));
            // A fresh down on this contact must succeed immediately.
            let fresh = gate
                .press(SCOPE, frame, pointer(3), Some(CONTROL), NOW, END)
                .unwrap();
            assert!(gate.release(SCOPE, frame, pointer(4), fresh, Some(CONTROL), NOW));
        }
    }

    #[test]
    fn stale_release_cannot_be_retried_and_focus_loss_isolates_old_handles() {
        let (mut gate, first) = setup();
        let press = held(&mut gate, first);
        let next = gate.present(first.epoch, 2, &[CONTROL]).unwrap();
        assert!(!gate.release(
            SCOPE,
            first,
            pointer(2),
            press,
            Some(CONTROL),
            Duration::MAX
        ));
        assert!(gate.issue(SCOPE, next, 2, CONTROL, NOW, END).is_none());
        let old = gate
            .press(SCOPE, next, pointer(3), Some(CONTROL), NOW, END)
            .unwrap();
        gate.invalidate();
        let epoch = gate.begin(SCOPE).unwrap();
        let current = gate.present(epoch, 2, &[CONTROL]).unwrap();
        let fresh = gate
            .press(SCOPE, current, pointer(3), Some(CONTROL), NOW, END)
            .unwrap();
        assert!(!gate.release(
            SCOPE,
            current,
            pointer(4),
            old,
            Some(CONTROL),
            Duration::MAX
        ));
        assert!(gate.release(SCOPE, current, pointer(4), fresh, Some(CONTROL), NOW));
    }

    #[test]
    fn scope_or_clock_change_invalidates_held_contacts() {
        for (scope, clock) in [(Scope { policy: 9, ..SCOPE }, NOW), (SCOPE, Duration::ZERO)] {
            let (mut gate, frame) = setup();
            let press = held(&mut gate, frame);
            assert!(!gate.release(scope, frame, pointer(2), press, Some(CONTROL), clock));
            assert!(gate.begin(SCOPE).is_some());
        }
    }

    #[test]
    fn repeated_down_and_misses_do_not_generate_or_recycle_tickets() {
        let (mut gate, frame) = setup();
        let press = held(&mut gate, frame);
        assert!(
            gate.press(SCOPE, frame, pointer(2), Some(CONTROL), NOW, END)
                .is_none()
        );
        assert!(!gate.release(SCOPE, frame, pointer(3), press, Some(CONTROL), NOW));
        assert!(
            gate.press(SCOPE, frame, pointer(4), None, NOW, END)
                .is_none()
        );
        assert!(gate.issue(SCOPE, frame, 4, CONTROL, NOW, END).is_none());
    }

    #[test]
    fn simultaneous_contacts_share_the_ticket_budget_and_cancel_independently() {
        let (mut gate, frame) = setup();
        let mut contacts = Vec::new();
        for id in 0..MAX_PENDING as u64 {
            let event = PointerEvent {
                pointer: id,
                ..pointer(id)
            };
            contacts.push(
                gate.press(SCOPE, frame, event, Some(CONTROL), NOW, END)
                    .unwrap(),
            );
        }
        let next = MAX_PENDING as u64;
        assert!(gate.issue(SCOPE, frame, next, CONTROL, NOW, END).is_none());
        assert!(gate.cancel_press(contacts.pop().unwrap()));
        let ticket = gate
            .issue(SCOPE, frame, next + 1, CONTROL, NOW, END)
            .unwrap();
        assert!(gate.accept(SCOPE, ticket, CONTROL, NOW));
        for press in contacts {
            assert!(gate.cancel_press(press));
        }
    }

    #[test]
    fn one_event_one_consumption_even_if_the_binding_changes() {
        let (mut gate, frame) = setup();
        for (event, binding) in [
            Binding {
                surface: 22,
                ..CONTROL
            },
            Binding {
                control: 33,
                ..CONTROL
            },
            Binding {
                operation: 44,
                ..CONTROL
            },
            Binding {
                slot: None,
                ..CONTROL
            },
            Binding {
                slot: Some(1),
                ..CONTROL
            },
            CONTROL,
        ]
        .into_iter()
        .enumerate()
        {
            let event = event as u64;
            let ticket = gate.issue(SCOPE, frame, event, CONTROL, NOW, END).unwrap();
            assert!(gate.issue(SCOPE, frame, event, CONTROL, NOW, END).is_none());
            assert_eq!(gate.accept(SCOPE, ticket, binding, NOW), binding == CONTROL);
            // Reconstruct a duplicate internally. Public handles aren't clonable.
            assert!(!gate.accept(SCOPE, Ticket { frame, event }, CONTROL, NOW));
        }
    }

    #[test]
    fn unlisted_controls_and_regressing_frames_cannot_issue() {
        let (mut gate, first) = setup();
        let other = Binding {
            operation: 1,
            ..CONTROL
        };
        assert!(gate.issue(SCOPE, first, 1, other, NOW, END).is_none());
        assert!(gate.issue(SCOPE, first, 1, CONTROL, NOW, END).is_none());
        let old = gate.issue(SCOPE, first, 2, CONTROL, NOW, END).unwrap();
        let second = gate.present(first.epoch, 2, &[CONTROL, other]).unwrap();
        assert!(gate.present(first.epoch, 2, &[]).is_none());
        assert!(gate.present(first.epoch, 1, &[]).is_none());
        assert!(!gate.accept(SCOPE, old, CONTROL, NOW));
        assert!(gate.issue(SCOPE, first, 3, CONTROL, NOW, END).is_none());
        assert!(gate.issue(SCOPE, second, 3, CONTROL, NOW, END).is_none());
        assert!(gate.issue(SCOPE, second, 2, CONTROL, NOW, END).is_none());
        let fresh = gate.issue(SCOPE, second, 4, other, NOW, END).unwrap();
        assert!(gate.accept(SCOPE, fresh, other, NOW));
    }

    #[test]
    fn every_scope_change_closes_the_epoch() {
        for changed in [
            Scope {
                identity: 8,
                ..SCOPE
            },
            Scope {
                profile: 8,
                ..SCOPE
            },
            Scope {
                destination: 8,
                ..SCOPE
            },
            Scope { policy: 8, ..SCOPE },
        ] {
            let (mut gate, frame) = setup();
            let ticket = gate.issue(SCOPE, frame, 1, CONTROL, NOW, END).unwrap();
            assert!(gate.begin(changed).is_none());
            assert!(!gate.accept(changed, ticket, CONTROL, NOW));
            assert!(gate.issue(SCOPE, frame, 2, CONTROL, NOW, END).is_none());
            assert!(gate.begin(changed).is_some());
        }
    }

    #[test]
    fn invalidation_and_recreation_never_reuse_tickets() {
        let (mut gate, first) = setup();
        let old = gate.issue(SCOPE, first, 1, CONTROL, NOW, END).unwrap();
        gate.invalidate();
        assert!(gate.present(first.epoch, 2, &[CONTROL]).is_none());
        let epoch = gate.begin(SCOPE).unwrap();
        let next = gate.present(epoch, 1, &[CONTROL]).unwrap();
        let fresh = gate.issue(SCOPE, next, 1, CONTROL, NOW, END).unwrap();
        let (mut other, frame) = setup();
        let foreign = other.issue(SCOPE, frame, 1, CONTROL, NOW, END).unwrap();
        assert!(!gate.accept(SCOPE, old, CONTROL, NOW));
        assert!(!gate.accept(SCOPE, foreign, CONTROL, NOW));
        assert!(gate.accept(SCOPE, fresh, CONTROL, NOW));
    }

    #[test]
    fn stale_and_foreign_frames_cannot_change_the_current_clock() {
        for wrong_time in [Duration::ZERO, Duration::MAX] {
            let (mut gate, stale) = setup();
            let (mut other, foreign) = setup();
            let old = gate.issue(SCOPE, stale, 1, CONTROL, NOW, END).unwrap();
            let unrelated = other.issue(SCOPE, foreign, 2, CONTROL, NOW, END).unwrap();
            let frame = gate.present(stale.epoch, 2, &[CONTROL]).unwrap();
            let local = gate.issue(SCOPE, frame, 2, CONTROL, NOW, END).unwrap();

            assert!(!gate.accept(SCOPE, unrelated, CONTROL, wrong_time));
            assert!(!gate.accept(SCOPE, old, CONTROL, wrong_time));
            assert!(
                gate.issue(SCOPE, stale, 3, CONTROL, wrong_time, END)
                    .is_none()
            );
            assert!(
                gate.issue(SCOPE, foreign, 4, CONTROL, wrong_time, END)
                    .is_none()
            );
            assert!(gate.accept(SCOPE, local, CONTROL, NOW));
            // Only the stale event from our own epoch consumes its sequence.
            assert!(gate.issue(SCOPE, frame, 3, CONTROL, NOW, END).is_none());
            let fresh = gate.issue(SCOPE, frame, 4, CONTROL, NOW, END).unwrap();
            assert!(gate.accept(SCOPE, fresh, CONTROL, NOW));
        }
    }

    #[test]
    fn cancellation_frees_capacity_without_replay_or_cross_session_effects() {
        let (mut gate, frame) = setup();
        let (mut other, foreign) = setup();
        let unrelated = other.issue(SCOPE, foreign, 1, CONTROL, NOW, END).unwrap();
        let mut held: Vec<_> = (1..=MAX_PENDING as u64)
            .map(|event| gate.issue(SCOPE, frame, event, CONTROL, NOW, END).unwrap())
            .collect();
        let next = MAX_PENDING as u64 + 1;
        assert!(!gate.cancel(unrelated));
        assert!(gate.issue(SCOPE, frame, next, CONTROL, NOW, END).is_none());
        assert!(gate.cancel(held.swap_remove(0)));
        assert!(!gate.cancel(Ticket { frame, event: 1 }));
        assert!(!gate.accept(SCOPE, Ticket { frame, event: 1 }, CONTROL, NOW));
        assert!(gate.issue(SCOPE, frame, 1, CONTROL, NOW, END).is_none());
        let fresh = gate
            .issue(SCOPE, frame, next + 1, CONTROL, NOW, END)
            .unwrap();
        assert!(gate.accept(SCOPE, fresh, CONTROL, NOW));
        for ticket in held {
            assert!(gate.accept(SCOPE, ticket, CONTROL, NOW));
        }
    }

    #[test]
    fn expiry_backpressure_and_clock_rollback_fail_closed() {
        let (mut gate, frame) = setup();
        assert!(gate.issue(SCOPE, frame, 0, CONTROL, NOW, NOW).is_none());
        let first = gate.issue(SCOPE, frame, 1, CONTROL, NOW, END).unwrap();
        for event in 2..=MAX_PENDING as u64 {
            assert!(gate.issue(SCOPE, frame, event, CONTROL, NOW, END).is_some());
        }
        assert!(gate.issue(SCOPE, frame, 33, CONTROL, NOW, END).is_none());
        assert!(!gate.accept(SCOPE, first, CONTROL, END));
        let next = gate
            .issue(SCOPE, frame, u64::MAX, CONTROL, END, END + NOW)
            .unwrap();
        assert!(
            gate.issue(SCOPE, frame, 0, CONTROL, END, END + NOW)
                .is_none()
        );
        assert!(!gate.accept(SCOPE, next, CONTROL, NOW));
        assert!(gate.begin(SCOPE).is_some());
    }

    #[test]
    fn ambiguous_and_oversized_new_presentations_drop_old_controls() {
        let ambiguous = [
            CONTROL,
            Binding {
                slot: Some(2),
                ..CONTROL
            },
        ];
        let oversized = [CONTROL; MAX_BINDINGS + 1];
        for invalid in [ambiguous.as_slice(), oversized.as_slice()] {
            let (mut gate, frame) = setup();
            let old = gate.issue(SCOPE, frame, 1, CONTROL, NOW, END).unwrap();
            assert!(gate.present(frame.epoch, 2, invalid).is_none());
            assert!(!gate.accept(SCOPE, old, CONTROL, NOW));
            assert!(gate.begin(SCOPE).is_some());
        }
    }
}
