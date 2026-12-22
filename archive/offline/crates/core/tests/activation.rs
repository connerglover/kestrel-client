// SPDX-License-Identifier: GPL-3.0-only
//! Exercise trusted control freshness through the public API, without game input.
use kestrel_core::activation::{Activation, Binding, Epoch, Presented, Scope, Ticket};
use std::time::Duration;

const SCOPE: Scope = Scope {
    identity: 1,
    profile: 2,
    destination: 3,
    policy: 4,
};
const SLOT: Binding = Binding {
    surface: 10,
    control: 11,
    operation: 12,
    slot: Some(5),
};
const NOW: Duration = Duration::from_millis(100);
const END: Duration = Duration::from_millis(150);

fn fixture() -> (Activation, Epoch, Presented) {
    let mut activation = Activation::default();
    let epoch = activation.begin(SCOPE).unwrap();
    let frame = activation.present(epoch, 7, &[SLOT]).unwrap();
    (activation, epoch, frame)
}

fn issue(active: &mut Activation, frame: Presented, event: u64) -> Ticket {
    active.issue(SCOPE, frame, event, SLOT, NOW, END).unwrap()
}

#[test]
fn identical_identifiers_do_not_transfer_tickets_between_supervisors() {
    let (mut left, epoch, frame) = fixture();
    let (mut right, _, other) = fixture();
    let foreign = issue(&mut left, frame, 1);
    let local = issue(&mut right, other, 1);
    assert!(right.present(epoch, 8, &[SLOT]).is_none());
    assert!(!right.accept(SCOPE, foreign, SLOT, NOW));
    assert!(right.accept(SCOPE, local, SLOT, NOW));

    // A reconnect can legitimately restart both frame and input numbering.
    let old = issue(&mut left, frame, 2);
    left.invalidate();
    let next = left.begin(SCOPE).unwrap();
    let current = left.present(next, 7, &[SLOT]).unwrap();
    let new = issue(&mut left, current, 2);
    assert!(!left.accept(SCOPE, old, SLOT, NOW));
    assert!(left.accept(SCOPE, new, SLOT, NOW));
}

#[test]
fn changing_any_scope_revision_cancels_all_pending_events() {
    for changed in [
        Scope {
            identity: 9,
            ..SCOPE
        },
        Scope {
            profile: 9,
            ..SCOPE
        },
        Scope {
            destination: 9,
            ..SCOPE
        },
        Scope { policy: 9, ..SCOPE },
    ] {
        let (mut active, epoch, frame) = fixture();
        let first = issue(&mut active, frame, 1);
        let second = issue(&mut active, frame, 2);
        assert!(!active.accept(changed, first, SLOT, NOW));
        assert!(!active.accept(SCOPE, second, SLOT, NOW));
        assert!(active.present(epoch, 8, &[SLOT]).is_none());
        assert!(active.begin(changed).is_some());
    }
}

#[test]
fn changed_target_or_frame_cannot_reissue_a_consumed_event() {
    for changed in [
        Binding {
            surface: 13,
            ..SLOT
        },
        Binding {
            control: 13,
            ..SLOT
        },
        Binding {
            operation: 13,
            ..SLOT
        },
        Binding { slot: None, ..SLOT },
        Binding {
            slot: Some(6),
            ..SLOT
        },
    ] {
        let (mut active, epoch, frame) = fixture();
        let first = issue(&mut active, frame, 1);
        assert!(!active.accept(SCOPE, first, changed, NOW));
        assert!(active.issue(SCOPE, frame, 1, SLOT, NOW, END).is_none());
        let old = issue(&mut active, frame, 2);
        let new = active.present(epoch, 8, &[changed]).unwrap();
        assert!(!active.accept(SCOPE, old, SLOT, NOW));
        assert!(active.issue(SCOPE, new, 2, changed, NOW, END).is_none());
        let fresh = active.issue(SCOPE, new, 3, changed, NOW, END).unwrap();
        assert!(active.accept(SCOPE, fresh, changed, NOW));
        assert!(active.issue(SCOPE, new, 3, changed, NOW, END).is_none());
    }
}

#[test]
fn stale_event_cannot_be_rebound_and_foreign_frames_cannot_burn_local_ids() {
    let (mut active, epoch, stale) = fixture();
    let (_, _, unrelated) = fixture();
    let replacement = Binding {
        slot: Some(6),
        ..SLOT
    };
    let current = active.present(epoch, 8, &[replacement]).unwrap();
    assert!(active.issue(SCOPE, stale, 8, SLOT, NOW, END).is_none());
    assert!(
        active
            .issue(SCOPE, current, 8, replacement, NOW, END)
            .is_none()
    );
    assert!(
        active
            .issue(SCOPE, unrelated, u64::MAX, SLOT, NOW, END)
            .is_none()
    );
    let fresh = active
        .issue(SCOPE, current, 9, replacement, NOW, END)
        .unwrap();
    assert!(active.accept(SCOPE, fresh, replacement, NOW));
}

#[test]
fn expiry_is_exclusive_and_clock_rollback_closes_the_session() {
    let (mut active, epoch, frame) = fixture();
    let early = issue(&mut active, frame, 1);
    let expired = issue(&mut active, frame, 2);
    let later = active.issue(SCOPE, frame, 3, SLOT, NOW, END + NOW).unwrap();
    let before = END - Duration::from_nanos(1);
    assert!(active.accept(SCOPE, early, SLOT, before));
    assert!(!active.accept(SCOPE, expired, SLOT, END));
    assert!(!active.accept(SCOPE, later, SLOT, before));
    assert!(active.present(epoch, 8, &[SLOT]).is_none());
}
