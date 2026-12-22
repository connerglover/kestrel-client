//! The trusted supervisor submits local selections here. One worker per
//! launch runs outside the network and render loops. Only the newest pending
//! selection survives a burst of changes.
use super::{Cancellation, Rejected, Sender, Ticket};
use std::{
    path::PathBuf,
    sync::{
        Arc, Mutex, Weak,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
};

struct Job {
    ticket: Ticket,
    base: Option<PathBuf>,
    layers: Vec<PathBuf>,
    result: mpsc::Sender<Result<(), Rejected>>,
}

#[derive(Default)]
struct Pending {
    job: Mutex<Option<Job>>,
    closed: AtomicBool,
}

pub struct Loader {
    requests: Sender,
    pending: Arc<Pending>,
    wake: mpsc::SyncSender<()>,
    latest: Option<Cancellation>,
}

pub struct Selection {
    loader: Weak<Pending>,
    cancellation: Cancellation,
    result: mpsc::Receiver<Result<(), Rejected>>,
}

impl Selection {
    /// A successful result means queued, not presented. Read it once.
    /// A retired loader or viewport invalidates even unread successes.
    pub fn try_result(&self) -> Option<Result<(), Rejected>> {
        // Either end can retire while a filesystem operation is stalled.
        // Never wait for that operation to report the closed session.
        if self
            .loader
            .upgrade()
            .is_none_or(|queue| queue.closed.load(Ordering::Acquire))
            || self
                .cancellation
                .slot
                .upgrade()
                .is_none_or(|slot| slot.closed.load(Ordering::Acquire))
        {
            return Some(Err(Rejected::Closed));
        }
        match self.result.try_recv() {
            Ok(outcome) => Some(outcome),
            Err(mpsc::TryRecvError::Empty) => None,
            Err(mpsc::TryRecvError::Disconnected) => Some(Err(Rejected::Closed)),
        }
    }

    pub fn cancel(self) -> Result<(), Rejected> {
        self.cancellation.cancel()
    }
}

impl Loader {
    pub fn new(requests: Sender) -> std::io::Result<Self> {
        Self::start(requests, |job| {
            let result = job.ticket.load_terrain(job.base.as_deref(), &job.layers);
            let _ = job.result.send(result);
        })
    }

    fn start(requests: Sender, mut run: impl FnMut(Job) + Send + 'static) -> std::io::Result<Self> {
        let pending = Arc::new(Pending::default());
        let work = Arc::downgrade(&pending);
        let (wake, wait) = mpsc::sync_channel(1);
        thread::Builder::new()
            .name("kestrel-packs".into())
            .spawn(move || {
                while wait.recv().is_ok() {
                    // Borrow the queue only for pickup. The loader can drop
                    // pending paths and receipts even if run() is blocked.
                    let next = {
                        let Some(queue) = work.upgrade() else { return };
                        let Ok(mut slot) = queue.job.lock() else {
                            return;
                        };
                        if queue.closed.load(Ordering::Acquire) {
                            return;
                        }
                        slot.take()
                    };
                    if let Some(job) = next {
                        run(job);
                    }
                }
            })?;
        Ok(Self {
            requests,
            pending,
            wake,
            latest: None,
        })
    }

    /// Highest-priority override first. Submission never waits for file I/O.
    pub fn select(
        &mut self,
        base: Option<PathBuf>,
        layers: Vec<PathBuf>,
    ) -> Result<Selection, Rejected> {
        let ticket = self.requests.begin()?;
        let cancellation = ticket.cancellation();
        self.latest = Some(cancellation.clone());
        let (tx, result) = mpsc::channel();
        let job = Job {
            ticket,
            base,
            layers,
            result: tx,
        };
        let previous = self
            .pending
            .job
            .lock()
            .map_err(|_| Rejected::Closed)?
            .replace(job);
        if let Some(previous) = previous {
            let _ = previous.result.send(Err(Rejected::Superseded));
        }
        // A full channel already guarantees a wakeup. The worker reads the
        // newest slot, so no filename or candidate is queued in the channel.
        if let Err(mpsc::TrySendError::Disconnected(_)) = self.wake.try_send(()) {
            self.pending
                .job
                .lock()
                .map_err(|_| Rejected::Closed)?
                .take();
            return Err(Rejected::Closed);
        }
        Ok(Selection {
            loader: Arc::downgrade(&self.pending),
            cancellation,
            result,
        })
    }
}

impl Drop for Loader {
    fn drop(&mut self) {
        self.pending.closed.store(true, Ordering::Release);
        if let Some(latest) = self.latest.take() {
            let _ = latest.cancel();
        }
        // The queue and wake sender drop without waiting for in-flight I/O.
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;
    const LIMIT: Duration = Duration::from_secs(5);

    #[test]
    fn teardown_invalidates_unread_success_on_either_end() {
        for close_loader in [true, false] {
            let (requests, mut receiver) = super::super::channel();
            let (done, completion) = mpsc::channel();
            let mut loader = Loader::start(requests, move |job| {
                job.ticket.load_terrain(None, &[]).unwrap();
                job.result.send(Ok(())).unwrap();
                done.send(()).unwrap();
            })
            .unwrap();
            let selection = loader.select(None, vec![]).unwrap();
            completion.recv_timeout(LIMIT).unwrap();
            if close_loader {
                drop(loader);
                assert!(receiver.try_take().is_none());
            } else {
                drop(receiver);
            }
            assert_eq!(selection.try_result(), Some(Err(Rejected::Closed)));
        }
    }

    #[test]
    fn dropping_loader_retires_pending_job_before_stalled_worker_returns() {
        let (requests, mut receiver) = super::super::channel();
        let (started, ready) = mpsc::channel();
        let (resume, gate) = mpsc::channel();
        let mut loader = Loader::start(requests, move |job| {
            started.send(()).unwrap();
            if gate.recv_timeout(LIMIT).is_ok() {
                let _ = job.result.send(job.ticket.load_terrain(None, &[]));
            }
        })
        .unwrap();
        let running = loader.select(None, vec![]).unwrap();
        ready.recv_timeout(LIMIT).unwrap();
        let pending = loader.select(None, vec![]).unwrap();
        // A transient queue borrow during pickup must not extend the
        // supervisor's lifetime from the receipt's point of view.
        let queue = loader.pending.clone();
        drop(loader);
        assert_eq!(pending.try_result(), Some(Err(Rejected::Closed)));
        assert_eq!(running.try_result(), Some(Err(Rejected::Closed)));
        drop(queue);
        resume.send(()).unwrap();
        // Retirement must discard the pending job instead of dispatching
        // it behind the stalled one and relying on late cancellation.
        assert_eq!(
            ready.recv_timeout(LIMIT),
            Err(mpsc::RecvTimeoutError::Disconnected)
        );
        assert!(receiver.try_take().is_none());
    }

    #[test]
    fn burst_keeps_only_last_job_and_retires_a_stalled_load_on_disconnect() {
        let (requests, mut receiver) = super::super::channel();
        let (started, ready) = mpsc::channel();
        let (resume, gate) = mpsc::channel();
        let mut loader = Loader::start(requests, move |job| {
            started.send(()).unwrap();
            gate.recv_timeout(LIMIT).unwrap();
            let _ = job.result.send(job.ticket.load_terrain(None, &[]));
        })
        .unwrap();
        let first = loader.select(None, vec![]).unwrap();
        ready.recv_timeout(LIMIT).unwrap();
        assert_eq!(first.try_result(), None);
        let mut last = loader.select(None, vec![]).unwrap();
        for _ in 0..64 {
            let next = loader.select(None, vec![]).unwrap();
            assert_eq!(last.try_result(), Some(Err(Rejected::Superseded)));
            last = next;
        }
        assert!(receiver.try_take().is_none());
        resume.send(()).unwrap();
        ready.recv_timeout(LIMIT).unwrap();
        assert_eq!(first.try_result(), Some(Err(Rejected::Superseded)));
        drop(receiver);
        assert_eq!(last.try_result(), Some(Err(Rejected::Closed)));
        assert!(matches!(loader.select(None, vec![]), Err(Rejected::Closed)));
        resume.send(()).unwrap();
        assert_eq!(
            last.result.recv_timeout(LIMIT).unwrap(),
            Err(Rejected::Closed)
        );
    }
}
