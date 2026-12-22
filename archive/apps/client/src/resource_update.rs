//! Trusted, session-local handoff for terrain prepared off the render thread.
//! Request order is fixed before loading starts. A failed or abandoned newer
//! request never revives an older candidate or touches the installed terrain.
use crate::terrain::Terrain;
mod loader;
pub use loader::{Loader, Selection};
use std::sync::{
    Arc, Mutex, Weak,
    atomic::{AtomicBool, Ordering},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rejected {
    Closed,
    Superseded,
    Load,
}

#[derive(Default)]
struct Slot {
    // Allocation identity is unique while any earlier ticket still exists.
    latest: Option<Arc<()>>,
    ready: Option<Box<Terrain>>,
}

#[derive(Default)]
struct Shared {
    slot: Mutex<Slot>,
    closed: AtomicBool,
}

impl Shared {
    fn lock(&self) -> Result<std::sync::MutexGuard<'_, Slot>, Rejected> {
        let guard = self.slot.lock().map_err(|_| Rejected::Closed)?;
        // Other workers may still hold temporary strong references after teardown.
        if self.closed.load(Ordering::Acquire) {
            return Err(Rejected::Closed);
        }
        Ok(guard)
    }

    fn current(&self, request: &Arc<()>) -> Result<std::sync::MutexGuard<'_, Slot>, Rejected> {
        let guard = self.lock()?;
        if !guard
            .latest
            .as_ref()
            .is_some_and(|id| Arc::ptr_eq(id, request))
        {
            return Err(Rejected::Superseded);
        }
        Ok(guard)
    }
}

/// The supervisor issues tickets in the order selections were made.
pub struct Sender(Weak<Shared>);

/// One worker owns this ticket. Dropping it abandons the selection.
pub struct Ticket(Cancellation);

/// A supervisor may withdraw just this request up to the frame boundary.
#[derive(Clone)]
pub struct Cancellation {
    slot: Weak<Shared>,
    request: Arc<()>,
}

/// The host owns the only persistent strong reference, scoped to one launch.
pub struct Receiver(Arc<Shared>);

pub fn channel() -> (Sender, Receiver) {
    let slot = Arc::new(Shared::default());
    (Sender(Arc::downgrade(&slot)), Receiver(slot))
}

impl Sender {
    /// Reserve before dispatching work, including work that might fail.
    pub fn begin(&self) -> Result<Ticket, Rejected> {
        let slot = self.0.upgrade().ok_or(Rejected::Closed)?;
        let request = Arc::new(());
        let retired = {
            let mut state = slot.lock()?;
            state.latest = Some(request.clone());
            state.ready.take()
        };
        // Release potentially large texture allocations outside the lock.
        drop(retired);
        Ok(Ticket(Cancellation {
            slot: self.0.clone(),
            request,
        }))
    }
}

impl Cancellation {
    /// Discard even a decoded result still awaiting pickup. A late cancellation
    /// cannot revoke an installed pack or a different selection. A running
    /// decoder may finish, but its ticket can no longer publish.
    pub fn cancel(self) -> Result<(), Rejected> {
        let slot = self.slot.upgrade().ok_or(Rejected::Closed)?;
        let retired = {
            let mut state = slot.current(&self.request)?;
            state.latest = None;
            state.ready.take()
        };
        drop(retired);
        Ok(())
    }
}

impl Ticket {
    /// Keep this handle before dispatching the ticket to a worker.
    pub fn cancellation(&self) -> Cancellation {
        self.0.clone()
    }

    /// Check at worker startup to skip a load cancelled while waiting.
    /// Completion independently checks for changes during the load.
    pub fn check_current(&self) -> Result<(), Rejected> {
        let slot = self.0.slot.upgrade().ok_or(Rejected::Closed)?;
        slot.current(&self.0.request).map(drop)
    }

    /// Call on the worker with the result of Terrain::load. No paths or
    /// decoder errors cross the boundary into the play window.
    pub fn complete(self, result: kestrel_store::Result<Terrain>) -> Result<(), Rejected> {
        let candidate = result.map(Box::new);
        let slot = self.0.slot.upgrade().ok_or(Rejected::Closed)?;
        let mut state = slot.current(&self.0.request)?;
        let Ok(candidate) = candidate else {
            state.latest = None;
            return Err(Rejected::Load);
        };
        state.ready = Some(candidate);
        Ok(())
    }
}

impl Drop for Receiver {
    fn drop(&mut self) {
        self.0.closed.store(true, Ordering::Release);
        // A worker may still hold a strong reference. Release queued textures
        // promptly when idle, without waiting on any lock during shutdown.
        let retired = self.0.slot.try_lock().ok().and_then(|mut s| s.ready.take());
        drop(retired);
    }
}

impl Receiver {
    /// Take at a frame boundary. Skip a busy slot until the next turn.
    /// No lock is held while moving the terrain into the viewport.
    pub(crate) fn try_take(&mut self) -> Option<Terrain> {
        let mut state = self.0.slot.try_lock().ok()?;
        let ready = state.ready.take()?;
        state.latest = None;
        drop(state);
        Some(*ready)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn terrain() -> Terrain {
        Terrain::load(None, &[]).unwrap()
    }

    #[test]
    fn cancellation_invalidates_queued_or_running_worker_before_publication() {
        let (sender, mut receiver) = channel();
        let queued = sender.begin().unwrap();
        queued.cancellation().cancel().unwrap();
        assert_eq!(queued.check_current(), Err(Rejected::Superseded));

        let active = sender.begin().unwrap();
        let cancel = active.cancellation();
        std::thread::scope(|scope| {
            let (started, loading) = std::sync::mpsc::sync_channel(0);
            let (resume, wait) = std::sync::mpsc::sync_channel(0);
            let worker = scope.spawn(move || {
                active.check_current().unwrap();
                started.send(()).unwrap();
                wait.recv().unwrap();
                active.complete(Ok(terrain()))
            });
            loading.recv().unwrap();
            cancel.cancel().unwrap();
            resume.send(()).unwrap();
            assert_eq!(worker.join().unwrap(), Err(Rejected::Superseded));
        });
        assert!(receiver.try_take().is_none());
    }

    #[test]
    fn cancellation_retires_only_the_matching_unclaimed_candidate() {
        let (sender, mut receiver) = channel();
        let first = sender.begin().unwrap();
        let cancel = first.cancellation();
        let queued = terrain();
        let materials = Arc::downgrade(&queued.materials);
        first.complete(Ok(queued)).unwrap();
        cancel.cancel().unwrap();
        assert!(materials.upgrade().is_none());
        assert!(receiver.try_take().is_none());

        let stale = sender.begin().unwrap().cancellation();
        let next = sender.begin().unwrap();
        let late = next.cancellation();
        next.complete(Ok(terrain())).unwrap();
        assert_eq!(stale.cancel(), Err(Rejected::Superseded));
        assert!(receiver.try_take().is_some());
        assert_eq!(late.cancel(), Err(Rejected::Superseded));
    }

    #[test]
    fn out_of_order_worker_cannot_overwrite_newer_completion() {
        let (sender, mut receiver) = channel();
        let old = sender.begin().unwrap();
        let latest = sender.begin().unwrap();
        let selected = terrain();
        let materials = selected.materials.clone();
        std::thread::scope(|scope| {
            let (resume, wait) = std::sync::mpsc::sync_channel(0);
            let worker = scope.spawn(move || {
                let candidate = terrain();
                wait.recv().unwrap();
                old.complete(Ok(candidate))
            });
            latest.complete(Ok(selected)).unwrap();
            resume.send(()).unwrap();
            assert_eq!(worker.join().unwrap(), Err(Rejected::Superseded));
        });
        assert!(Arc::ptr_eq(
            &receiver.try_take().unwrap().materials,
            &materials
        ));
        assert!(receiver.try_take().is_none());
    }

    #[test]
    fn failed_or_abandoned_selection_never_publishes_older_terrain() {
        let (sender, mut receiver) = channel();
        let queued = terrain();
        let materials = Arc::downgrade(&queued.materials);
        sender.begin().unwrap().complete(Ok(queued)).unwrap();
        let failed = sender.begin().unwrap();
        assert!(materials.upgrade().is_none());
        assert_eq!(
            failed.complete(Err(kestrel_store::Error::TooLarge)),
            Err(Rejected::Load)
        );
        assert!(receiver.try_take().is_none());
        let old = sender.begin().unwrap();
        drop(sender.begin().unwrap());
        assert_eq!(old.complete(Ok(terrain())), Err(Rejected::Superseded));
        assert!(receiver.try_take().is_none());
    }

    #[test]
    fn receiver_drop_releases_queued_terrain_and_rejects_outstanding_work() {
        let (sender, receiver) = channel();
        let outstanding = sender.begin().unwrap();
        let queued = terrain();
        let materials = Arc::downgrade(&queued.materials);
        sender.begin().unwrap().complete(Ok(queued)).unwrap();
        // A worker may be preempted between upgrading and locking.
        let _worker_reference = sender.0.upgrade().unwrap();
        drop(receiver);
        assert!(materials.upgrade().is_none());
        assert!(matches!(sender.begin(), Err(Rejected::Closed)));
        assert_eq!(outstanding.complete(Ok(terrain())), Err(Rejected::Closed));
    }

    #[test]
    fn in_flight_worker_reference_does_not_reopen_a_closed_session() {
        let (sender, receiver) = channel();
        let latest = sender.begin().unwrap();
        let _worker_reference = sender.0.upgrade().unwrap();
        drop(receiver);
        assert!(matches!(sender.begin(), Err(Rejected::Closed)));
        assert_eq!(latest.check_current(), Err(Rejected::Closed));
        assert_eq!(latest.cancellation().cancel(), Err(Rejected::Closed));
        assert_eq!(latest.complete(Ok(terrain())), Err(Rejected::Closed));
    }

    #[test]
    fn busy_slot_defers_pickup_without_losing_the_candidate() {
        let (sender, mut receiver) = channel();
        sender.begin().unwrap().complete(Ok(terrain())).unwrap();
        let slot = sender.0.upgrade().unwrap();
        let busy = slot.lock().unwrap();
        assert!(receiver.try_take().is_none());
        drop(busy);
        assert!(receiver.try_take().is_some());
    }
}
