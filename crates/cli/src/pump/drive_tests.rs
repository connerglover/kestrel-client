// SPDX-License-Identifier: GPL-3.0-only
//! Exercise the real coordinator, queues, worker channels and shutdown without a GPU.
use super::*;
use crate::{
    async_pipe::Channel,
    wire::{Op, Packet, SIZE},
};
use kestrel_runtime::Kind;
use std::{
    env,
    io::{self, Read, Write},
    process::{Child, ChildStderr, ChildStdin, Command, Stdio},
};

const HELPER: &str = "pump::drive_tests::transport_peer";
const MODE: &str = "KESTREL_TEST_PUMP_PEER";

// Test-harness stdout is reserved. Use stderr for the ready byte and reply.
#[test]
fn transport_peer() {
    if !env::args_os().nth(2).is_some_and(|arg| arg == HELPER) {
        return;
    }
    let Ok(mode) = env::var(MODE) else { return };
    // Keep even a regressed parent that never closes stdin from stranding a peer.
    thread::spawn(|| {
        thread::sleep(Duration::from_secs(8));
        std::process::exit(87);
    });
    let mut input = io::stdin().lock();
    let mut output = io::stderr().lock();
    output.write_all(b"!").unwrap();
    let mut bytes = [0; SIZE];
    input.read_exact(&mut bytes).unwrap();
    let request = Packet::decode(bytes).unwrap();
    assert_eq!((request.op, request.seq), (Op::Call, 1));
    let expected = if mode.starts_with("fps") {
        (Kind::Fps, 144)
    } else {
        (Kind::Actions, 9)
    };
    assert_eq!((request.kind, request.value), expected);
    let reply = Packet {
        op: Op::Reply,
        fuel: 3,
        ..request
    };
    if mode.ends_with("-malformed") {
        output.write_all(&[0; SIZE]).unwrap();
    } else if mode.ends_with("-stall") {
        // Keep the stream open with the last byte missing until termination.
        output.write_all(&reply.encode()[..SIZE - 1]).unwrap();
    } else {
        output.write_all(&reply.encode()).unwrap();
    }
    if mode.ends_with("-stuck") {
        // Ignore stdin closure. If the supervisor accidentally waits for our
        // natural successful exit, the test must fail rather than hang.
        thread::sleep(Duration::from_secs(3));
        return;
    }
    // A successful child exit proves that exactly one request preceded EOF.
    assert_eq!(input.read(&mut [0]).unwrap(), 0);
}

fn start_peer(mode: &str) -> (Child, ChildStdin, ChildStderr) {
    let mut command = Command::new(env::current_exe().unwrap());
    command
        .env_clear()
        .env(MODE, mode)
        .args(["--exact", HELPER])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000);
    }
    let mut child = command.spawn().unwrap();
    let input = child.stdin.take().unwrap();
    let mut output = child.stderr.take().unwrap();
    let (ready, rx) = mpsc::channel();
    thread::spawn(move || {
        let mut byte = [0];
        if output.read_exact(&mut byte).is_ok() && byte == *b"!" {
            let _ = ready.send(output);
        }
    });
    let output = rx.recv_timeout(Duration::from_secs(5)).unwrap();
    assert!(child.try_wait().unwrap().is_none());
    (child, input, output)
}

fn peer(mode: &str) -> (Child, Channel) {
    let (child, input, output) = start_peer(mode);
    (child, Channel::connect(input, output).unwrap())
}

fn single_reply_peer(mode: &str) -> (Child, Channel) {
    let (child, input, output) = start_peer(mode);
    // All modes report EOF immediately after one valid packet. The supervisor
    // must still verify the process, independently of the transport.
    (
        child,
        Channel::connect(input, output.take(SIZE as u64)).unwrap(),
    )
}

fn coordinator(displays: Displays) -> Pump {
    Pump::spawn(
        DisplaySet {
            fps: true,
            keys: true,
        },
        displays,
    )
    .unwrap()
}

// Bound the test itself if draining the coordinator ever starts waiting on
// a consumer, or a failed pipe stops waking the coordinator.
fn finish(pump: Pump) -> Result<()> {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let _ = tx.send(pump.finish());
    });
    rx.recv_timeout(Duration::from_secs(5))
        .expect("finish stalled")
}

fn expect_single_reply(pump: &mut Pump) {
    let mut action = None;
    let deadline = Instant::now() + Duration::from_secs(2);
    loop {
        assert!(Instant::now() < deadline, "missing single-worker reply");
        let rate = pump
            .poll(|frame, mask| {
                action = Some((frame, mask));
                true
            })
            .unwrap();
        if rate.is_some() || action.is_some() {
            assert_eq!(rate, pump.selected.fps.then_some(144));
            assert_eq!(action, pump.selected.keys.then_some((41, 9)));
            return;
        }
        thread::yield_now();
    }
}

#[test]
fn single_selected_worker_delivers_only_its_role_and_exits_cleanly() {
    for fps in [false, true] {
        let set = DisplaySet { fps, keys: !fps };
        let displays =
            Displays::test_selected(set.fps.then(|| peer("fps")), set.keys.then(|| peer("keys")));
        let mut pump = Pump::spawn(set, displays).unwrap();
        if fps {
            pump.fps(144).unwrap();
            assert_eq!(pump.actions(41, 9), Err(DISABLED));
        } else {
            pump.actions(41, 9).unwrap();
            assert_eq!(pump.fps(144), Err(DISABLED));
        }
        expect_single_reply(&mut pump);
        finish(pump).unwrap();
    }
}

// Neither transport releases its first bytes until both real peers have
// answered. The pumps still enforce their original enqueue and call deadlines.
struct PairedOutput {
    output: ChildStderr,
    ready: Option<(SyncSender<()>, Receiver<()>)>,
}

impl Read for PairedOutput {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = self.output.read(buf)?;
        if n != 0
            && let Some((sent, sibling)) = self.ready.take()
        {
            sent.send(()).map_err(io::Error::other)?;
            sibling.recv_timeout(MAX_AGE).map_err(io::Error::other)?;
        }
        Ok(n)
    }
}

fn independent_pump(mode: &str, sent: SyncSender<()>, sibling: Receiver<()>) -> Pump {
    let (child, input, output) = start_peer(mode);
    let paired = PairedOutput {
        output,
        ready: Some((sent, sibling)),
    };
    let peer = (child, Channel::connect(input, paired).unwrap());
    let fps = mode.starts_with("fps");
    let displays = if fps {
        Displays::test_selected(Some(peer), None)
    } else {
        Displays::test_selected(None, Some(peer))
    };
    Pump::spawn(DisplaySet { fps, keys: !fps }, displays).unwrap()
}

#[test]
fn independent_pumps_isolate_malformed_and_stalled_replies_in_both_directions() {
    for (rate, keys) in [
        ("fps-malformed", "keys"),
        ("fps", "keys-malformed"),
        ("fps-stall", "keys"),
        ("fps", "keys-stall"),
    ] {
        let (rate_tx, rate_rx) = mpsc::sync_channel(1);
        let (keys_tx, keys_rx) = mpsc::sync_channel(1);
        let mut fps = independent_pump(rate, rate_tx, keys_rx);
        let mut actions = independent_pump(keys, keys_tx, rate_rx);
        let started = Instant::now();
        fps.fps(144).unwrap();
        actions.actions(41, 9).unwrap();

        let (mut good, mut bad, mode) = if rate == "fps" {
            (fps, actions, keys)
        } else {
            (actions, fps, rate)
        };
        expect_single_reply(&mut good);
        loop {
            assert!(started.elapsed() < Duration::from_secs(2), "{mode}");
            match bad.poll(|_, _| panic!("invalid actions from {mode}")) {
                Ok(None) => thread::yield_now(),
                Err(FAILED | EXPIRED) => break,
                result => panic!("unexpected result from {mode}: {result:?}"),
            }
        }
        if mode.ends_with("-stall") {
            assert!(started.elapsed() >= MAX_AGE);
        }
        assert_eq!(finish(bad), Err("display worker unavailable"));
        assert_eq!(good.poll(|_, _| panic!("duplicate action")), Ok(None));
        finish(good).unwrap();
    }
}

#[test]
fn finish_drains_both_workers_with_no_reply_consumer() {
    let mut pump = coordinator(Displays::test_pair(peer("fps"), peer("keys")));
    pump.actions(41, 9).unwrap();
    pump.fps(144).unwrap();
    // Keep the receiver alive but leave both slots unread until after join.
    let replies = std::mem::replace(&mut pump.replies, mpsc::sync_channel(2).1);
    finish(pump).unwrap();
    let mut seen = (false, false);
    for reply in replies.try_iter() {
        match reply {
            Sample::Fps(144) if !seen.0 => seen.0 = true,
            Sample::Actions(41, 9) if !seen.1 => seen.1 = true,
            _ => panic!("unexpected or repeated queued reply"),
        }
    }
    assert_eq!(seen, (true, true));
    assert!(matches!(
        replies.try_recv(),
        Err(TryRecvError::Disconnected)
    ));
}

#[test]
fn reader_failure_before_child_exit_fails_finish() {
    struct Broken(ChildStderr, mpsc::Sender<()>);
    impl Read for Broken {
        fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
            // Observe a real response, then fail while the peer awaits EOF.
            self.0.read_exact(&mut [0])?;
            self.1.send(()).unwrap();
            Err(io::Error::other("private transport failure"))
        }
    }
    let (tx, rx) = mpsc::channel();
    let (child, input, output) = start_peer("keys");
    let broken = Channel::connect(input, Broken(output, tx)).unwrap();
    let mut pump = coordinator(Displays::test_pair(peer("fps"), (child, broken)));
    pump.actions(41, 9).unwrap();
    assert_eq!(finish(pump), Err("display worker unavailable"));
    rx.recv_timeout(Duration::from_secs(1)).unwrap();
}

#[test]
fn matching_replies_and_transport_eof_require_both_processes_to_exit() {
    use std::time::Instant;

    for (rate, keys, clean) in [
        ("fps", "keys", true),
        ("fps-stuck", "keys", false),
        ("fps", "keys-stuck", false),
    ] {
        let mut pump = coordinator(Displays::test_pair(
            single_reply_peer(rate),
            single_reply_peer(keys),
        ));
        pump.fps(144).unwrap();
        pump.actions(41, 9).unwrap();
        let deadline = Instant::now() + Duration::from_secs(2);
        let mut mask = None;
        let mut fps = None;
        while mask.is_none() || fps.is_none() {
            assert!(
                Instant::now() < deadline,
                "missing reply from {rate}/{keys}"
            );
            if let Some(n) = pump
                .poll(|frame, value| {
                    mask = Some((frame, value));
                    true
                })
                .unwrap()
            {
                fps = Some(n);
            }
            thread::yield_now();
        }
        assert_eq!((fps, mask), (Some(144), Some((41, 9))));
        let started = Instant::now();
        let result = finish(pump);
        if clean {
            result.unwrap();
        } else {
            assert!(result.is_err(), "stuck peer accepted for {rate}/{keys}");
            assert!(started.elapsed() >= Duration::from_millis(250));
        }
    }
}

#[test]
fn skipped_action_keeps_the_first_guest_sequence_for_the_next_epoch() {
    use kestrel_core::{
        activation::Scope,
        session::{Change, Session},
        signals::{Action, Delivery},
    };
    let mut session = Session::default();
    let scope = Scope {
        identity: 1,
        profile: 2,
        destination: 3,
        policy: 4,
    };
    let selected = DisplaySet {
        fps: false,
        keys: true,
    };
    let mut pump =
        Pump::spawn(selected, Displays::test_selected(None, Some(peer("keys")))).unwrap();
    for frame in [1, 2] {
        let epoch = session.begin(scope).unwrap();
        assert!(session.transition(epoch, Action::Forward, true));
        assert!(session.transition(epoch, Action::Right, true));
        let (mask, guard) = session.sample_guarded(epoch, frame).unwrap();
        // Force revocation to win before the I/O thread can claim the send.
        if frame == 1 {
            session.invalidate(Change::Transfer);
        }
        pump.actions_guarded(frame, mask, guard).unwrap();
        let mut result = None;
        let deadline = Instant::now() + Duration::from_secs(2);
        while result.is_none() {
            assert!(Instant::now() < deadline, "missing action outcome");
            pump.poll_guarded(|id, value, skipped| {
                assert_eq!((id, value, skipped), (frame, 9, frame == 1));
                result = Some(if skipped {
                    session.skipped(id, value)
                } else {
                    session.deliver(id, value)
                });
                true
            })
            .unwrap();
            thread::yield_now();
        }
        if frame == 1 {
            assert_eq!(result, Some(Delivery::Cancelled));
            assert_eq!(session.visible(), 0);
        } else {
            assert_eq!(result, Some(Delivery::Applied));
            assert_eq!(session.visible(), 9);
        }
    }
    // The concrete peer insists on exactly one call, sequence 1, then EOF.
    finish(pump).unwrap();
}
