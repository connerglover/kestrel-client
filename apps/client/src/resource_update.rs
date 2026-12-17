//! Trusted, session-local handoff for terrain prepared off the render thread.
//! Request order is fixed before loading starts. A failed or abandoned newer
//! request never revives an older candidate or touches the installed terrain.
use crate::terrain::Terrain;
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
    latest: Arc<()>,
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
}

/// The supervisor issues tickets in the order selections were made.
pub struct Sender(Weak<Shared>);

/// One worker owns this ticket. Dropping it abandons the selection.
pub struct Ticket {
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
            state.latest = request.clone();
            state.ready.take()
        };
        // Release potentially large texture allocations outside the lock.
        drop(retired);
        Ok(Ticket {
            slot: self.0.clone(),
            request,
        })
    }
}

impl Ticket {
    /// Call on the worker with the result of Terrain::load. No paths or
    /// decoder errors cross the boundary into the play window.
    pub fn complete(self, result: kestrel_store::Result<Terrain>) -> Result<(), Rejected> {
        let candidate = result.map(Box::new);
        let slot = self.slot.upgrade().ok_or(Rejected::Closed)?;
        let mut state = slot.lock()?;
        if !Arc::ptr_eq(&state.latest, &self.request) {
            return Err(Rejected::Superseded);
        }
        state.ready = Some(candidate.map_err(|_| Rejected::Load)?);
        Ok(())
    }
}

impl Drop for Receiver {
    fn drop(&mut self) {
        self.0.closed.store(true, Ordering::Release);
    }
}

impl Receiver {
    /// Take at a frame boundary. Skip a busy slot until the next turn.
    /// No lock is held while moving the terrain into the viewport.
    pub(crate) fn try_take(&mut self) -> Option<Terrain> {
        let ready = self.0.slot.try_lock().ok()?.ready.take()?;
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
