// SPDX-License-Identifier: GPL-3.0-only
//! HOST-04. In-process lifecycle checks use synthetic, already trusted inputs.
//! These tests neither authenticate a channel nor dispatch gameplay operations.
#![forbid(unsafe_code)]

use kestrel_core::{
    activation::{Binding, Epoch, PointerEvent, Presented, Scope},
    hit::{PixelTargets, Target},
    session::{Change, Session},
    signals::{Action, Delivery},
    viewport::Viewport,
};
use std::time::Duration;

const SCOPE: Scope = Scope {
    identity: 1,
    profile: 2,
    destination: 3,
    policy: 4,
};
const CONTROL: Binding = Binding {
    surface: 8,
    control: 10,
    operation: 12,
    slot: Some(1),
};
const HIT: [f32; 2] = [14.0, 14.0];
const NOW: Duration = Duration::from_millis(10);
const END: Duration = Duration::from_millis(50);

fn targets() -> PixelTargets {
    let target = Target {
        id: CONTROL.control,
        rect: [5.0, 5.0, 10.0, 10.0],
        clip: [0.0, 0.0, 24.0, 24.0],
    };
    PixelTargets::new(Viewport::new(48, 48, 2.0).unwrap(), &[target]).unwrap()
}

fn pointer(sequence: u64) -> PointerEvent {
    PointerEvent {
        sequence,
        pointer: 7,
        button: 0,
    }
}

fn active() -> (Session, Epoch, Presented) {
    let mut session = Session::default();
    let epoch = session.begin(SCOPE).unwrap();
    let frame = session.present(epoch, 1, targets(), &[CONTROL]).unwrap();
    assert!(session.transition(epoch, Action::Forward, true));
    assert_eq!(session.sample(epoch, 1), Some(1));
    assert_eq!(session.deliver(1, 1), Delivery::Applied);
    assert_eq!(session.visible(), 1);
    (session, epoch, frame)
}

#[test]
fn authority_loss_clears_highlights_and_revokes_pending_work_before_restart() {
    for change in [
        Change::FocusLost,
        Change::Transfer,
        Change::Disconnect,
        Change::PolicyExpired,
        Change::Revoked,
        Change::ProfileChanged,
        Change::IdentityChanged,
    ] {
        let (mut session, old, frame) = active();
        let ticket = session.issue(frame, 1, HIT, NOW, END).unwrap();
        let press = session.press(frame, pointer(2), HIT, NOW, END).unwrap();
        assert!(session.transition(old, Action::Jump, true));
        assert_eq!(session.sample(old, 2), Some(17));

        session.invalidate(change);
        assert_eq!(session.visible(), 0);
        assert!(!session.check_scope(SCOPE));
        assert!(!session.transition(old, Action::Forward, true));
        assert!(session.present(old, 2, targets(), &[CONTROL]).is_none());

        // Same scope, frame, event IDs, pointer and mask. Only the epoch changes.
        let fresh = session.begin(SCOPE).unwrap();
        assert!(fresh != old);
        let next = session.present(fresh, 1, targets(), &[CONTROL]).unwrap();
        let current = session.issue(next, 1, HIT, NOW, END).unwrap();
        let held = session.press(next, pointer(2), HIT, NOW, END).unwrap();
        assert!(!session.accept(ticket, HIT, NOW));
        assert!(!session.release(next, pointer(3), press, HIT, NOW));
        assert!(session.accept(current, HIT, NOW));
        assert!(session.release(next, pointer(3), held, HIT, NOW));

        assert!(session.transition(fresh, Action::Forward, true));
        assert!(session.transition(fresh, Action::Jump, true));
        assert_eq!(session.sample(fresh, 3), None);
        assert_eq!(session.deliver(2, 1), Delivery::Rejected);
        assert_eq!(session.deliver(2, 17), Delivery::Cancelled);
        assert_eq!(session.visible(), 0);
        assert_eq!(session.sample(fresh, 4), Some(17));
        assert_eq!(session.deliver(2, 17), Delivery::Rejected);
        assert_eq!(session.deliver(4, 17), Delivery::Applied);
        assert_eq!(session.visible(), 17);
    }
}

#[test]
fn foreign_epoch_cannot_cancel_or_consume_matching_local_work() {
    let (mut local, epoch, frame) = active();
    let (mut other, foreign, other_frame) = active();
    let ticket = local.issue(frame, 1, HIT, NOW, END).unwrap();
    let press = local.press(frame, pointer(2), HIT, NOW, END).unwrap();
    let wrong_ticket = other.issue(other_frame, 1, HIT, NOW, END).unwrap();
    let wrong_press = other.press(other_frame, pointer(2), HIT, NOW, END).unwrap();

    assert!(!local.invalidate_if_current(foreign, Change::Disconnect));
    assert!(!local.transition(foreign, Action::Forward, false));
    assert!(local.present(foreign, 2, targets(), &[CONTROL]).is_none());
    assert!(local.issue(other_frame, u64::MAX, HIT, NOW, END).is_none());
    // A foreign ticket cannot roll back this channel's clock either.
    assert!(!local.accept(wrong_ticket, HIT, Duration::ZERO));
    assert!(!local.release(frame, pointer(3), wrong_press, HIT, NOW));
    assert_eq!(local.visible(), 1);
    assert!(local.accept(ticket, HIT, NOW));
    assert!(local.release(frame, pointer(3), press, HIT, NOW));
    assert!(local.invalidate_if_current(epoch, Change::Disconnect));
    assert_eq!(local.visible(), 0);
    assert_eq!(other.visible(), 1);
}

#[test]
fn late_loss_notification_cannot_end_a_replacement_epoch() {
    let (mut session, old, _) = active();
    assert!(session.invalidate_if_current(old, Change::Transfer));
    assert!(!session.invalidate_if_current(old, Change::Transfer));
    let next = session.begin(SCOPE).unwrap();
    let frame = session.present(next, 1, targets(), &[CONTROL]).unwrap();
    let ticket = session.issue(frame, 1, HIT, NOW, END).unwrap();
    assert!(!session.invalidate_if_current(old, Change::Revoked));
    assert!(session.check_scope(SCOPE));
    assert!(session.accept(ticket, HIT, NOW));
    assert!(session.invalidate_if_current(next, Change::Revoked));
    assert!(!session.check_scope(SCOPE));
}

#[test]
fn stale_cancellations_cannot_free_a_new_ticket_or_gesture() {
    let (mut session, _, frame) = active();
    let old_ticket = session.issue(frame, 1, HIT, NOW, END).unwrap();
    let old_press = session.press(frame, pointer(2), HIT, NOW, END).unwrap();
    session.invalidate(Change::Disconnect);
    let epoch = session.begin(SCOPE).unwrap();
    let next = session.present(epoch, 1, targets(), &[CONTROL]).unwrap();
    let ticket = session.issue(next, 1, HIT, NOW, END).unwrap();
    let press = session.press(next, pointer(2), HIT, NOW, END).unwrap();
    assert!(!session.cancel(old_ticket));
    assert!(!session.cancel_press(old_press));
    assert!(session.cancel(ticket));
    assert!(session.cancel_press(press));
    assert!(session.press(next, pointer(2), HIT, NOW, END).is_none());
    let retry = session.press(next, pointer(3), HIT, NOW, END).unwrap();
    assert!(session.release(next, pointer(4), retry, HIT, NOW));
}

#[test]
fn a_miss_consumes_its_event_even_if_retried_over_an_enabled_control() {
    let (mut session, _, frame) = active();
    let outside = [30.0, 14.0]; // Excluded right edge at scale 2.
    assert!(session.issue(frame, 1, outside, NOW, END).is_none());
    assert!(session.issue(frame, 1, HIT, NOW, END).is_none());
    let ticket = session.issue(frame, 2, HIT, NOW, END).unwrap();
    assert!(!session.accept(ticket, outside, NOW));
    assert!(session.issue(frame, 2, HIT, NOW, END).is_none());
    let fresh = session.issue(frame, 3, HIT, NOW, END).unwrap();
    assert!(session.accept(fresh, HIT, NOW));
}

#[test]
fn each_scope_change_closes_the_epoch_even_if_the_old_values_return() {
    for changed in [
        Scope {
            identity: 11,
            ..SCOPE
        },
        Scope {
            profile: 12,
            ..SCOPE
        },
        Scope {
            destination: 13,
            ..SCOPE
        },
        Scope {
            policy: 14,
            ..SCOPE
        },
    ] {
        let (mut session, epoch, frame) = active();
        let ticket = session.issue(frame, 1, HIT, NOW, END).unwrap();
        assert!(!session.check_scope(changed));
        assert_eq!(session.visible(), 0);
        assert!(!session.check_scope(SCOPE));
        assert!(!session.accept(ticket, HIT, NOW));
        assert!(session.sample(epoch, 2).is_none());
        assert!(session.begin(changed).is_some());
        assert_eq!(session.visible(), 0);
    }
}

#[test]
fn rollback_or_rejected_current_redraw_revokes_input_and_presentation() {
    // Losing the target must not bypass the clock check on a current ticket.
    for point in [HIT, [0.0, 0.0]] {
        let (mut clock, _, frame) = active();
        let ticket = clock.issue(frame, 1, HIT, NOW, END).unwrap();
        assert!(!clock.accept(ticket, point, Duration::ZERO));
        assert_eq!(clock.visible(), 0);
        assert!(!clock.check_scope(SCOPE));
    }

    let (mut view, epoch, frame) = active();
    let press = view.press(frame, pointer(1), HIT, NOW, END).unwrap();
    assert!(view.present(epoch, 1, targets(), &[CONTROL]).is_none());
    assert_eq!(view.visible(), 0);
    assert!(!view.release(frame, pointer(2), press, HIT, NOW));
    assert!(!view.check_scope(SCOPE));
}
