// SPDX-License-Identifier: GPL-3.0-only
//! Synthetic edges and pressed contacts across changes to size and scale.
#![forbid(unsafe_code)]

use kestrel_core::{
    activation::{Activation, Binding, PointerEvent, Scope},
    hit::{PixelTargets, Target, hit},
    viewport::Viewport,
};
use std::time::Duration;

const SCOPE: Scope = Scope {
    identity: 1,
    profile: 1,
    destination: 1,
    policy: 1,
};
const NOW: Duration = Duration::from_millis(1);
const END: Duration = Duration::from_millis(50);

fn event(sequence: u64, pointer: u64) -> PointerEvent {
    PointerEvent {
        sequence,
        pointer,
        button: 1,
    }
}

fn binding(control: u64) -> Binding {
    Binding {
        surface: 7,
        control,
        operation: 5,
        slot: None,
    }
}

fn neighbors() -> [Target; 2] {
    [1, 2].map(|id| Target {
        id,
        rect: [0., 0., 11., 8.],
        clip: [if id == 1 { 1. } else { 6. }, 0., 5., 8.],
    })
}

#[test]
fn fractional_dpi_seams_have_no_gap_or_overlap_in_either_paint_order() {
    // Reconstructing right from a rounded width loses one ULP at 120%
    // and adds one at 130%. Both scales have an exactly representable seam.
    for scale in [1.2_f32, 1.3] {
        let view = Viewport::new(16, 16, scale).unwrap();
        let seam = 6. * scale;
        for axis in 0..2 {
            let [first, second] = neighbors().map(|mut target| {
                if axis == 1 {
                    for bounds in [&mut target.clip, &mut target.rect] {
                        bounds.swap(0, 1);
                        bounds.swap(2, 3);
                    }
                }
                target
            });
            for stack in [[first, second], [second, first]] {
                for (position, id) in [(seam.next_down(), 1), (seam, 2), (seam.next_up(), 2)] {
                    let mut point = [2.; 2];
                    point[axis] = position;
                    assert_eq!(hit(view, point, &stack), Some(id), "{scale} {point:?}");
                }
            }
        }
    }
}

#[test]
fn release_uses_the_new_pixel_seam_and_clipped_viewport() {
    let old = PixelTargets::new(Viewport::new(14, 10, 1.25).unwrap(), &neighbors()).unwrap();
    let new = PixelTargets::new(Viewport::new(13, 9, 1.5).unwrap(), &neighbors()).unwrap();
    let enabled = [binding(1), binding(2)];
    // The original seam at 7.5 includes pixel 7 in the second target.
    let down = old.at([7.5, 3.]);
    assert_eq!(down, Some(2));
    for (point, expected) in [
        ([7.5, 3.], Some(1)),
        ([9_f32.next_down(), 3.], Some(1)),
        ([9., 3.], Some(2)),
        ([13_f32.next_down(), 3.], Some(2)),
        ([13., 3.], None),
        ([10., 9.], None),
    ] {
        let mut gate = Activation::default();
        let epoch = gate.begin(SCOPE).unwrap();
        let first = gate.present(epoch, 1, &enabled).unwrap();
        let press = gate
            .press(SCOPE, first, event(1, 1), down.map(binding), NOW, END)
            .unwrap();
        let next = gate.present(epoch, 2, &enabled).unwrap();
        let up = new.at(point);
        assert_eq!(up, expected, "{point:?}");
        assert_eq!(
            gate.release(SCOPE, next, event(2, 1), press, up.map(binding), NOW),
            expected == Some(2),
            "{point:?}"
        );
    }
}

#[test]
fn delayed_second_down_cancels_only_its_own_contact_without_advancing_time() {
    let mut gate = Activation::default();
    let epoch = gate.begin(SCOPE).unwrap();
    let enabled = [binding(1), binding(2)];
    let first = gate.present(epoch, 1, &enabled).unwrap();
    let hit = Some(enabled[1]);
    let ambiguous = gate
        .press(SCOPE, first, event(1, 1), hit, NOW, END)
        .unwrap();
    let independent = gate
        .press(SCOPE, first, event(2, 2), hit, NOW, END)
        .unwrap();
    let next = gate.present(epoch, 2, &enabled).unwrap();
    // A fresh sequence from a stale frame cannot start a new press or
    // extend the old gesture. Its timestamp must not expire other contacts.
    assert!(
        gate.press(SCOPE, first, event(3, 1), None, Duration::MAX, END)
            .is_none()
    );
    assert!(gate.issue(SCOPE, next, 3, enabled[0], NOW, END).is_none());
    assert!(!gate.release(SCOPE, next, event(4, 1), ambiguous, hit, NOW));
    assert!(gate.release(SCOPE, next, event(5, 2), independent, hit, NOW));
}
