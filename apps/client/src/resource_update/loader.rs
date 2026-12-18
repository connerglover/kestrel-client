//! The trusted supervisor submits local selections here. One worker per
//! launch runs outside the network and render loops. Only the newest pending
//! selection survives a burst of changes.
use super::{Cancellation, Rejected, Sender, Ticket};
use std::{
    path::PathBuf,
    sync::{Arc, Mutex, mpsc},
    thread,
};

struct Job {
    ticket: Ticket,
    base: Option<PathBuf>,
    layers: Vec<PathBuf>,
    result: mpsc::Sender<Result<(), Rejected>>,
}

pub struct Loader {
    requests: Sender,
    pending: Arc<Mutex<Option<Job>>>,
    wake: mpsc::SyncSender<()>,
    latest: Option<Cancellation>,
}

pub struct Selection {
    cancellation: Cancellation,
    result: mpsc::Receiver<Result<(), Rejected>>,
}

impl Selection {
    /// A successful result means queued, not presented. Read it once.
    pub fn try_result(&self) -> Option<Result<(), Rejected>> {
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
        let pending = Arc::new(Mutex::new(None));
        let work = Arc::clone(&pending);
        let (wake, wait) = mpsc::sync_channel(1);
        thread::Builder::new()
            .name("kestrel-packs".into())
            .spawn(move || {
                while wait.recv().is_ok() {
                    let Ok(mut slot) = work.lock() else { return };
                    let next = slot.take();
                    drop(slot);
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
            .lock()
            .map_err(|_| Rejected::Closed)?
            .replace(job);
        if let Some(previous) = previous {
            let _ = previous.result.send(Err(Rejected::Superseded));
        }
        // A full channel already guarantees a wakeup. The worker reads the
        // newest slot, so no filename or candidate is queued in the channel.
        if let Err(mpsc::TrySendError::Disconnected(_)) = self.wake.try_send(()) {
            self.pending.lock().map_err(|_| Rejected::Closed)?.take();
            return Err(Rejected::Closed);
        }
        Ok(Selection {
            cancellation,
            result,
        })
    }
}

impl Drop for Loader {
    fn drop(&mut self) {
        if let Some(latest) = self.latest.take() {
            let _ = latest.cancel();
        }
        // Dropping the wake sender retires the worker without waiting for
        // an in-flight read or decoder. Any remaining job checks its ticket.
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;
    const LIMIT: Duration = Duration::from_secs(5);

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
        assert!(matches!(loader.select(None, vec![]), Err(Rejected::Closed)));
        resume.send(()).unwrap();
        assert_eq!(
            last.result.recv_timeout(LIMIT).unwrap(),
            Err(Rejected::Closed)
        );
    }
}
