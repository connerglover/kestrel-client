// SPDX-License-Identifier: GPL-3.0-only
//! Transport fault injection. Helpers are copies of the test executable
//! without a game, guest or desktop window.

use super::*;
use crate::{async_pipe::Channel, wire::SIZE};
use std::{
    io::{self, Cursor, Read, Write},
    sync::mpsc,
};

const CALL: Packet = Packet {
    kind: Kind::Fps,
    op: Op::Call,
    generation: 11,
    seq: 1,
    value: 144,
    fuel: 0,
};
const REPLY: Packet = Packet {
    op: Op::Reply,
    fuel: 7,
    ..CALL
};
const ACTION_CALL: Packet = Packet {
    kind: Kind::Actions,
    value: 9,
    ..CALL
};

fn helper() -> Command {
    let mut cmd = Command::new(env::current_exe().unwrap());
    cmd.env_clear()
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    cmd
}

fn worker(child: Child, pipe: Channel, generation: u64) -> Worker {
    Worker {
        child: Peer::Standard(child),
        pipe: Some(pipe),
        ticket: None,
        last: Packet {
            op: Op::Hello,
            generation,
            seq: 0,
            value: 0,
            ..CALL
        },
    }
}

fn collect<T>(mut poll: impl FnMut() -> Result<Option<T>>) -> Result<T> {
    let cutoff = Instant::now() + Duration::from_secs(2);
    loop {
        if let Some(value) = poll()? {
            return Ok(value);
        }
        assert!(Instant::now() < cutoff, "request did not complete");
        thread::yield_now();
    }
}

#[test]
fn early_exit_and_partial_eof_close_the_channel() {
    let mut child = helper()
        .arg("--list")
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    // Drain the test listing before checking EOF on the real child pipe.
    let mut output = child.stdout.take().unwrap();
    io::copy(&mut output, &mut io::sink()).unwrap();
    assert!(child.wait().unwrap().success());
    let pipe = Channel::connect(io::sink(), output).unwrap();
    let mut exited = worker(child, pipe, CALL.generation);
    let mut budget = Budget::default();
    exited
        .submit(&mut budget, Duration::ZERO, CALL.value)
        .unwrap();
    assert_eq!(collect(|| exited.poll(&mut budget)), Err(FAILED));
    assert!(exited.pipe.is_none());
    assert!(exited.ticket.is_none());
    exited.stop(); // An already reaped child must tolerate repeated shutdown.
    assert!(exited.child.try_wait().unwrap().is_some());

    let truncated = Cursor::new(REPLY.encode()[..SIZE - 1].to_vec());
    let mut pipe = Channel::connect(io::sink(), truncated).unwrap();
    pipe.send(CALL, Instant::now() + SETUP).unwrap();
    assert_eq!(collect(|| pipe.poll()), Err(FAILED));
}

#[test]
fn finish_cannot_turn_a_prior_stop_into_success() {
    let mut child = helper().arg("--list").spawn().unwrap();
    assert_eq!(child.wait().unwrap().code(), Some(0));
    let pipe = Channel::connect(io::sink(), io::empty()).unwrap();
    let mut stopped = worker(child, pipe, CALL.generation);

    assert!(stopped.stop());
    assert!(stopped.pipe.is_none());
    assert_eq!(stopped.finish(), Err(FAILED));
    assert_eq!(stopped.child.try_wait().unwrap().unwrap().code(), Some(0));
}

#[test]
fn finish_requires_exact_eof_after_a_valid_reply_even_with_exit_zero() {
    // Hold the child status constant and vary only the bytes after the reply.
    let frame = REPLY.encode();
    for (extra, expected) in [(0, Ok(())), (1, Err(FAILED)), (SIZE, Err(FAILED))] {
        let mut child = helper().arg("--list").spawn().unwrap();
        assert_eq!(child.wait().unwrap().code(), Some(0));
        let output = [frame.as_slice(), &frame[..extra]].concat();
        let pipe = Channel::connect(io::sink(), Cursor::new(output)).unwrap();
        let mut exited = worker(child, pipe, CALL.generation);
        let mut budget = Budget::default();
        exited
            .submit(&mut budget, Duration::ZERO, CALL.value)
            .unwrap();
        assert_eq!(collect(|| exited.poll(&mut budget)), Ok(CALL.value));
        assert!(exited.ticket.is_none());
        assert_eq!(exited.finish(), expected, "{extra} trailing bytes");
        assert!(exited.pipe.is_none());
        assert_eq!(exited.child.try_wait().unwrap().unwrap().code(), Some(0));
    }
}

#[test]
fn exited_worker_times_out_while_another_writer_holds_stdout_open() {
    struct Output(io::PipeReader, mpsc::Sender<usize>);
    impl Read for Output {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            let count = self.0.read(buf)?;
            let _ = self.1.send(count);
            Ok(count)
        }
    }

    let bound = Duration::from_secs(3);
    for delay_eof in [false, true] {
        // A terse, empty test listing exits successfully without writing bytes.
        // Keep a duplicate of its stdout here instead of spawning a descendant.
        let (reader, writer) = io::pipe().unwrap();
        let holder = delay_eof.then(|| writer.try_clone().unwrap());
        let child = helper()
            .args(["--list", "--format", "terse", "--exact", "__no_such_test__"])
            .stdout(writer)
            .spawn()
            .unwrap();
        let (notify, reads) = mpsc::channel();
        let pipe = Channel::connect(io::sink(), Output(reader, notify)).unwrap();
        let mut exited = worker(child, pipe, CALL.generation);
        assert_eq!(exited.wait_until(Instant::now() + bound), Ok(true));

        // Release even on a regressed, indefinitely blocking finish.
        let (done, result) = mpsc::channel();
        let task = thread::spawn(move || {
            let start = Instant::now();
            let status = exited.finish();
            let _ = done.send((status, start.elapsed()));
            exited
        });
        let outcome = result.recv_timeout(bound);
        drop(holder);
        let (status, elapsed) = outcome.expect("finish waited for the extra writer");
        let mut exited = task.join().unwrap();
        if delay_eof {
            assert_eq!(status, Err(FAILED));
            assert!(elapsed >= SHUTDOWN && elapsed < bound);
        } else {
            assert_eq!(status, Ok(()));
        }
        // The pending read must reach EOF and release the reader after close.
        assert_eq!(reads.recv_timeout(bound), Ok(0));
        assert_eq!(
            reads.recv_timeout(bound),
            Err(mpsc::RecvTimeoutError::Disconnected)
        );
        assert!(exited.pipe.is_none());
        assert!(exited.child.try_wait().unwrap().unwrap().success());
        assert_eq!(exited.finish(), Err(FAILED));
    }
}

#[test]
fn broken_write_or_flush_cannot_accept_a_buffered_reply() {
    struct Broken {
        fail_flush: bool,
    }
    impl Write for Broken {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            if self.fail_flush {
                Ok(bytes.len())
            } else {
                Err(io::Error::new(
                    io::ErrorKind::BrokenPipe,
                    "private write detail",
                ))
            }
        }
        fn flush(&mut self) -> io::Result<()> {
            Err(io::Error::new(
                io::ErrorKind::BrokenPipe,
                "private flush detail",
            ))
        }
    }
    for fail_flush in [true, false] {
        let mut pipe =
            Channel::connect(Broken { fail_flush }, Cursor::new(REPLY.encode())).unwrap();
        pipe.send(CALL, Instant::now() + SETUP).unwrap();
        assert_eq!(collect(|| pipe.poll()), Err(FAILED));
        assert_eq!(pipe.send(CALL, Instant::now() + SETUP), Err(FAILED));
    }
}

#[test]
fn timeout_discards_late_valid_response_and_keeps_full_charge() {
    // Hold back the last byte until the supervisor has stopped the instance.
    let (read, mut write) = io::pipe().unwrap();
    write.write_all(&REPLY.encode()[..SIZE - 1]).unwrap();
    let pipe = Channel::connect(io::sink(), read).unwrap();
    let child = helper().arg("--list").spawn().unwrap();
    let mut delayed = worker(child, pipe, CALL.generation);
    let mut budget = Budget::default();
    let started = Instant::now();
    delayed
        .submit(&mut budget, Duration::ZERO, CALL.value)
        .unwrap();
    assert!(delayed.ticket.is_some());
    assert_eq!(collect(|| delayed.poll(&mut budget)), Err(FAILED));
    assert!(started.elapsed() >= LIMIT);
    assert!(delayed.pipe.is_none());
    assert!(delayed.child.try_wait().unwrap().is_some());
    write.write_all(&REPLY.encode()[SIZE - 1..]).unwrap();
    drop(write);
    assert_eq!(
        delayed.submit(&mut budget, Duration::ZERO, CALL.value),
        Err(FAILED)
    );
    assert!(delayed.ticket.is_none());
    // One failed call retains its 50,000-unit reservation. No retry is charged.
    for _ in 0..39 {
        assert!(budget.reserve(0, Duration::ZERO).is_some());
    }
    assert!(budget.reserve(0, Duration::ZERO).is_none());
    assert!(budget.reserve(0, Duration::from_secs(1)).is_some());
}

const HELPER: &str = "KESTREL_TEST_CHILD_WAIT";
const HELPER_TEST: &str =
    "supervisor::tests_extra::drop_terminates_a_live_child_and_allows_fresh_activation";

// A dedicated stderr signal distinguishes a waiting child from one that
// never started. Keep the stdin writer separate for the forced-close tests.
fn waiting_child(mode: &str) -> (Worker, std::process::ChildStdin, std::process::ChildStderr) {
    let mut child = helper()
        .args(["--exact", HELPER_TEST])
        .env(HELPER, mode)
        .stdin(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let input = child.stdin.take().unwrap();
    let mut ready = child.stderr.take().unwrap();
    let pipe = Channel::connect(io::sink(), io::empty()).unwrap();
    let mut live = worker(child, pipe, CALL.generation);
    let (signal, received) = mpsc::channel();
    thread::spawn(move || {
        let mut marker = [0];
        let _ = signal.send(ready.read_exact(&mut marker).map(|()| (marker, ready)));
    });
    let (marker, output) = received
        .recv_timeout(Duration::from_secs(5))
        .unwrap()
        .unwrap();
    assert_eq!(marker, *b"!");
    assert!(live.child.try_wait().unwrap().is_none());
    (live, input, output)
}

fn connected_child(mode: &str) -> Worker {
    let (mut live, input, output) = waiting_child(mode);
    live.pipe = Some(Channel::connect(input, output).unwrap());
    live
}

#[test]
fn empty_selection_never_tries_to_start_a_worker() {
    let set = DisplaySet {
        fps: false,
        keys: false,
    };
    let result = Displays::start_with(set, |_| panic!("unexpected launch"));
    assert_eq!(result.err(), Some(DISABLED));
}

#[test]
fn only_selected_role_launches_receives_samples_and_exits_cleanly() {
    for selected in [Kind::Fps, Kind::Actions] {
        let set = DisplaySet {
            fps: selected == Kind::Fps,
            keys: selected == Kind::Actions,
        };
        let mut launched = Vec::new();
        let mut displays = Displays::start_with(set, |kind| {
            assert_eq!(kind, selected);
            launched.push(kind);
            let mut worker = connected_child(match kind {
                Kind::Fps => "echo",
                Kind::Actions => "echo-actions",
            });
            worker.last.kind = kind;
            Ok(worker)
        })
        .unwrap();
        assert_eq!(launched, [selected]);
        match selected {
            Kind::Fps => {
                assert_eq!(displays.request_actions(ACTION_CALL.value), Err(DISABLED));
                displays.request_fps(CALL.value).unwrap();
                assert_eq!(displays.poll_actions(), Ok(None));
                assert_eq!(collect(|| displays.poll_fps()), Ok(CALL.value));
            }
            Kind::Actions => {
                assert_eq!(displays.request_fps(CALL.value), Err(DISABLED));
                displays.request_actions(ACTION_CALL.value).unwrap();
                assert_eq!(displays.poll_fps(), Ok(None));
                assert_eq!(collect(|| displays.poll_actions()), Ok(ACTION_CALL.value));
            }
        }
        assert_eq!(displays.finish(), Ok(()));
    }
}

#[test]
fn failed_second_activation_drops_the_first_worker() {
    let mut first_input = None;
    let set = DisplaySet {
        fps: true,
        keys: true,
    };
    let result = Displays::start_with(set, |kind| match kind {
        Kind::Fps => {
            let (worker, input, _output) = waiting_child("blocked");
            first_input = Some(input);
            Ok(worker)
        }
        Kind::Actions => Err(FAILED),
    });
    assert_eq!(result.err(), Some(FAILED));
    assert!(first_input.unwrap().write_all(b"x").is_err());
}

#[test]
fn stalled_process_allows_polling_and_timely_sibling_delivery() {
    let mut stalled = connected_child("stall");
    let mut active = connected_child("echo");
    let mut budget = Budget::default();

    let started = Instant::now();
    stalled
        .submit(&mut budget, Duration::ZERO, CALL.value)
        .unwrap();
    assert_eq!(stalled.poll(&mut budget), Ok(None));
    assert!(started.elapsed() < LIMIT, "polled until the deadline");
    assert!(stalled.ticket.is_some());
    assert!(stalled.submit(&mut budget, Duration::ZERO, 500).is_err());

    active
        .submit(&mut budget, Duration::ZERO, CALL.value)
        .unwrap();
    assert_eq!(collect(|| active.poll(&mut budget)), Ok(CALL.value));
    assert!(active.ticket.is_none());
    assert_eq!(active.last.seq, CALL.seq);
    assert_eq!(active.poll(&mut budget), Ok(None));
    assert!(stalled.child.try_wait().unwrap().is_none());

    assert_eq!(collect(|| stalled.poll(&mut budget)), Err(FAILED));
    assert!(started.elapsed() >= LIMIT);
    assert!(stalled.pipe.is_none());
    assert!(stalled.ticket.is_none());
    assert!(active.finish().is_ok());

    // Both helpers exercise the FPS slot. The stalled call consumes 50,000
    // and the successful one seven. A busy submission consumes nothing.
    let balance = budget.reserve(0, Duration::ZERO).unwrap();
    assert!(budget.settle(balance, 50_000 - u64::from(REPLY.fuel)));
    for _ in 0..38 {
        assert!(budget.reserve(0, Duration::ZERO).is_some());
    }
    assert!(budget.reserve(0, Duration::ZERO).is_none());
}

#[test]
fn finish_closes_the_real_stdin_pipe_and_requires_a_successful_exit() {
    for (mode, expected, code) in [("ok", Ok(()), 0), ("error", Err(FAILED), 17)] {
        let (mut live, input, _output) = waiting_child(mode);
        live.pipe = Some(Channel::connect(input, io::empty()).unwrap());
        assert_eq!(live.finish(), expected);
        assert!(live.pipe.is_none());
        let status = live.child.try_wait().unwrap().expect("worker survived EOF");
        assert_eq!(status.code(), Some(code));
        assert_eq!(
            live.submit(&mut Budget::default(), Duration::ZERO, CALL.value),
            Err(FAILED)
        );
    }
}

#[test]
fn finish_times_out_and_reaps_a_blocked_child() {
    let (mut live, mut input, _output) = waiting_child("blocked");
    let started = Instant::now();
    assert_eq!(live.finish(), Err(FAILED));
    assert!(started.elapsed() >= Duration::from_millis(250));
    assert!(live.pipe.is_none());
    let status = live
        .child
        .try_wait()
        .unwrap()
        .expect("worker survived forced close");
    assert!(!status.success());
    assert!(input.write_all(b"x").is_err());
}

#[test]
fn drop_terminates_a_live_child_and_allows_fresh_activation() {
    if env::args_os()
        .nth(2)
        .is_some_and(|name| name == HELPER_TEST)
        && let Ok(mode) = env::var(HELPER)
    {
        // Only the explicitly selected child executes this branch. Success
        // requires actual EOF, not an arbitrary byte or another read error.
        io::stderr().write_all(b"!").unwrap();
        if matches!(mode.as_str(), "echo" | "echo-actions" | "stall") {
            let mut bytes = [0; SIZE];
            io::stdin().read_exact(&mut bytes).unwrap();
            let request = if mode == "echo-actions" {
                ACTION_CALL
            } else {
                CALL
            };
            assert_eq!(bytes, request.encode());
            if mode == "stall" {
                // Never answer in time, even if the request pipe closes.
                thread::sleep(Duration::from_secs(2));
            } else {
                let reply = Packet {
                    op: Op::Reply,
                    fuel: REPLY.fuel,
                    ..request
                };
                io::stderr().write_all(&reply.encode()).unwrap();
            }
        }
        assert_eq!(io::stdin().read(&mut [0]).unwrap(), 0);
        if mode == "error" {
            std::process::exit(17);
        }
        return;
    }
    let (live, mut input, _output) = waiting_child("blocked");
    drop(live);
    assert!(input.write_all(b"x").is_err());

    let generation = CALL.generation + 1;
    let reply = Packet {
        generation,
        ..REPLY
    };
    let mut fresh = Channel::connect(io::sink(), Cursor::new(reply.encode())).unwrap();
    let request = Packet { generation, ..CALL };
    fresh.send(request, Instant::now() + SETUP).unwrap();
    assert_eq!(collect(|| fresh.poll()), Ok(reply));
}
