use crate::{Capability, Display, Error, Frame, Plugin};
use crossbeam_queue::ArrayQueue;
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

const CALLBACK_BUDGET: Duration = Duration::from_millis(25);

#[derive(Clone, Copy)]
struct Sample {
    epoch: u64,
    value: u16,
}

struct Mailbox {
    input: ArrayQueue<Sample>,
    output: ArrayQueue<Result<(u64, Display), Error>>,
    closed: AtomicBool,
}

/// Dedicated, rate-limited interpreter thread. Recreate on a profile, package
/// or permission change. The mailbox carries only the granted scalar. There
/// is never a queue of historical frames to drain on the rendering thread.
///
/// Fuel bounds guest execution. The elapsed-time check suppresses late
/// responses and suspends that worker, but cannot preempt an engine fault.
/// This thread is not a substitute for process-level containment.
pub struct Worker {
    capability: Capability,
    mailbox: Arc<Mailbox>,
    thread: JoinHandle<()>,
    epoch: u64,
    actions: Option<u16>,
    clear: bool,
    error: Option<Error>,
}

impl Worker {
    pub fn spawn(mut plugin: Plugin) -> Result<Self, Error> {
        let capability = plugin.capability;
        let mailbox = Arc::new(Mailbox {
            input: ArrayQueue::new(1),
            output: ArrayQueue::new(1),
            closed: AtomicBool::new(false),
        });
        let channel = Arc::clone(&mailbox);
        let thread = thread::Builder::new()
            .name("kestrel-hud".into())
            .spawn(move || {
                let period = match capability {
                    Capability::Fps => Duration::from_millis(250),
                    Capability::Keys => Duration::from_nanos(1_000_000_000u64.div_ceil(120)),
                };
                let mut next = Instant::now();
                while !channel.closed.load(Ordering::Acquire) {
                    if let Some(remaining) = next.checked_duration_since(Instant::now()) {
                        thread::park_timeout(remaining);
                        continue;
                    }
                    let Some(sample) = channel.input.pop() else {
                        thread::park();
                        continue;
                    };
                    let begin = Instant::now();
                    next = begin + period;
                    let result = plugin.invoke(sample.value).and_then(|reply| {
                        if begin.elapsed() > CALLBACK_BUDGET {
                            return Err(Error::Deadline);
                        }
                        Ok((sample.epoch, reply))
                    });
                    channel.output.force_push(result);
                    if result.is_err() {
                        break;
                    }
                }
            })
            .map_err(|_| Error::WorkerStopped)?;
        Ok(Self {
            capability,
            mailbox,
            thread,
            epoch: 0,
            actions: None,
            clear: false,
            error: None,
        })
    }

    /// Invalidate pending inputs and late outputs across a scene transition.
    /// Does not reset guest memory or restore a stopped worker.
    pub fn discard_samples(&mut self) {
        self.epoch = self.epoch.wrapping_add(1);
        self.actions = None;
        self.clear = false;
        self.mailbox.input.pop();
    }

    /// Coalesce superseded snapshots. No blocking on callbacks or untrusted work.
    pub fn submit(&mut self, frame: Frame) -> Result<(), Error> {
        if let Some(error) = self.error {
            return Err(error);
        }
        let value = self.capability.sample(frame);
        if self.capability == Capability::Keys {
            let actions = frame.focused.then_some(value);
            if actions != self.actions {
                self.actions = actions;
                self.epoch = self.epoch.wrapping_add(1);
            }
            if value == 0 {
                self.clear = true;
                self.mailbox.input.pop();
                return Ok(());
            }
        }
        let sample = Sample {
            epoch: self.epoch,
            value,
        };
        if self.mailbox.input.force_push(sample).is_none() {
            self.thread.thread().unpark();
        }
        Ok(())
    }

    /// Nonblocking. Focus loss clears the key display immediately without
    /// waiting for a guest callback. Never deliver replies from an earlier focus.
    pub fn poll(&mut self) -> Result<Option<Display>, Error> {
        if let Some(error) = self.error {
            return Err(error);
        }
        let finished = self.thread.is_finished();
        let output = self.mailbox.output.pop();
        if let Some(Err(error)) = output {
            self.error = Some(error);
            return Err(error);
        }
        if finished {
            self.error = Some(Error::WorkerStopped);
            return Err(Error::WorkerStopped);
        }
        let clear = std::mem::take(&mut self.clear);
        match output {
            Some(Ok((epoch, display))) if epoch == self.epoch => Ok(Some(display)),
            _ if clear => Ok(Some(Display::Keys(0))),
            _ => Ok(None),
        }
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        // Detach rather than join on a render path. Any in-flight result is
        // confined to this worker's private mailbox and discarded on exit.
        self.mailbox.closed.store(true, Ordering::Release);
        self.thread.thread().unpark();
    }
}
