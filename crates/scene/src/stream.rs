//! Bounded, single-worker surface extraction. Submit in priority order.
//! Use globally increasing revisions within a session. After old revision
//! records expire, unseen regions must beat the greatest forgotten revision.

use crate::{Cells, Mesh, Palette, Region, material::Coverage, mesh::extract};
use std::{
    collections::VecDeque,
    sync::{Arc, Condvar, Mutex},
    thread::{self, JoinHandle},
};

#[derive(Clone)]
pub struct Job {
    pub region: Region,
    pub revision: u64,
    pub cells: Arc<Cells>,
    pub lighting: Option<Arc<crate::lighting::Section>>,
    /// -X, +X, -Y, +Y, -Z, +Z. Submit affected neighbors again on seam changes.
    pub neighbors: [Option<Arc<Cells>>; 6],
}

#[derive(Debug)]
pub struct Ready {
    pub region: Region,
    pub revision: u64,
    pub mesh: Mesh,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SubmitError {
    Stale,
    Full,
    Stopped,
}

/// At most `capacity` distinct outstanding regions, including unread results,
/// and `capacity` delivered or unloaded revision records. One canceled job may
/// still be computing. Dropping the stream joins the worker after that job.
pub struct Stream {
    capacity: usize,
    shared: Arc<Shared>,
    worker: Option<JoinHandle<()>>,
}

#[derive(Default)]
struct Shared {
    queue: Mutex<Queue>,
    wake: Condvar,
}

#[derive(Default)]
struct Queue {
    coverage: Coverage,
    pending: VecDeque<Job>,
    running: Option<(Region, u64)>,
    ready: VecDeque<Ready>,
    history: VecDeque<(Region, u64)>,
    floor: Option<u64>,
    stopping: bool,
}

impl Queue {
    fn active(&self, region: Region) -> Option<u64> {
        self.running
            .filter(|(r, _)| *r == region)
            .map(|(_, v)| v)
            .or_else(|| {
                self.pending
                    .iter()
                    .find(|j| j.region == region)
                    .map(|j| j.revision)
            })
            .or_else(|| {
                self.ready
                    .iter()
                    .find(|j| j.region == region)
                    .map(|j| j.revision)
            })
    }

    fn previous(&self, region: Region) -> Option<u64> {
        self.history
            .iter()
            .find(|(r, _)| *r == region)
            .map(|&(_, v)| v)
            .or(self.floor)
    }

    fn remember(&mut self, region: Region, revision: u64, capacity: usize) {
        self.history.push_back((region, revision));
        if self.history.len() > capacity {
            let (_, retired) = self.history.pop_front().unwrap();
            self.floor = self.floor.max(Some(retired));
        }
    }

    fn cancel(&mut self, region: Region) {
        if self.running.is_some_and(|(r, _)| r == region) {
            self.running = None;
        }
        self.ready.retain(|j| j.region != region);
        self.history.retain(|(r, _)| *r != region);
    }

    fn submit(&mut self, job: Job, capacity: usize) -> Result<(), SubmitError> {
        let active = self.active(job.region);
        if active.or_else(|| self.previous(job.region)) >= Some(job.revision) {
            return Err(SubmitError::Stale);
        }
        let count = self.pending.len() + usize::from(self.running.is_some()) + self.ready.len();
        if active.is_none() && count >= capacity {
            return Err(SubmitError::Full);
        }
        // Keep the FIFO position of a queued job even under repeated edits.
        if let Some(old) = self.pending.iter_mut().find(|j| j.region == job.region) {
            *old = job;
        } else {
            self.cancel(job.region);
            self.pending.push_back(job);
        }
        Ok(())
    }

    fn unload(&mut self, region: Region, revision: u64, capacity: usize) -> bool {
        if self.active(region).or_else(|| self.previous(region)) > Some(revision) {
            return false;
        }
        self.cancel(region);
        self.pending.retain(|j| j.region != region);
        self.remember(region, revision, capacity);
        true
    }

    fn begin(&mut self) -> Option<Job> {
        let job = self.pending.pop_front()?;
        self.running = Some((job.region, job.revision));
        Some(job)
    }

    fn publish(&mut self, result: Ready) {
        // Only the worker calls begin. Once canceled, even a resubmission
        // with identical coordinates and revision after reset cannot revive it.
        if self.running.take() == Some((result.region, result.revision)) {
            self.ready.push_back(result);
        }
    }
}

impl Shared {
    fn run(&self, palette: Palette) {
        let mut queue = self.queue.lock().unwrap();
        while !queue.stopping {
            let Some(job) = queue.begin() else {
                queue = self.wake.wait(queue).unwrap();
                continue;
            };
            let coverage = queue.coverage;
            drop(queue);
            let mesh = extract(
                &job.cells,
                &palette,
                job.neighbors.each_ref().map(Option::as_deref),
                coverage,
                job.lighting.as_deref(),
            );
            queue = self.queue.lock().unwrap();
            queue.publish(Ready {
                region: job.region,
                revision: job.revision,
                mesh,
            });
        }
    }
}

impl Stream {
    /// Zero capacity rejects all jobs. A failed worker start yields Stopped on submit.
    pub fn new(capacity: usize, palette: Palette) -> Self {
        let shared = Arc::new(Shared::default());
        let state = shared.clone();
        let worker = thread::Builder::new()
            .name("kestrel-mesh".into())
            .spawn(move || state.run(palette))
            .ok();
        Self {
            capacity,
            shared,
            worker,
        }
    }

    /// A newer revision replaces even a completed but unread mesh.
    pub fn submit(&mut self, job: Job) -> Result<(), SubmitError> {
        if self.worker.as_ref().is_none_or(JoinHandle::is_finished) {
            return Err(SubmitError::Stopped);
        }
        self.shared
            .queue
            .lock()
            .unwrap()
            .submit(job, self.capacity)?;
        self.shared.wake.notify_one();
        Ok(())
    }

    /// Poll without blocking on the worker or an empty queue.
    pub fn try_recv(&mut self) -> Option<Ready> {
        self.try_recv_if(|_| true)
    }

    /// Pick the earliest fitting result. Deferred jobs remain cancellable.
    pub(crate) fn try_recv_if(&mut self, accept: impl FnMut(&Ready) -> bool) -> Option<Ready> {
        let mut queue = self.shared.queue.try_lock().ok()?;
        let index = queue.ready.iter().position(accept)?;
        let result = queue.ready.remove(index)?;
        queue.remember(result.region, result.revision, self.capacity);
        Some(result)
    }

    /// Cancel through this revision. Equal revisions favor removal.
    /// A stale unload returns false and leaves newer geometry intact.
    pub fn unload(&mut self, region: Region, revision: u64) -> bool {
        self.shared
            .queue
            .lock()
            .unwrap()
            .unload(region, revision, self.capacity)
    }

    /// Start a fresh revision sequence. The caller must also retire all
    /// previously received meshes and stop sending old session events.
    pub fn reset(&mut self) {
        self.reset_with(Coverage::default());
    }

    // Retire queued and in-flight geometry atomically with the occlusion rules.
    pub(crate) fn reset_with(&mut self, coverage: Coverage) {
        *self.shared.queue.lock().unwrap() = Queue {
            coverage,
            ..Queue::default()
        };
    }
}

impl Drop for Stream {
    fn drop(&mut self) {
        if let Some(worker) = self.worker.take() {
            if let Ok(mut queue) = self.shared.queue.lock() {
                queue.stopping = true;
            }
            self.shared.wake.notify_one();
            let _ = worker.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::EDGE;
    use std::time::{Duration, Instant};

    const A: Region = [-5, 0, 6];
    const B: Region = [4, -2, 0];
    const PALETTE: Palette = [[50, 120, 160, 255]; 256];

    fn job(region: Region, revision: u64) -> Job {
        Job {
            region,
            revision,
            cells: Arc::new([1; EDGE * EDGE * EDGE]),
            lighting: None,
            neighbors: Default::default(),
        }
    }

    fn finish(queue: &mut Queue, job: Job) {
        queue.publish(Ready {
            region: job.region,
            revision: job.revision,
            mesh: Mesh::default(),
        });
    }

    fn receive(stream: &mut Stream) -> Ready {
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            if let Some(result) = stream.try_recv() {
                return result;
            }
            assert!(Instant::now() < deadline, "worker result timed out");
            thread::sleep(Duration::from_millis(1));
        }
    }

    #[test]
    fn coalescing_keeps_fifo_and_limits_unread_results() {
        let mut queue = Queue::default();
        queue.submit(job(A, 1), 2).unwrap();
        queue.submit(job(B, 2), 2).unwrap();
        queue.submit(job(A, 3), 2).unwrap();
        let first = queue.begin().unwrap();
        assert_eq!((first.region, first.revision), (A, 3));
        assert_eq!(queue.submit(job([0; 3], 4), 2), Err(SubmitError::Full));
        finish(&mut queue, first);
        assert_eq!(queue.submit(job([0; 3], 4), 2), Err(SubmitError::Full));
        queue.submit(job(A, 5), 2).unwrap();
        assert!(queue.ready.is_empty());
        let second = queue.begin().unwrap();
        assert_eq!(second.region, B);
        finish(&mut queue, second);
        assert!(queue.unload(B, 2, 2));
        assert!(queue.ready.is_empty());
        assert_eq!(queue.begin().unwrap().revision, 5);
    }

    #[test]
    fn supersede_unload_and_reset_each_cancel_running_work() {
        let mut queue = Queue::default();
        queue.submit(job(A, 1), 1).unwrap();
        let first = queue.begin().unwrap();
        queue.submit(job(A, 2), 1).unwrap();
        finish(&mut queue, first);
        assert!(queue.ready.is_empty());

        let next = queue.begin().unwrap();
        assert!(!queue.unload(A, 1, 1));
        assert_eq!(queue.running, Some((A, 2)));
        assert!(queue.unload(A, 2, 1));
        assert_eq!(queue.submit(job(A, 2), 1), Err(SubmitError::Stale));
        finish(&mut queue, next);
        assert!(queue.ready.is_empty());

        queue.submit(job(A, 3), 1).unwrap();
        let old_session = queue.begin().unwrap();
        queue = Queue::default();
        queue.submit(job(A, 3), 1).unwrap();
        finish(&mut queue, old_session);
        assert!(queue.ready.is_empty());
        let current = queue.begin().unwrap();
        finish(&mut queue, current);
        assert_eq!(queue.ready.len(), 1);
    }

    #[test]
    fn worker_respects_boundaries_revisions_and_backpressure() {
        let mut stream = Stream::new(1, PALETTE);
        stream.submit(job(A, 0)).unwrap();
        assert_eq!(stream.submit(job(B, 1)), Err(SubmitError::Full));
        let mut latest = job(A, 2);
        latest.neighbors[4] = Some(latest.cells.clone());
        let expected = crate::mesh::mesh(
            &latest.cells,
            &PALETTE,
            latest.neighbors.each_ref().map(Option::as_deref),
        );
        stream.submit(latest).unwrap();
        assert_eq!(stream.submit(job(A, 1)), Err(SubmitError::Stale));
        assert!(!stream.unload(A, 1));
        let result = receive(&mut stream);
        assert_eq!((result.region, result.revision), (A, 2));
        assert_eq!(result.mesh, expected);
        assert_eq!(stream.submit(job(A, 2)), Err(SubmitError::Stale));
        assert!(stream.unload(A, 3));
        assert_eq!(stream.submit(job(A, 3)), Err(SubmitError::Stale));
        stream.submit(job(B, 4)).unwrap();
        assert_eq!(receive(&mut stream).region, B);
        assert!(stream.try_recv().is_none());
    }

    #[test]
    fn tombstones_are_bounded_and_reset_allows_revision_reuse() {
        let mut stream = Stream::new(2, PALETTE);
        for i in 1..=100 {
            assert!(stream.unload([i, 0, 0], i as u64));
        }
        {
            let queue = stream.shared.queue.lock().unwrap();
            assert_eq!(queue.history.len(), 2);
            assert_eq!(queue.floor, Some(98));
        }
        assert_eq!(stream.submit(job([1, 0, 0], 1)), Err(SubmitError::Stale));
        assert_eq!(stream.submit(job([100, 0, 0], 99)), Err(SubmitError::Stale));
        stream.submit(job(A, 101)).unwrap();
        stream.reset();
        let mut empty = job(A, 101);
        empty.cells = Arc::new([0; EDGE * EDGE * EDGE]);
        stream.submit(empty).unwrap();
        assert!(receive(&mut stream).mesh.indices.is_empty());
        stream.submit(job([1, 0, 0], 1)).unwrap();
        assert_eq!(receive(&mut stream).revision, 1);
    }

    #[test]
    fn shutdown_joins_and_releases_snapshots_even_with_no_reader() {
        let mut disabled = Stream::new(0, PALETTE);
        assert_eq!(disabled.submit(job(A, 0)), Err(SubmitError::Full));
        let mut stream = Stream::new(2, PALETTE);
        let snapshot = job(A, 1);
        let cells = Arc::downgrade(&snapshot.cells);
        stream.submit(snapshot).unwrap();
        stream.submit(job(B, 2)).unwrap();
        drop(stream);
        assert!(cells.upgrade().is_none());
    }
}
