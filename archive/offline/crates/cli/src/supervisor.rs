// SPDX-License-Identifier: GPL-3.0-only
//! Bounded probe supervisor for the two source-pinned display plugins.
//! No module bytes, account identifiers or paths travel over either channel.
//! The child still has ordinary OS privileges. Never accept external code here.
use crate::{
    async_pipe::{Channel, Outcome},
    budget::{Budget, Ticket},
    wire::{Op, Packet},
};
use kestrel_core::profile::DisplaySet;
use kestrel_core::session::Dispatch;
use kestrel_runtime::Kind;
#[cfg(any(test, not(windows)))]
use std::process::{Child, Command, Stdio};
#[cfg(any(windows, test))]
mod cpu;
use std::{
    env,
    process::ExitStatus,
    sync::atomic::{AtomicU64, Ordering},
    thread,
    time::{Duration, Instant},
};

type Result<T> = std::result::Result<T, &'static str>;
const FAILED: &str = "display worker unavailable";
const DISABLED: &str = "display disabled";
const REJECTED: &str = "display worker reply rejected";
const THROTTLED: &str = "display event budget exhausted";
const SETUP: Duration = Duration::from_secs(1);
const LIMIT: Duration = Duration::from_millis(50);
const SHUTDOWN: Duration = Duration::from_millis(250);
static NEXT: AtomicU64 = AtomicU64::new(1);

pub struct Displays {
    budget: Budget,
    epoch: Instant,
    rate: Option<Worker>,
    keys: Option<Worker>,
}
impl Displays {
    pub fn start_selected(set: DisplaySet) -> Result<Self> {
        Self::start_with(set, Worker::start)
    }

    fn start_with(set: DisplaySet, mut launch: impl FnMut(Kind) -> Result<Worker>) -> Result<Self> {
        if !set.fps && !set.keys {
            return Err(DISABLED);
        }
        // An absent role gets no generation, child process, channel or guest.
        let rate = set.fps.then(|| launch(Kind::Fps)).transpose()?;
        let keys = set.keys.then(|| launch(Kind::Actions)).transpose()?;
        Ok(Self {
            budget: Budget::default(),
            epoch: Instant::now(),
            rate,
            keys,
        })
    }
    #[cfg(test)]
    pub fn request_fps(&mut self, value: u16) -> Result<()> {
        self.request_fps_until(value, Instant::now() + LIMIT)
    }
    #[cfg(test)]
    pub fn request_actions(&mut self, value: u16) -> Result<()> {
        self.request_actions_until(value, Instant::now() + LIMIT, None)
    }
    pub fn request_fps_until(&mut self, value: u16, deadline: Instant) -> Result<()> {
        self.rate.as_mut().ok_or(DISABLED)?.submit_until(
            &mut self.budget,
            self.epoch.elapsed(),
            value,
            deadline,
            None,
        )
    }
    pub fn request_actions_until(
        &mut self,
        value: u16,
        deadline: Instant,
        dispatch: Option<Dispatch>,
    ) -> Result<()> {
        self.keys.as_mut().ok_or(DISABLED)?.submit_until(
            &mut self.budget,
            self.epoch.elapsed(),
            value,
            deadline,
            dispatch,
        )
    }
    pub fn poll_fps(&mut self) -> Result<Option<u16>> {
        self.rate
            .as_mut()
            .map_or(Ok(None), |worker| worker.poll(&mut self.budget))
    }
    #[cfg(test)]
    pub fn poll_actions(&mut self) -> Result<Option<u16>> {
        self.keys
            .as_mut()
            .map_or(Ok(None), |worker| worker.poll(&mut self.budget))
    }
    pub fn poll_action_outcome(&mut self) -> Result<Option<(u16, bool)>> {
        self.keys
            .as_mut()
            .map_or(Ok(None), |worker| worker.poll_outcome(&mut self.budget))
    }
    pub fn finish(mut self) -> Result<()> {
        let rate = self.rate.as_mut().map_or(Ok(()), Worker::finish);
        let keys = self.keys.as_mut().map_or(Ok(()), Worker::finish);
        rate.and(keys)
    }
}

// Real Windows processes retain their creation handle and an independent
// CPU ledger. Injected peers and the portable path use standard Child.
enum Peer {
    #[cfg(windows)]
    Windows {
        process: kestrel_worker_limits::Process,
        clock: Instant,
        cpu: cpu::CpuBudget,
    },
    #[cfg(any(test, not(windows)))]
    Standard(Child),
}

impl Peer {
    fn try_wait(&mut self) -> std::io::Result<Option<ExitStatus>> {
        match self {
            #[cfg(windows)]
            Self::Windows { process, .. } => process.try_wait(),
            #[cfg(any(test, not(windows)))]
            Self::Standard(child) => child.try_wait(),
        }
    }

    fn kill(&mut self) -> std::io::Result<()> {
        match self {
            #[cfg(windows)]
            Self::Windows { process, .. } => process.kill(),
            #[cfg(any(test, not(windows)))]
            Self::Standard(child) => child.kill(),
        }
    }

    fn within_budget(&mut self) -> bool {
        match self {
            #[cfg(windows)]
            Self::Windows {
                process,
                clock,
                cpu,
            } => process
                .cpu_time()
                .is_ok_and(|total| cpu.observe(clock.elapsed(), total)),
            #[cfg(any(test, not(windows)))]
            Self::Standard(_) => true,
        }
    }
}

struct Worker {
    child: Peer,
    pipe: Option<Channel>,
    ticket: Option<Ticket>,
    last: Packet,
}

impl Worker {
    fn start(kind: Kind) -> Result<Self> {
        let deadline = Instant::now() + SETUP;
        let generation = NEXT
            .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |v| v.checked_add(1))
            .map_err(|_| FAILED)?;
        let exe = env::current_exe().map_err(|_| FAILED)?;
        #[cfg(windows)]
        let (child, input, output) = {
            let (process, input, output) =
                kestrel_worker_limits::spawn_worker(&exe).map_err(|_| FAILED)?;
            (
                Peer::Windows {
                    process,
                    clock: Instant::now(),
                    cpu: cpu::CpuBudget::default(),
                },
                input,
                output,
            )
        };
        #[cfg(not(windows))]
        let (child, input, output) = {
            let mut child = Command::new(&exe)
                .current_dir(exe.parent().ok_or(FAILED)?)
                .env_clear()
                .arg("__display-worker")
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .spawn()
                .map_err(|_| FAILED)?;
            let (Some(input), Some(output)) = (child.stdin.take(), child.stdout.take()) else {
                let _ = child.kill();
                let _ = child.wait();
                return Err(FAILED);
            };
            (Peer::Standard(child), input, output)
        };
        let hello = Packet {
            op: Op::Hello,
            kind,
            generation,
            seq: 0,
            value: 0,
            fuel: 0,
        };
        let mut worker = Self {
            child,
            pipe: None,
            ticket: None,
            last: hello,
        };
        let pipe = Channel::connect(input, output)?;
        // Keep the pipe in the cleanup path even on a failed handshake.
        let pipe = worker.pipe.insert(pipe);
        // Only activation waits. Pump frame requests without waiting for stream I/O.
        pipe.send(hello, deadline)?;
        while pipe.poll()?.is_none() {
            thread::sleep(Duration::from_millis(1));
        }
        // Admission has a separate setup deadline. Execution accounting
        // begins only after validating Ready, before the first call.
        if !worker.child.within_budget() || Instant::now() >= deadline {
            return worker.fail(FAILED);
        }
        Ok(worker)
    }

    #[cfg(test)]
    fn submit(&mut self, budget: &mut Budget, now: Duration, value: u16) -> Result<()> {
        self.submit_until(budget, now, value, Instant::now() + LIMIT, None)
    }

    fn submit_until(
        &mut self,
        budget: &mut Budget,
        now: Duration,
        value: u16,
        deadline: Instant,
        dispatch: Option<Dispatch>,
    ) -> Result<()> {
        let deadline = deadline.min(Instant::now() + LIMIT);
        if !self.child.within_budget() {
            return self.fail(FAILED);
        }
        let pipe = self.pipe.as_mut().ok_or(FAILED)?;
        if self.ticket.is_some() || pipe.pending() {
            return Err("display request pending");
        }
        let seq = self.last.seq.checked_add(1).ok_or(FAILED)?;
        let request = Packet {
            op: Op::Call,
            seq,
            value,
            ..self.last
        };
        let slot = match request.kind {
            Kind::Fps => 0,
            Kind::Actions if value <= 127 => 1,
            Kind::Actions => return Err("invalid logical action"),
        };
        let ticket = budget.reserve(slot, now).ok_or(THROTTLED)?;
        if pipe.send_guarded(request, deadline, dispatch).is_err() {
            return self.fail(FAILED);
        }
        self.last = request;
        self.ticket = Some(ticket);
        Ok(())
    }
    fn poll(&mut self, budget: &mut Budget) -> Result<Option<u16>> {
        match self.poll_outcome(budget)? {
            Some((value, false)) => Ok(Some(value)),
            None => Ok(None),
            Some((_, true)) => self.fail(REJECTED),
        }
    }

    fn poll_outcome(&mut self, budget: &mut Budget) -> Result<Option<(u16, bool)>> {
        let reply = self.pipe.as_mut().ok_or(FAILED)?.poll_outcome();
        let result = match reply {
            Ok(None) => return Ok(None),
            Ok(Some(result)) => result,
            Err(error) => return self.fail(error),
        };
        if !self.child.within_budget() {
            return self.fail(FAILED);
        }
        let (fuel, skipped) = match result {
            Outcome::Reply(packet) => (u64::from(packet.fuel), false),
            Outcome::Skipped if self.last.kind == Kind::Actions => (0, true),
            _ => return self.fail(REJECTED),
        };
        if !self
            .ticket
            .take()
            .is_some_and(|ticket| budget.settle(ticket, fuel))
        {
            return self.fail(REJECTED);
        }
        // Only sent packets consume sequence numbers. Retain the event
        // charge even if revocation prevented any guest execution.
        if skipped {
            self.last.seq = self.last.seq.checked_sub(1).ok_or(REJECTED)?;
        }
        Ok(Some((self.last.value, skipped)))
    }
    fn wait_until(&mut self, deadline: Instant) -> Result<bool> {
        loop {
            if let Some(status) = self.child.try_wait().map_err(|_| FAILED)? {
                return Ok(status.success());
            }
            if Instant::now() >= deadline {
                return Err(FAILED);
            }
            thread::sleep(Duration::from_millis(2));
        }
    }
    fn finish(&mut self) -> Result<()> {
        if self.ticket.is_some() {
            return self.fail(FAILED);
        }
        // Closing stdin, validating stdout EOF, joining I/O and observing
        // a successful child exit all share one graceful shutdown deadline.
        let deadline = Instant::now() + SHUTDOWN;
        if self.pipe.take().is_some_and(|p| p.finish(deadline).is_ok())
            && matches!(self.wait_until(deadline), Ok(true))
            && self.child.within_budget()
            && Instant::now() < deadline
        {
            return Ok(());
        }
        self.fail(FAILED)
    }

    fn fail<T>(&mut self, reason: &'static str) -> Result<T> {
        Err(if self.stop() { reason } else { FAILED })
    }

    fn stop(&mut self) -> bool {
        self.ticket = None;
        // Kill before joining: a blocked read can depend on the child exiting.
        // Attempt reaping and pipe cleanup even on a failed status check or kill.
        let deadline = Instant::now() + SHUTDOWN;
        let status = self.child.try_wait();
        let stopped = matches!(status, Ok(Some(_))) || self.child.kill().is_ok();
        let reaped = self.wait_until(deadline).is_ok();
        let closed = self.pipe.take().is_none_or(|p| p.finish(deadline).is_ok());
        status.is_ok() && stopped && reaped && closed
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(test)]
impl Displays {
    /// Skip executable discovery and the handshake for injected test transports.
    pub(crate) fn test_pair(rate: (Child, Channel), keys: (Child, Channel)) -> Self {
        Self::test_selected(Some(rate), Some(keys))
    }

    pub(crate) fn test_selected(
        mut rate: Option<(Child, Channel)>,
        mut keys: Option<(Child, Channel)>,
    ) -> Self {
        let set = DisplaySet {
            fps: rate.is_some(),
            keys: keys.is_some(),
        };
        Self::start_with(set, |kind| {
            let (transport, generation) = match kind {
                Kind::Fps => (rate.take(), 1),
                Kind::Actions => (keys.take(), 2),
            };
            let (child, pipe) = transport.expect("unselected or repeated test activation");
            Ok(Worker {
                child: Peer::Standard(child),
                pipe: Some(pipe),
                ticket: None,
                last: Packet {
                    op: Op::Hello,
                    kind,
                    generation,
                    seq: 0,
                    value: 0,
                    fuel: 0,
                },
            })
        })
        .expect("test requires at least one selected worker")
    }
}

#[cfg(test)]
#[path = "supervisor/tests.rs"]
mod tests_extra;

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        io::{self, Cursor, Read},
        sync::mpsc::{self, Receiver},
    };

    const CALL: Packet = Packet {
        op: Op::Call,
        kind: Kind::Actions,
        generation: 8,
        seq: 2,
        value: 7,
        fuel: 0,
    };
    const VALID: Packet = Packet {
        op: Op::Reply,
        fuel: 9,
        ..CALL
    };

    #[test]
    fn reject_previous_activation_wrong_value_zero_fuel_and_duplicate() {
        for p in [
            Packet { seq: 1, ..VALID },
            Packet {
                generation: 7,
                ..VALID
            },
            Packet {
                kind: Kind::Fps,
                ..VALID
            },
            Packet { value: 6, ..VALID },
            Packet { fuel: 0, ..VALID },
            Packet {
                op: Op::Call,
                fuel: 0,
                ..VALID
            },
        ] {
            let mut pipe = Channel::connect(io::sink(), Cursor::new(p.encode())).unwrap();
            pipe.send(CALL, Instant::now() + SETUP).unwrap();
            loop {
                match pipe.poll() {
                    Ok(None) => thread::yield_now(),
                    x => {
                        assert_eq!(x, Err(REJECTED));
                        break;
                    }
                }
            }
        }
    }

    struct Stalled(Receiver<()>);
    impl Read for Stalled {
        fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
            let _ = self.0.recv();
            Ok(0)
        }
    }

    #[test]
    fn blocked_reader_does_not_block_supervisor_or_sibling() {
        let (tx, rx) = mpsc::channel();
        let mut stalled = Channel::connect(io::sink(), Stalled(rx)).unwrap();
        let mut sibling = Channel::connect(io::sink(), Cursor::new(VALID.encode())).unwrap();
        let start = Instant::now();
        stalled.send(CALL, start + LIMIT).unwrap();
        sibling.send(CALL, start + SETUP).unwrap();
        while sibling.pending() {
            if let Some(p) = sibling.poll().unwrap() {
                assert_eq!(p, VALID)
            }
        }
        loop {
            match stalled.poll() {
                Ok(None) => thread::yield_now(),
                x => {
                    assert_eq!(x, Err(FAILED));
                    break;
                }
            }
        }
        assert!(start.elapsed() >= LIMIT);

        drop(tx);
    }
}
