// SPDX-License-Identifier: GPL-3.0-only
//! Synthetic presented frames and coordinates only. No device input or host actions.
use kestrel_core::{
    activation::{Activation, Binding, Epoch, Presented, Scope, Ticket},
    hit::{PixelTargets, Target},
    viewport::Viewport,
};
use std::time::Duration;

const SCOPE: Scope = Scope {
    identity: 3,
    profile: 4,
    destination: 5,
    policy: 6,
};
const PANEL: Target = Target {
    id: 11,
    rect: [8., 4., 40., 20.],
    clip: [0., 0., 64., 32.],
};
const OVERLAY: Target = Target {
    id: 12,
    rect: PANEL.rect,
    clip: [16., 8., 12., 12.],
};
const SLOT: Binding = Binding {
    surface: 1,
    control: PANEL.id,
    operation: 9,
    slot: Some(2),
};
const DISMISS: Binding = Binding {
    surface: 1,
    control: OVERLAY.id,
    operation: 10,
    slot: None,
};
const NOW: Duration = Duration::from_millis(10);
const END: Duration = Duration::from_millis(40);
const POINT: [f32; 2] = [24., 12.];

// Bind the hit to the exact snapshot, with no fallback to an obscured control.
struct Snapshot<'a> {
    presented: Presented,
    targets: PixelTargets,
    bindings: &'a [Binding],
}

impl Snapshot<'_> {
    fn pick(&self, point: [f32; 2]) -> Option<Binding> {
        let id = self.targets.at(point)?;
        self.bindings.iter().find(|b| b.control == id).copied()
    }

    fn press(&self, gate: &mut Activation, event: u64, point: [f32; 2]) -> Option<Ticket> {
        gate.issue(SCOPE, self.presented, event, self.pick(point)?, NOW, END)
    }

    fn release(&self, gate: &mut Activation, ticket: Ticket, point: [f32; 2]) -> bool {
        let Some(current) = self.pick(point) else {
            let _ = gate.cancel(ticket);
            return false;
        };
        gate.accept(SCOPE, ticket, current, NOW)
    }
}

fn targets(order: &[Target]) -> PixelTargets {
    PixelTargets::new(Viewport::new(96, 48, 1.5).unwrap(), order).unwrap()
}

fn fixture() -> (Activation, Epoch, Snapshot<'static>) {
    let mut gate = Activation::default();
    let epoch = gate.begin(SCOPE).unwrap();
    let panel = Snapshot {
        presented: gate.present(epoch, 1, &[SLOT]).unwrap(),
        targets: targets(&[PANEL]),
        bindings: &[SLOT],
    };
    (gate, epoch, panel)
}

#[test]
fn overlay_change_invalidates_pending_input_and_never_redirects_a_stale_press() {
    let (mut gate, epoch, panel) = fixture();
    let pending = panel.press(&mut gate, 1, POINT).unwrap();
    let overlay = Snapshot {
        presented: gate.present(epoch, 2, &[SLOT, DISMISS]).unwrap(),
        targets: targets(&[PANEL, OVERLAY]),
        bindings: &[SLOT, DISMISS],
    };
    assert!(!gate.accept(SCOPE, pending, SLOT, NOW));
    assert!(panel.press(&mut gate, 2, POINT).is_none());
    assert!(overlay.press(&mut gate, 2, POINT).is_none());

    // Physical bounds for the overlay clip are [24, 42) × [12, 30).
    let inside = overlay.press(&mut gate, 3, POINT).unwrap();
    assert!(gate.accept(SCOPE, inside, DISMISS, NOW));
    let outside = overlay.press(&mut gate, 4, [42., 12.]).unwrap();
    assert!(gate.accept(SCOPE, outside, SLOT, NOW));

    let disabled = Snapshot {
        presented: gate.present(epoch, 3, &[SLOT]).unwrap(),
        bindings: &[SLOT],
        ..overlay
    };
    assert!(disabled.press(&mut gate, 5, POINT).is_none());
}

#[test]
fn losing_focus_cancels_hits_even_if_the_same_control_returns() {
    let (mut gate, _, old) = fixture();
    let pending = old.press(&mut gate, 1, [12., 6.]).unwrap();
    gate.invalidate();
    assert!(old.press(&mut gate, 2, POINT).is_none());
    let next = gate.begin(SCOPE).unwrap();
    let current = Snapshot {
        presented: gate.present(next, 1, &[SLOT]).unwrap(),
        targets: PixelTargets::new(Viewport::new(128, 64, 2.).unwrap(), &[PANEL]).unwrap(),
        ..old
    };
    assert!(old.press(&mut gate, 3, POINT).is_none());
    assert!(current.press(&mut gate, 0, [12., 6.]).is_none());
    let fresh = current.press(&mut gate, 1, POINT).unwrap();
    assert!(!gate.accept(SCOPE, pending, SLOT, NOW));
    assert!(gate.accept(SCOPE, fresh, SLOT, NOW));
}

#[test]
fn releasing_off_target_reclaims_capacity_and_never_rearms_the_press() {
    let (mut gate, _, panel) = fixture();
    // Twice the pending limit, with no clock advance or frame replacement.
    for event in 1..=64 {
        let ticket = panel.press(&mut gate, event, POINT).unwrap();
        let outside = if event % 2 == 0 {
            [72., 12.]
        } else {
            [96., 12.]
        };
        assert!(!panel.release(&mut gate, ticket, outside));
        assert!(panel.press(&mut gate, event, POINT).is_none());
    }
    let fresh = panel.press(&mut gate, 65, POINT).unwrap();
    assert!(panel.release(&mut gate, fresh, [71.5, 12.]));
}

#[test]
fn release_across_the_overlay_boundary_cannot_redirect_either_control() {
    let (mut gate, epoch, _) = fixture();
    let layered = Snapshot {
        presented: gate.present(epoch, 2, &[SLOT, DISMISS]).unwrap(),
        targets: targets(&[PANEL, OVERLAY]),
        bindings: &[SLOT, DISMISS],
    };
    let covered = [42_f32.next_down(), 15.];
    let exposed = [42., 15.];
    assert_eq!(layered.targets.at(covered), Some(OVERLAY.id));
    assert_eq!(layered.targets.at(exposed), Some(PANEL.id));
    for (event, start, end) in [(1, covered, exposed), (2, exposed, covered)] {
        let ticket = layered.press(&mut gate, event, start).unwrap();
        assert!(!layered.release(&mut gate, ticket, end));
        assert!(layered.press(&mut gate, event, end).is_none());
    }
    let live = layered.press(&mut gate, 3, covered).unwrap();
    assert!(layered.release(&mut gate, live, POINT));
}

#[test]
fn disabled_overlay_blocks_release_and_new_frames_expire_old_hits() {
    let (mut gate, epoch, panel) = fixture();
    let visible = [50., 20.];
    let stale = panel.press(&mut gate, 1, visible).unwrap();
    let disabled = Snapshot {
        presented: gate.present(epoch, 2, &[SLOT]).unwrap(),
        targets: targets(&[PANEL, OVERLAY]),
        bindings: &[SLOT],
    };
    // Same control and binding under the release, but the press frame is gone.
    assert!(!disabled.release(&mut gate, stale, visible));
    assert_eq!(disabled.targets.at(POINT), Some(OVERLAY.id));
    assert!(disabled.press(&mut gate, 2, POINT).is_none());
    let live = disabled.press(&mut gate, 3, visible).unwrap();
    assert!(!disabled.release(&mut gate, live, POINT));
    let next = disabled.press(&mut gate, 4, visible).unwrap();
    assert!(disabled.release(&mut gate, next, visible));
}

#[test]
fn slot_change_requires_a_fresh_event_on_the_rebound_control() {
    let (mut gate, epoch, old) = fixture();
    let pending = old.press(&mut gate, 1, POINT).unwrap();
    let moved = Binding {
        slot: Some(7),
        ..SLOT
    };
    // The trusted mapping changed before the next presentation.
    assert!(!gate.accept(SCOPE, pending, moved, NOW));
    let new = Snapshot {
        presented: gate.present(epoch, 2, &[moved]).unwrap(),
        bindings: &[moved],
        ..old
    };
    assert!(new.press(&mut gate, 1, POINT).is_none());
    let fresh = new.press(&mut gate, 2, POINT).unwrap();
    assert!(gate.accept(SCOPE, fresh, moved, NOW));
}
