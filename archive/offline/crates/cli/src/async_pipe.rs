// SPDX-License-Identifier: GPL-3.0-only
//! One in-flight display request. All stream I/O runs on a dedicated thread.
//! The supervisor owns handshake order and sequence numbers. On terminal
//! failure it must close the child to interrupt a blocked OS read or write.

use crate::wire::{Op, Packet, SIZE};
use kestrel_core::session::Dispatch;
use kestrel_runtime::Kind;
use std::{
    io::{Read, Write},
    sync::mpsc::{self, Receiver, SyncSender, TryRecvError},
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

type Result<T> = std::result::Result<T, &'static str>;
const FAILED: &str = "display worker unavailable";
const REJECTED: &str = "display worker reply rejected";
const BUSY: &str = "display request already pending";

#[derive(Clone, Copy)]
struct Request {
    packet: Packet,
    deadline: Instant,
    guarded: bool,
}

impl Request {
    fn expired(self) -> bool {
        Instant::now() >= self.deadline
    }

    fn accepts(self, reply: Packet) -> bool {
        let op = match self.packet.op {
            Op::Hello => Op::Ready,
            Op::Call if reply.fuel > 0 => Op::Reply,
            _ => return false,
        };
        reply
            == Packet {
                op,
                fuel: reply.fuel,
                ..self.packet
            }
    }
}

enum Command {
    Exchange(Request, Option<Dispatch>),
    Finish,
}

/// Only the local I/O thread can produce a skip. It has no wire representation.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Outcome {
    Reply(Packet),
    Skipped,
}

struct Queues {
    requests: SyncSender<Command>,
    replies: Receiver<Outcome>,
}

pub struct Channel {
    queues: Option<Queues>,
    outstanding: Option<Request>,
    io: JoinHandle<Result<()>>,
}

fn run_io(
    mut input: impl Write,
    mut output: impl Read,
    inbox: Receiver<Command>,
    outbox: SyncSender<Outcome>,
) -> Result<()> {
    while let Ok(command) = inbox.recv() {
        let Command::Exchange(request, dispatch) = command else {
            // Close the child's stdin before checking its stdout.
            // No extra frame or partial byte is valid on shutdown.
            drop(input);
            return match output.read(&mut [0]) {
                Ok(0) => Ok(()),
                _ => Err(FAILED),
            };
        };
        let encoded = request.packet.encode();
        if request.expired() {
            break;
        }
        // The one-shot claim orders dispatch against session invalidation.
        // A revoked request consumes neither pipe bytes nor a guest sequence.
        if dispatch.is_some_and(|guard| !guard.claim()) {
            outbox.try_send(Outcome::Skipped).map_err(|_| FAILED)?;
            continue;
        }
        let mut bytes = [0; SIZE];
        if request.expired()
            || input.write_all(&encoded).is_err()
            || input.flush().is_err()
            || request.expired()
            || output.read_exact(&mut bytes).is_err()
            || request.expired()
        {
            break;
        }
        let reply = Packet::decode(bytes).ok_or(FAILED)?;
        outbox.try_send(Outcome::Reply(reply)).map_err(|_| FAILED)?;
    }
    Err(FAILED)
}

impl Channel {
    pub fn connect(
        input: impl Write + Send + 'static,
        output: impl Read + Send + 'static,
    ) -> Result<Self> {
        let (requests, inbox) = mpsc::sync_channel(1);
        let (outbox, replies) = mpsc::sync_channel(1);
        let io = thread::Builder::new()
            .name("display-io".into())
            .spawn(move || run_io(input, output, inbox, outbox))
            .map_err(|_| FAILED)?;
        Ok(Self {
            queues: Some(Queues { requests, replies }),
            outstanding: None,
            io,
        })
    }

    pub fn pending(&self) -> bool {
        self.outstanding.is_some()
    }

    fn retire<T>(&mut self, error: &'static str) -> Result<T> {
        self.outstanding = None;
        self.queues = None;
        Err(error)
    }

    /// Never overwrite an outstanding request, even if a reply is buffered.
    pub fn send(&mut self, request: Packet, deadline: Instant) -> Result<()> {
        self.send_guarded(request, deadline, None)
    }

    pub fn send_guarded(
        &mut self,
        request: Packet,
        deadline: Instant,
        dispatch: Option<Dispatch>,
    ) -> Result<()> {
        let queues = self.queues.as_ref().ok_or(FAILED)?;
        if let Some(current) = self.outstanding {
            if current.expired() {
                return self.retire(FAILED);
            }
            return Err(BUSY);
        }
        if !matches!(request.op, Op::Hello | Op::Call)
            || Packet::decode(request.encode()).is_none()
            || dispatch.as_ref().is_some_and(|guard| {
                request.op != Op::Call
                    || request.kind != Kind::Actions
                    || request.value != guard.mask()
            })
        {
            return Err("invalid display request");
        }
        let next = Request {
            packet: request,
            deadline,
            guarded: dispatch.is_some(),
        };
        if next.expired()
            || queues
                .requests
                .try_send(Command::Exchange(next, dispatch))
                .is_err()
        {
            return self.retire(FAILED);
        }
        self.outstanding = Some(next);
        Ok(())
    }

    /// A reply is usable only before its deadline, including time in the queue.
    /// Any error here permanently retires both directions of the channel.
    pub fn poll(&mut self) -> Result<Option<Packet>> {
        match self.poll_outcome()? {
            Some(Outcome::Reply(packet)) => Ok(Some(packet)),
            Some(Outcome::Skipped) => self.retire(REJECTED),
            None => Ok(None),
        }
    }

    pub fn poll_outcome(&mut self) -> Result<Option<Outcome>> {
        let queues = self.queues.as_ref().ok_or(FAILED)?;
        let Some(request) = self.outstanding else {
            return Ok(None);
        };
        let received = queues.replies.try_recv();
        if request.expired() {
            return self.retire(FAILED);
        }
        match received {
            Ok(Outcome::Reply(reply)) if request.accepts(reply) => {
                self.outstanding = None;
                Ok(Some(Outcome::Reply(reply)))
            }
            Ok(Outcome::Skipped) if request.guarded => {
                self.outstanding = None;
                Ok(Some(Outcome::Skipped))
            }
            Ok(_) => self.retire(REJECTED),
            Err(TryRecvError::Empty) => Ok(None),
            Err(TryRecvError::Disconnected) => self.retire(FAILED),
        }
    }

    /// Ask an idle worker to close stdin, require clean stdout EOF, and
    /// confirm thread completion within the supervisor's shutdown budget.
    /// Retired and busy channels still get a bounded opportunity to exit.
    /// On timeout the owner must terminate the peer to release blocked I/O.
    /// Ordinary drop never waits for a thread.
    pub fn finish(self, deadline: Instant) -> Result<()> {
        let clean = self.outstanding.is_none()
            && Instant::now() < deadline
            && self
                .queues
                .as_ref()
                .is_some_and(|q| q.requests.try_send(Command::Finish).is_ok());
        drop(self.queues);
        while !self.io.is_finished() {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Err(FAILED);
            }
            thread::sleep(left.min(Duration::from_millis(1)));
        }
        if Instant::now() >= deadline {
            return Err(FAILED);
        }
        self.io.join().map_err(|_| FAILED)??;
        if clean && Instant::now() < deadline {
            Ok(())
        } else {
            Err(FAILED)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kestrel_core::{
        activation::Scope,
        session::{Change, Session},
        signals::Action,
    };
    use std::{
        io::{self, Cursor},
        time::Duration,
    };

    const HELLO: Packet = Packet {
        op: Op::Hello,
        generation: 13,
        kind: Kind::Actions,
        seq: 0,
        value: 0,
        fuel: 0,
    };
    const CALL: Packet = Packet {
        op: Op::Call,
        seq: 1,
        value: 7,
        ..HELLO
    };
    const READY: Packet = Packet {
        op: Op::Ready,
        ..HELLO
    };
    const REPLY: Packet = Packet {
        op: Op::Reply,
        fuel: 31,
        ..CALL
    };

    fn deadline() -> Instant {
        Instant::now() + Duration::from_secs(2)
    }

    fn collect(channel: &mut Channel) -> Result<Packet> {
        let limit = deadline();
        loop {
            if let Some(packet) = channel.poll()? {
                return Ok(packet);
            }
            assert!(Instant::now() < limit, "response not delivered");
            thread::yield_now();
        }
    }

    fn assert_retired(channel: &mut Channel) {
        assert!(!channel.pending());
        assert!(channel.poll().is_err());
        assert!(channel.send(CALL, deadline()).is_err());
    }

    fn guarded_forward() -> (Session, Dispatch) {
        let mut session = Session::default();
        let epoch = session
            .begin(Scope {
                identity: 1,
                profile: 1,
                destination: 1,
                policy: 1,
            })
            .unwrap();
        assert!(session.transition(epoch, Action::Forward, true));
        let (mask, token) = session.sample_guarded(epoch, 1).unwrap();
        assert_eq!(mask, 1);
        (session, token)
    }

    #[test]
    fn revocation_after_queueing_skips_guest_io_and_preserves_deadline() {
        let (mut session, token) = guarded_forward();
        let (mut reader, writer) = io::pipe().unwrap();
        let (requests, inbox) = mpsc::sync_channel(1);
        let (outbox, replies) = mpsc::sync_channel(1);
        let (release, gate) = mpsc::sync_channel(1);
        let mut channel = Channel {
            queues: Some(Queues { requests, replies }),
            outstanding: None,
            io: thread::spawn(move || {
                gate.recv_timeout(Duration::from_secs(2)).unwrap();
                run_io(writer, io::empty(), inbox, outbox)
            }),
        };
        let cutoff = deadline();
        channel
            .send_guarded(Packet { value: 1, ..CALL }, cutoff, Some(token))
            .unwrap();
        assert_eq!(channel.outstanding.unwrap().deadline, cutoff);
        session.invalidate(Change::Revoked);
        release.send(()).unwrap();
        loop {
            if let Some(result) = channel.poll_outcome().unwrap() {
                assert_eq!(result, Outcome::Skipped);
                break;
            }
            assert!(Instant::now() < cutoff);
            thread::yield_now();
        }
        assert!(!channel.pending());
        assert_eq!(channel.poll_outcome(), Ok(None));
        channel.finish(deadline()).unwrap();
        assert_eq!(
            reader.read(&mut [0]).unwrap(),
            0,
            "revoked bytes reached the guest"
        );
    }

    #[test]
    fn dispatch_binds_only_the_sampled_action_mask() {
        let (mut reader, writer) = io::pipe().unwrap();
        let reply = Packet { value: 1, ..REPLY };
        let mut channel = Channel::connect(writer, Cursor::new(reply.encode())).unwrap();
        for bad in [
            HELLO,
            Packet {
                kind: Kind::Fps,
                value: 1,
                ..CALL
            },
            CALL,
        ] {
            let (_session, token) = guarded_forward();
            assert!(channel.send_guarded(bad, deadline(), Some(token)).is_err());
            assert!(!channel.pending());
        }
        let (_session, token) = guarded_forward();
        let request = Packet { value: 1, ..CALL };
        channel
            .send_guarded(request, deadline(), Some(token))
            .unwrap();
        assert_eq!(collect(&mut channel), Ok(reply));
        channel.finish(deadline()).unwrap();
        let mut sent = Vec::new();
        reader.read_to_end(&mut sent).unwrap();
        assert_eq!(sent, request.encode());
    }

    #[test]
    fn buffered_skip_cannot_bypass_expiry_or_confirm_an_unguarded_call() {
        for guarded in [true, false] {
            let (requests, _inbox) = mpsc::sync_channel(1);
            let (outbox, replies) = mpsc::sync_channel(1);
            outbox.try_send(Outcome::Skipped).unwrap();
            let mut channel = Channel {
                queues: Some(Queues { requests, replies }),
                outstanding: Some(Request {
                    packet: CALL,
                    deadline: if guarded { Instant::now() } else { deadline() },
                    guarded,
                }),
                io: thread::spawn(|| Err(FAILED)),
            };
            let expected = if guarded { FAILED } else { REJECTED };
            assert_eq!(channel.poll_outcome(), Err(expected));
            assert_retired(&mut channel);
        }
    }

    #[test]
    fn delivers_each_handshake_and_data_response_once() {
        let replies = [READY.encode(), REPLY.encode()].concat();
        let (mut reader, writer) = io::pipe().unwrap();
        let mut channel = Channel::connect(writer, Cursor::new(replies)).unwrap();
        for (request, response) in [(HELLO, READY), (CALL, REPLY)] {
            assert_eq!(channel.poll(), Ok(None));
            channel.send(request, deadline()).unwrap();
            assert!(channel.pending());
            assert_eq!(channel.send(CALL, deadline()), Err(BUSY));
            assert_eq!(collect(&mut channel), Ok(response));
            assert!(!channel.pending());
            assert_eq!(channel.poll(), Ok(None));
            let mut frame = [0; SIZE];
            reader.read_exact(&mut frame).unwrap();
            assert_eq!(frame, request.encode());
        }
        assert_eq!(channel.finish(deadline()), Ok(()));
        assert_eq!(reader.read(&mut [0]).unwrap(), 0);
    }

    #[test]
    fn finish_closes_stdin_before_waiting_for_stdout_eof() {
        let (mut input, writer) = io::pipe().unwrap();
        let (reader, output) = io::pipe().unwrap();
        let peer = thread::spawn(move || {
            assert_eq!(input.read(&mut [0]).unwrap(), 0);
            drop(output);
        });
        let channel = Channel::connect(writer, reader).unwrap();
        assert_eq!(channel.finish(deadline()), Ok(()));
        peer.join().unwrap();
    }

    #[test]
    fn finish_rejects_extra_output_pending_work_and_expired_deadline() {
        let extra = Channel::connect(io::sink(), Cursor::new([1])).unwrap();
        assert_eq!(extra.finish(deadline()), Err(FAILED));
        let mut pending = Channel::connect(io::sink(), Cursor::new(REPLY.encode())).unwrap();
        pending.send(CALL, deadline()).unwrap();
        assert_eq!(pending.finish(deadline()), Err(FAILED));
        let expired = Channel::connect(io::sink(), io::empty()).unwrap();
        assert_eq!(expired.finish(Instant::now()), Err(FAILED));
    }

    #[test]
    fn finish_does_not_join_a_reader_waiting_for_eof() {
        struct HeldOpen {
            release: Receiver<()>,
            stopped: SyncSender<()>,
        }
        impl Read for HeldOpen {
            fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
                let _ = self.release.recv_timeout(Duration::from_secs(3));
                let _ = self.stopped.try_send(());
                Ok(0)
            }
        }
        let (release, gate) = mpsc::sync_channel(1);
        let (stopped, done) = mpsc::sync_channel(1);
        let output = HeldOpen {
            release: gate,
            stopped,
        };
        let channel = Channel::connect(io::sink(), output).unwrap();
        let cutoff = Instant::now() + Duration::from_millis(40);
        assert_eq!(channel.finish(cutoff), Err(FAILED));
        assert!(Instant::now() >= cutoff);
        assert_eq!(done.try_recv(), Err(TryRecvError::Empty));
        drop(release);
        done.recv_timeout(Duration::from_secs(2)).unwrap();
    }

    #[test]
    fn drop_never_joins_a_stalled_write() {
        struct HeldWriter {
            started: SyncSender<()>,
            release: Receiver<()>,
        }
        impl Write for HeldWriter {
            fn write(&mut self, _: &[u8]) -> io::Result<usize> {
                self.started.send(()).unwrap();
                let _ = self.release.recv_timeout(Duration::from_secs(3));
                Err(io::ErrorKind::BrokenPipe.into())
            }
            fn flush(&mut self) -> io::Result<()> {
                Ok(())
            }
        }
        let (release, gate) = mpsc::sync_channel(1);
        let (started, entered) = mpsc::sync_channel(1);
        let mut channel = Channel::connect(
            HeldWriter {
                started,
                release: gate,
            },
            io::empty(),
        )
        .unwrap();
        channel.send(CALL, deadline()).unwrap();
        entered.recv_timeout(Duration::from_secs(2)).unwrap();
        drop(channel);
        // The writer must still be waiting here, so the send must succeed.
        release.try_send(()).unwrap();
    }

    #[test]
    fn retires_on_wire_mismatch_or_invalid_fuel() {
        for reply in [
            READY,
            CALL,
            Packet {
                kind: Kind::Fps,
                ..REPLY
            },
            Packet {
                generation: 14,
                ..REPLY
            },
            Packet { seq: 2, ..REPLY },
            Packet { value: 8, ..REPLY },
            Packet { fuel: 0, ..REPLY },
            Packet {
                fuel: 50_001,
                ..REPLY
            },
        ] {
            let mut channel = Channel::connect(io::sink(), Cursor::new(reply.encode())).unwrap();
            channel.send(CALL, deadline()).unwrap();
            assert!(collect(&mut channel).is_err());
            assert_retired(&mut channel);
        }
    }

    #[test]
    fn invalid_request_never_reaches_worker_and_eof_is_terminal() {
        let mut channel = Channel::connect(io::sink(), io::empty()).unwrap();
        for bad in [READY, REPLY, Packet { value: 128, ..CALL }] {
            assert!(channel.send(bad, deadline()).is_err());
            assert!(!channel.pending());
        }
        channel.send(CALL, deadline()).unwrap();
        assert_eq!(collect(&mut channel), Err(FAILED));
        assert_retired(&mut channel);
        assert_eq!(channel.finish(deadline()), Err(FAILED));
    }

    #[test]
    fn expires_without_dispatch_or_delivery() {
        let mut channel = Channel::connect(io::sink(), Cursor::new(REPLY.encode())).unwrap();
        assert_eq!(channel.send(CALL, Instant::now()), Err(FAILED));
        assert_retired(&mut channel);

        // Arrange an already-buffered valid response, then miss the deadline.
        let (requests, _inbox) = mpsc::sync_channel(1);
        let (outbox, replies) = mpsc::sync_channel(1);
        outbox.try_send(Outcome::Reply(REPLY)).unwrap();
        let mut late = Channel {
            queues: Some(Queues { requests, replies }),
            outstanding: Some(Request {
                packet: CALL,
                deadline: Instant::now(),
                guarded: false,
            }),
            io: thread::spawn(|| Err(FAILED)),
        };
        assert_eq!(late.poll(), Err(FAILED));
        assert_retired(&mut late);
    }

    #[test]
    fn partial_frame_times_out_even_when_read_cannot_finish() {
        let (read, mut write) = io::pipe().unwrap();
        write.write_all(&REPLY.encode()[..SIZE - 1]).unwrap();
        let mut channel = Channel::connect(io::sink(), read).unwrap();
        let cutoff = Instant::now() + Duration::from_millis(50);
        channel.send(CALL, cutoff).unwrap();
        assert_eq!(channel.poll(), Ok(None));
        thread::sleep(cutoff.saturating_duration_since(Instant::now()));
        assert_eq!(channel.poll(), Err(FAILED));
        assert_retired(&mut channel);
        drop(write);
    }

    #[test]
    fn blocked_write_does_not_block_poll_or_another_channel() {
        struct Stalled(Receiver<()>);
        impl Write for Stalled {
            fn write(&mut self, _: &[u8]) -> io::Result<usize> {
                let _ = self.0.recv_timeout(Duration::from_secs(3));
                Err(io::Error::new(io::ErrorKind::BrokenPipe, "private"))
            }
            fn flush(&mut self) -> io::Result<()> {
                Ok(())
            }
        }
        let (release, gate) = mpsc::channel();
        let mut blocked = Channel::connect(Stalled(gate), io::empty()).unwrap();
        let mut active = Channel::connect(io::sink(), Cursor::new(REPLY.encode())).unwrap();
        blocked.send(CALL, deadline()).unwrap();
        assert_eq!(blocked.poll(), Ok(None));
        active.send(CALL, deadline()).unwrap();
        assert_eq!(collect(&mut active), Ok(REPLY));
        assert!(blocked.pending());
        drop(release);
        assert_eq!(collect(&mut blocked), Err(FAILED));
        assert_retired(&mut blocked);
    }
}
