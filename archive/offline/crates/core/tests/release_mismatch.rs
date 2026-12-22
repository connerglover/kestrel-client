// SPDX-License-Identifier: GPL-3.0-only
//! One synthetic control, multiple independent pointer contacts.
#![forbid(unsafe_code)]

use kestrel_core::{
    activation::{Binding, Epoch, PointerEvent, Presented, Press, Scope},
    hit::{PixelTargets, Target},
    session::Session,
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
    surface: 1,
    control: 2,
    operation: 3,
    slot: None,
};
const HIT: [f32; 2] = [3., 3.];
const NOW: Duration = Duration::from_millis(1);
const END: Duration = Duration::from_millis(50);
type Contact = (u64, u16);
const A: Contact = (1, 0);
const B: Contact = (2, 0);
const C: Contact = (1, 1);

fn event(sequence: u64, (pointer, button): Contact) -> PointerEvent {
    PointerEvent {
        sequence,
        pointer,
        button,
    }
}

fn present(session: &mut Session, epoch: Epoch, number: u64) -> Presented {
    let bounds = [0., 0., 8., 8.];
    let target = Target {
        id: CONTROL.control,
        rect: bounds,
        clip: bounds,
    };
    let targets = PixelTargets::new(Viewport::new(8, 8, 1.).unwrap(), &[target]).unwrap();
    session.present(epoch, number, targets, &[CONTROL]).unwrap()
}

fn setup() -> (Session, Epoch, Presented, [Press; 3]) {
    let mut session = Session::default();
    let epoch = session.begin(SCOPE).unwrap();
    let frame = present(&mut session, epoch, 1);
    let presses = [event(1, A), event(2, B), event(3, C)]
        .map(|down| session.press(frame, down, HIT, NOW, END).unwrap());
    (session, epoch, frame, presses)
}

#[test]
fn a_wrong_handle_cannot_leave_the_released_contact_armed() {
    for same_pointer in [false, true] {
        let (mut session, _, frame, [a, b, c]) = setup();
        let (released, old, other, held) = if same_pointer {
            (C, c, B, b)
        } else {
            (B, b, C, c)
        };
        assert!(!session.release(frame, event(4, released), a, HIT, NOW));
        // A second up cannot complete this contact without a new down.
        assert!(!session.release(frame, event(5, released), old, HIT, NOW));
        assert!(session.release(frame, event(6, other), held, HIT, NOW));
        for (seq, contact) in [(7, A), (9, released)] {
            let down = session
                .press(frame, event(seq, contact), HIT, NOW, END)
                .unwrap();
            assert!(session.release(frame, event(seq + 1, contact), down, HIT, NOW));
        }
    }
}

#[test]
fn late_up_breaks_only_its_contact_without_advancing_the_current_clock() {
    let (mut session, epoch, first, [a, b, c]) = setup();
    let current = present(&mut session, epoch, 2);
    assert!(!session.release(first, event(4, B), a, HIT, Duration::MAX));
    assert!(session.issue(current, 4, HIT, NOW, END).is_none());
    assert!(!session.release(current, event(5, B), b, HIT, NOW));
    assert!(session.release(current, event(6, C), c, HIT, NOW));
}

#[test]
fn replayed_up_cannot_cancel_an_independent_pending_contact() {
    for repeated in [2, 3] {
        let (mut session, _, frame, [a, b, c]) = setup();
        assert!(!session.release(frame, event(repeated, B), a, HIT, NOW));
        assert!(session.release(frame, event(4, B), b, HIT, NOW));
        assert!(session.release(frame, event(5, C), c, HIT, NOW));
    }
}

#[test]
fn foreign_press_cannot_end_a_local_contact_or_consume_its_sequence() {
    let (mut session, _, frame, [a, b, c]) = setup();
    let (_, _, _, [foreign, _, _]) = setup();
    assert!(!session.release(frame, event(4, B), foreign, HIT, Duration::MAX));
    assert!(session.release(frame, event(4, B), b, HIT, NOW));
    assert!(session.release(frame, event(5, A), a, HIT, NOW));
    assert!(session.release(frame, event(6, C), c, HIT, NOW));
}
