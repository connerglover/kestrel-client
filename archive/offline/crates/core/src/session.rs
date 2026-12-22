// SPDX-License-Identifier: GPL-3.0-only
//! Trusted, local presentation state for one display channel. The supervisor
//! serializes input and lifecycle events and supplies current scope revisions.
//! A successful check establishes freshness only. No game actions, grants,
//! credentials or provider access are available here.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};
use std::time::Duration;

use crate::activation::{
    Activation, Binding, Epoch, PointerEvent, Presented, Press, Scope, Ticket,
};
use crate::hit::PixelTargets;
use crate::signals::{Action, ActionStream, Delivery};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Change {
    FocusLost,
    Transfer,
    Disconnect,
    PolicyExpired,
    Revoked,
    ProfileChanged,
    IdentityChanged,
}

const PENDING: u8 = 0;
const CLAIMED: u8 = 1;
const REVOKED: u8 = 2;

struct DispatchState {
    mask: u16,
    status: AtomicU8,
}

impl DispatchState {
    // Exactly one side can leave PENDING. Once claimed, the request must
    // drain as a real reply even if the session closes before it arrives.
    fn resolve(&self, status: u8) -> bool {
        self.status
            .compare_exchange(PENDING, status, Ordering::AcqRel, Ordering::Acquire)
            .is_ok()
    }
}

/// A single logical display sample. Pass this opaque token only to the final
/// trusted sender. Dropping a pending send requires retiring its channel.
#[must_use = "claim at the final send boundary or retire the channel"]
pub struct Dispatch(Arc<DispatchState>);

impl Dispatch {
    pub fn mask(&self) -> u16 {
        self.0.mask
    }

    /// The successful claim commits this send. Check the channel, deadline
    /// and payload first, then write immediately. On false, report a skip.
    #[must_use]
    pub fn claim(self) -> bool {
        self.0.resolve(CLAIMED)
    }
}

struct Snapshot {
    targets: PixelTargets,
    enabled: BTreeMap<u64, Binding>,
}

struct Active {
    epoch: Epoch,
    scope: Scope,
    gate: Activation,
    snapshot: Option<Snapshot>,
}

impl Active {
    // A disabled topmost target occludes all controls behind it.
    fn pick(&self, point: [f32; 2]) -> Option<Binding> {
        let snapshot = self.snapshot.as_ref()?;
        let control = snapshot.targets.at(point)?;
        snapshot.enabled.get(&control).copied()
    }
}

#[derive(Default)]
pub struct Session {
    active: Option<Active>,
    // Keep the channel's frame sequence and any reply to discard across
    // focus changes. Replacing the channel requires a fresh Session.
    actions: ActionStream,
    dispatch: Option<Arc<DispatchState>>,
}

impl Drop for Session {
    fn drop(&mut self) {
        self.revoke_dispatch();
    }
}

impl Session {
    /// Call only after the supervisor has established a fresh focused context.
    /// Refuse implicit replacement, including a switch to a different scope.
    pub fn begin(&mut self, scope: Scope) -> Option<Epoch> {
        if self.active.is_some() {
            return None;
        }
        let mut gate = Activation::default();
        let epoch = gate.begin(scope)?;
        self.active = Some(Active {
            epoch,
            scope,
            gate,
            snapshot: None,
        });
        self.actions.set_focused(true);
        Some(epoch)
    }

    fn current(&self, epoch: Epoch) -> bool {
        self.active.as_ref().is_some_and(|live| live.epoch == epoch)
    }

    fn revoke_dispatch(&self) {
        if let Some(dispatch) = &self.dispatch {
            dispatch.resolve(REVOKED);
        }
    }

    fn close(&mut self) {
        self.revoke_dispatch();
        // Drop the entire gate, its pending gestures and the presented
        // geometry before any observer can see another logical transition.
        self.active = None;
        self.actions.set_focused(false);
    }

    /// Immediate trusted notification. Every reason requires a fresh begin.
    pub fn invalidate(&mut self, _change: Change) {
        self.close();
    }

    /// For delayed notifications, only close the epoch they refer to.
    pub fn invalidate_if_current(&mut self, epoch: Epoch, change: Change) -> bool {
        if !self.current(epoch) {
            return false;
        }
        self.invalidate(change);
        true
    }

    /// Compare live supervisor revisions before processing a batch of events.
    /// Never take this scope from a queued message or an untrusted worker.
    #[must_use]
    pub fn check_scope(&mut self, scope: Scope) -> bool {
        if self.active.as_ref().is_some_and(|live| live.scope == scope) {
            return true;
        }
        self.close();
        false
    }

    pub fn transition(&mut self, epoch: Epoch, action: Action, pressed: bool) -> bool {
        if !self.current(epoch) {
            return false;
        }
        // While pending, the sampled mask still matches the held keys. The
        // first changed bit revokes it permanently, even if pressed again.
        if let Some(dispatch) = &self.dispatch
            && (dispatch.mask & (1 << action as u8) != 0) != pressed
        {
            dispatch.resolve(REVOKED);
        }
        self.actions.transition(action, pressed);
        true
    }

    /// Frame identifiers increase across all epochs of this channel. Drain
    /// cancelled replies before sampling again. Retire the channel on timeout.
    pub fn sample(&mut self, epoch: Epoch, frame: u64) -> Option<u16> {
        if !self.current(epoch) {
            return None;
        }
        self.actions.sample(frame)
    }

    /// For a queued sender, bind the sampled mask to one revocable dispatch.
    /// The channel permits one outstanding request across all epochs.
    pub fn sample_guarded(&mut self, epoch: Epoch, frame: u64) -> Option<(u16, Dispatch)> {
        let mask = self.sample(epoch, frame)?;
        let dispatch = Arc::new(DispatchState {
            mask,
            status: AtomicU8::new(PENDING),
        });
        self.dispatch = Some(Arc::clone(&dispatch));
        Some((mask, Dispatch(dispatch)))
    }

    /// Drain a revoked request that never reached the wire. A wrong frame,
    /// mask or completion kind leaves the actual outstanding request intact.
    pub fn skipped(&mut self, frame: u64, mask: u16) -> Delivery {
        if self
            .dispatch
            .as_ref()
            .is_none_or(|dispatch| dispatch.status.load(Ordering::Acquire) != REVOKED)
        {
            return Delivery::Rejected;
        }
        let result = self.actions.skipped(frame, mask);
        if result == Delivery::Cancelled {
            self.dispatch = None;
        }
        result
    }

    /// The caller must first validate worker identity, channel, request and
    /// deadline. An exact reply in flight at invalidation can only be cancelled.
    pub fn deliver(&mut self, frame: u64, mask: u16) -> Delivery {
        if let Some(dispatch) = &self.dispatch
            && dispatch.status.load(Ordering::Acquire) != CLAIMED
        {
            return Delivery::Rejected;
        }
        let result = self.actions.deliver(frame, mask);
        if result != Delivery::Rejected {
            self.dispatch = None;
        }
        result
    }

    pub fn visible(&self) -> u16 {
        self.actions.visible()
    }

    /// Install one actually presented surface. Enabled bindings must identify
    /// distinct visible targets by control ID. Close on inconsistent geometry
    /// or frame order within this epoch, ignoring callbacks from other epochs.
    pub fn present(
        &mut self,
        epoch: Epoch,
        number: u64,
        targets: PixelTargets,
        bindings: &[Binding],
    ) -> Option<Presented> {
        let live = self.active.as_mut().filter(|live| live.epoch == epoch)?;
        // Activation bounds the list before allocating the lookup table.
        let Some(frame) = live.gate.present(epoch, number, bindings) else {
            self.close();
            return None;
        };
        let enabled: BTreeMap<_, _> = bindings.iter().map(|b| (b.control, *b)).collect();
        let matched = targets
            .rects()
            .iter()
            .filter(|(id, _)| enabled.contains_key(id))
            .count();
        if enabled.len() != bindings.len() || matched != enabled.len() {
            self.close();
            return None;
        }
        live.snapshot = Some(Snapshot { targets, enabled });
        Some(frame)
    }

    // A gate fault such as a clock regression must also clear the display.
    fn checked<T>(&mut self, operation: impl FnOnce(&mut Active) -> T) -> Option<T> {
        let live = self.active.as_mut()?;
        let result = operation(live);
        if !live.gate.is_active() {
            self.close();
            return None;
        }
        Some(result)
    }

    pub fn issue(
        &mut self,
        frame: Presented,
        event: u64,
        point: [f32; 2],
        now: Duration,
        expires: Duration,
    ) -> Option<Ticket> {
        self.checked(|live| {
            let Some(hit) = live.pick(point) else {
                live.gate.miss(live.scope, frame, event, now);
                return None;
            };
            live.gate.issue(live.scope, frame, event, hit, now, expires)
        })?
    }

    #[must_use]
    pub fn accept(&mut self, ticket: Ticket, point: [f32; 2], now: Duration) -> bool {
        self.checked(|live| {
            let hit = live.pick(point);
            live.gate.accept_hit(live.scope, ticket, hit, now)
        })
        .unwrap_or(false)
    }

    pub fn press(
        &mut self,
        frame: Presented,
        event: PointerEvent,
        point: [f32; 2],
        now: Duration,
        expires: Duration,
    ) -> Option<Press> {
        self.checked(|live| {
            let hit = live.pick(point);
            live.gate.press(live.scope, frame, event, hit, now, expires)
        })?
    }

    #[must_use]
    pub fn release(
        &mut self,
        frame: Presented,
        event: PointerEvent,
        press: Press,
        point: [f32; 2],
        now: Duration,
    ) -> bool {
        self.checked(|live| {
            let hit = live.pick(point);
            live.gate.release(live.scope, frame, event, press, hit, now)
        })
        .unwrap_or(false)
    }

    #[must_use]
    pub fn cancel(&mut self, ticket: Ticket) -> bool {
        self.active
            .as_mut()
            .is_some_and(|live| live.gate.cancel(ticket))
    }

    #[must_use]
    pub fn cancel_press(&mut self, press: Press) -> bool {
        self.active
            .as_mut()
            .is_some_and(|live| live.gate.cancel_press(press))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Delivery::{Applied, Cancelled, Rejected};

    const SCOPE: Scope = Scope {
        identity: 1,
        profile: 2,
        destination: 3,
        policy: 4,
    };

    fn queued() -> (Session, Epoch, Dispatch) {
        let mut session = Session::default();
        let epoch = session.begin(SCOPE).unwrap();
        assert!(session.transition(epoch, Action::Forward, true));
        let (mask, dispatch) = session.sample_guarded(epoch, 1).unwrap();
        assert_eq!(mask, 1);
        assert_eq!(dispatch.mask(), mask);
        (session, epoch, dispatch)
    }

    #[test]
    fn queued_send_requires_a_claim_and_only_an_exact_reply_can_apply() {
        let (mut session, epoch, dispatch) = queued();
        assert_eq!(session.deliver(1, 1), Rejected);
        assert_eq!(session.skipped(1, 1), Rejected);
        assert_eq!(session.visible(), 0);
        // Duplicate down and up events leave the original sample unchanged.
        assert!(session.transition(epoch, Action::Forward, true));
        assert!(session.transition(epoch, Action::Jump, false));
        assert!(dispatch.claim());
        assert_eq!(session.skipped(1, 1), Rejected);
        assert_eq!(session.deliver(1, 2), Rejected);
        assert_eq!(session.deliver(2, 1), Rejected);
        assert_eq!(session.deliver(1, 1), Applied);
        assert_eq!(session.deliver(1, 1), Rejected);
        assert_eq!(session.visible(), 1);

        assert!(session.transition(epoch, Action::Forward, false));
        assert_eq!(session.sample(epoch, 2), Some(0));
        assert_eq!(session.skipped(2, 0), Rejected);
        assert_eq!(session.deliver(2, 0), Applied);
    }

    #[test]
    fn revoked_send_can_only_drain_as_an_exact_skip_even_after_restart() {
        let (mut session, old, dispatch) = queued();
        session.invalidate(Change::FocusLost);
        let next = session.begin(SCOPE).unwrap();
        assert!(session.transition(next, Action::Forward, true));
        assert!(!dispatch.claim());
        assert_eq!(session.deliver(1, 1), Rejected);
        assert_eq!(session.skipped(1, 2), Rejected);
        assert_eq!(session.skipped(2, 1), Rejected);
        assert!(session.sample_guarded(next, 2).is_none());
        assert_eq!(session.skipped(1, 1), Cancelled);
        assert_eq!(session.skipped(1, 1), Rejected);
        assert_eq!(session.visible(), 0);
        let (_, fresh) = session.sample_guarded(next, 3).unwrap();
        assert!(!session.transition(old, Action::Forward, false));
        assert!(!session.invalidate_if_current(old, Change::Transfer));
        assert!(fresh.claim());
        assert_eq!(session.deliver(3, 1), Applied);
    }

    #[test]
    fn changing_any_bit_then_restoring_the_mask_cannot_revive_a_sample() {
        for (action, pressed) in [(Action::Forward, false), (Action::Use, true)] {
            let (mut session, epoch, dispatch) = queued();
            assert!(session.transition(epoch, action, pressed));
            assert!(session.transition(epoch, action, !pressed));
            assert!(!dispatch.claim());
            assert_eq!(session.skipped(1, 1), Cancelled);
            assert_eq!(session.visible(), 0);
            let (_, fresh) = session.sample_guarded(epoch, 2).unwrap();
            assert!(fresh.claim());
            assert!(session.transition(epoch, action, pressed));
            assert!(session.transition(epoch, action, !pressed));
            assert_eq!(session.skipped(2, 1), Rejected);
            assert_eq!(session.deliver(2, 1), Cancelled);
            assert_eq!(session.visible(), 0);
        }
    }

    #[test]
    fn claimed_send_requires_the_reply_after_invalidation() {
        let (mut session, _, dispatch) = queued();
        assert!(dispatch.claim());
        session.invalidate(Change::Disconnect);
        let epoch = session.begin(SCOPE).unwrap();
        assert!(session.transition(epoch, Action::Forward, true));
        assert_eq!(session.skipped(1, 1), Rejected);
        assert_eq!(session.deliver(1, 1), Cancelled);
        assert_eq!(session.deliver(1, 1), Rejected);
        assert_eq!(session.visible(), 0);
        assert_eq!(session.sample(epoch, 2), Some(1));
    }

    #[test]
    fn closing_or_dropping_the_owner_revokes_a_token_held_by_another_thread() {
        let (owner, _, dispatch) = queued();
        let (mut other, _, second) = queued();
        let (release, wait) = std::sync::mpsc::channel();
        let sender = std::thread::spawn(move || {
            wait.recv().unwrap();
            assert!(!dispatch.claim());
            assert!(!second.claim());
        });
        drop(owner);
        assert!(!other.check_scope(Scope {
            profile: 9,
            ..SCOPE
        }));
        release.send(()).unwrap();
        sender.join().unwrap();
        assert_eq!(other.skipped(1, 1), Cancelled);
    }
}
