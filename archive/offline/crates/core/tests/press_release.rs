// SPDX-License-Identifier: GPL-3.0-only
//! Synthetic toolbar. A true release proves continuity only, never authorization.
#![forbid(unsafe_code)]

use kestrel_core::{
    activation::{Activation, Binding, Epoch, PointerEvent, Scope},
    hit::{PixelTargets, Target},
    viewport::Viewport,
};
use std::time::Duration;

const SCOPE: Scope = Scope {
    identity: 1,
    profile: 3,
    destination: 5,
    policy: 7,
};
const DOWN: Duration = Duration::from_millis(1);
const UP: Duration = Duration::from_millis(21);
const DEADLINE: Duration = Duration::from_millis(50);

fn event(sequence: u64) -> PointerEvent {
    PointerEvent {
        sequence,
        pointer: 1,
        button: 1,
    }
}

fn fixture() -> (Activation, Epoch) {
    let mut gate = Activation::default();
    let epoch = gate.begin(SCOPE).unwrap();
    (gate, epoch)
}

fn controls() -> [Binding; 9] {
    std::array::from_fn(|index| Binding {
        surface: 1,
        control: index as u64 + 10,
        operation: 9,
        slot: Some(index as u32),
    })
}

fn toolbar(vertical: bool) -> PixelTargets {
    let view = Viewport::new(108, 108, 1.5).unwrap();
    let targets = controls().map(|binding| {
        let offset = binding.slot.unwrap() as f32 * 8.;
        let (x, y) = if vertical { (0., offset) } else { (offset, 0.) };
        Target {
            id: binding.control,
            rect: [x, y, 8., 8.],
            clip: [0., 0., 72., 72.],
        }
    });
    PixelTargets::new(view, &targets).unwrap()
}

fn pick(view: &PixelTargets, enabled: &[Binding], point: [f32; 2]) -> Option<Binding> {
    let id = view.at(point)?;
    enabled
        .iter()
        .find(|binding| binding.control == id)
        .copied()
}

#[test]
fn every_slot_survives_multiple_frames_only_on_its_own_release_hit() {
    let top = toolbar(false);
    let side = toolbar(true);
    let enabled = controls();
    for from in 0..9 {
        for to in 0..9 {
            let (mut gate, epoch) = fixture();
            let start = gate.present(epoch, 1, &enabled).unwrap();
            let down = pick(&top, &enabled, [12. * from as f32 + 6., 6.]);
            assert_eq!(down.unwrap().slot, Some(from));
            let press = gate
                .press(SCOPE, start, event(1), down, DOWN, DEADLINE)
                .unwrap();
            gate.present(epoch, 2, &enabled).unwrap();
            let end = gate.present(epoch, 3, &enabled).unwrap();
            let up = pick(&side, &enabled, [6., 12. * to as f32 + 6.]);
            assert_eq!(up.unwrap().slot, Some(to));
            assert_eq!(
                gate.release(SCOPE, end, event(2), press, up, UP),
                from == to
            );
            assert!(gate.press(SCOPE, end, event(2), up, UP, DEADLINE).is_none());
        }
    }
}

#[test]
fn removing_or_rebinding_a_control_for_one_frame_breaks_continuity() {
    let view = toolbar(false);
    let enabled = controls();
    let hit = pick(&view, &enabled, [6., 6.]).unwrap();
    for replaced in [
        Binding { surface: 2, ..hit },
        Binding {
            control: 100,
            ..hit
        },
        Binding {
            operation: 2,
            ..hit
        },
        Binding {
            slot: Some(33),
            ..hit
        },
        Binding { slot: None, ..hit },
    ] {
        let (mut gate, epoch) = fixture();
        let start = gate.present(epoch, 1, &enabled).unwrap();
        let press = gate
            .press(SCOPE, start, event(1), Some(hit), DOWN, DEADLINE)
            .unwrap();
        let mut interim = enabled;
        interim[0] = replaced;
        gate.present(epoch, 2, &interim).unwrap();
        let end = gate.present(epoch, 3, &enabled).unwrap();
        let up = pick(&view, &enabled, [6., 6.]);
        assert!(!gate.release(SCOPE, end, event(2), press, up, UP));
        let fresh = gate.press(SCOPE, end, event(3), up, UP, DEADLINE).unwrap();
        assert!(gate.release(SCOPE, end, event(4), fresh, up, UP));
    }
}

#[test]
fn changed_live_scope_denies_a_matching_release_on_a_new_frame() {
    let view = toolbar(false);
    let enabled = controls();
    let hit = pick(&view, &enabled, [24., 1.]);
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
        let (mut gate, epoch) = fixture();
        let start = gate.present(epoch, 1, &enabled).unwrap();
        let press = gate
            .press(SCOPE, start, event(1), hit, DOWN, DEADLINE)
            .unwrap();
        let end = gate.present(epoch, 2, &enabled).unwrap();
        let up = pick(&view, &enabled, [25., 1.]);
        assert!(!gate.release(changed, end, event(2), press, up, UP));
        assert!(gate.present(epoch, 3, &enabled).is_none());
    }
}

#[test]
fn wrong_pointer_button_frame_or_expiry_cannot_complete_the_press() {
    let view = toolbar(false);
    let enabled = controls();
    let hit = pick(&view, &enabled, [0., 0.]);
    for (release, stale, now) in [
        (
            PointerEvent {
                pointer: 3,
                ..event(2)
            },
            false,
            UP,
        ),
        (
            PointerEvent {
                button: 2,
                ..event(2)
            },
            false,
            UP,
        ),
        (event(2), true, UP),
        (event(2), false, DEADLINE),
        (event(1), false, UP),
    ] {
        let (mut gate, epoch) = fixture();
        let start = gate.present(epoch, 1, &enabled).unwrap();
        let press = gate
            .press(SCOPE, start, event(1), hit, DOWN, DEADLINE)
            .unwrap();
        let end = gate.present(epoch, 2, &enabled).unwrap();
        let frame = if stale { start } else { end };
        let up = pick(&view, &enabled, [1., 1.]);
        assert!(!gate.release(SCOPE, frame, release, press, up, now));
    }
}

#[test]
fn an_intermediate_removal_cancels_only_the_affected_contact() {
    let (mut gate, epoch) = fixture();
    let view = toolbar(false);
    let enabled = controls();
    let start = gate.present(epoch, 1, &enabled).unwrap();
    let pick_at = |x| pick(&view, &enabled, [x, 6.]);
    let second = |sequence| PointerEvent {
        pointer: 2,
        ..event(sequence)
    };
    let removed = gate
        .press(SCOPE, start, event(1), pick_at(6.), DOWN, DEADLINE)
        .unwrap();
    let held = gate
        .press(SCOPE, start, second(2), pick_at(18.), DOWN, DEADLINE)
        .unwrap();
    gate.present(epoch, 2, &enabled[1..]).unwrap();
    let end = gate.present(epoch, 3, &enabled).unwrap();
    assert!(!gate.release(SCOPE, end, event(3), removed, pick_at(6.), UP));
    assert!(gate.release(SCOPE, end, second(4), held, pick_at(18.), UP));
}

#[test]
fn disabled_overlay_blocks_release_even_when_the_underlying_binding_is_enabled() {
    let (mut gate, epoch) = fixture();
    let enabled = controls();
    let start = gate.present(epoch, 1, &enabled).unwrap();
    let down = pick(&toolbar(false), &enabled, [5., 5.]);
    let press = gate
        .press(SCOPE, start, event(1), down, DOWN, DEADLINE)
        .unwrap();
    let slot = Target {
        id: enabled[0].control,
        rect: [0., 0., 8., 8.],
        clip: [0., 0., 8., 8.],
    };
    let overlay = Target {
        id: 90,
        clip: [0., 0., 4., 8.],
        ..slot
    };
    let view = PixelTargets::new(Viewport::new(108, 108, 1.5).unwrap(), &[slot, overlay]).unwrap();
    let end = gate.present(epoch, 2, &enabled[..1]).unwrap();
    assert_eq!(view.at([5., 5.]), Some(90));
    let up = pick(&view, &enabled[..1], [5., 5.]);
    assert!(up.is_none());
    assert!(!gate.release(SCOPE, end, event(2), press, up, UP));
    let exposed = pick(&view, &enabled[..1], [6., 5.]);
    assert!(
        gate.press(SCOPE, end, event(2), exposed, UP, DEADLINE)
            .is_none()
    );
    let cancelled = gate
        .press(SCOPE, end, event(3), exposed, UP, DEADLINE)
        .unwrap();
    assert!(gate.cancel_press(cancelled));
}
