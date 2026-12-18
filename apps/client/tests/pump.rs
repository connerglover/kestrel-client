//! Synthetic decrypted transport scripts. They do not open network connections.
#[path = "pump/settings.rs"]
mod settings;
#[path = "pump/settings_failure.rs"]
mod settings_failure;
#[path = "pump/sneak.rs"]
mod sneak;
#[path = "pump/sneak_io.rs"]
mod sneak_io;
#[path = "pump/sneak_order.rs"]
mod sneak_order;
#[path = "pump/spawn.rs"]
mod spawn;

use kestrel_client::{
    Error,
    controls::Key,
    play::{Event, Readiness},
    transport::{Input, Pump, Step},
};
use kestrel_protocol::admission::ExpectedProfile;
use kestrel_scene::session::{self, Scene};
use kestrel_studio::capture::{FORMAT, Offscreen};
use std::{
    cell::RefCell,
    collections::VecDeque,
    io::{self, ErrorKind, Read, Write},
    rc::Rc,
    time::{Duration, Instant},
};

const UUID: [u8; 16] = 0x00112233_4455_4677_8899_aabbccddeeff_u128.to_be_bytes();
const LOGIN: &[u8] = b"\x30\x02\x2400112233-4455-4677-8899-aabbccddeeff\x09Pump_Test";
const JOIN: &[u8] = b"\x0f\x01\0\0\0\x42\0\0\x01\x02\x04flat\0";
const SETTINGS: &[u8] = b"\x0b\x15\x05en_US\x06\x02\x00\x00";
const ECHO: &[u8] = b"\x03\0\xac\x02";
// Join assigns entity 66. A single signed, nonzero velocity axis is enough.
const IMPULSE: &[u8] = &[8, 0x12, 66, 0, 0, 0xff, 0xff, 0, 0];
const CORRECTION: [u8; 35] = {
    // Absolute (0.5, 1, 0.5), zero yaw and pitch.
    let mut frame = [0; 35];
    frame[0] = 34;
    frame[1] = 8;
    frame[2] = 0x3f;
    frame[3] = 0xe0;
    frame[10] = 0x3f;
    frame[11] = 0xf0;
    frame[18] = 0x3f;
    frame[19] = 0xe0;
    frame
};

#[derive(Default)]
struct Script {
    reads: VecDeque<io::Result<&'static [u8]>>,
    writes: VecDeque<io::Result<usize>>,
    flushes: VecDeque<io::Result<()>>,
    sent: Vec<u8>,
    flushed: usize,
}

#[derive(Clone)]
struct Stream(Rc<RefCell<Script>>);

impl Read for Stream {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let mut script = self.0.borrow_mut();
        let bytes = script
            .reads
            .pop_front()
            .expect("unexpected transport read")?;
        let count = bytes.len().min(buf.len());
        buf[..count].copy_from_slice(&bytes[..count]);
        if count < bytes.len() {
            script.reads.push_front(Ok(&bytes[count..]));
        }
        Ok(count)
    }
}

impl Write for Stream {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let mut script = self.0.borrow_mut();
        let count = script.writes.pop_front().expect("unexpected write")?;
        script.sent.extend_from_slice(&buf[..count]);
        Ok(count)
    }

    fn flush(&mut self) -> io::Result<()> {
        let mut script = self.0.borrow_mut();
        script.flushes.pop_front().expect("unexpected flush")?;
        script.flushed += 1;
        Ok(())
    }
}

fn admit(scene: &mut Scene, script: Script, now: Instant) -> (Pump<Stream>, Stream) {
    let stream = Stream(Rc::new(RefCell::new(script)));
    let profile = ExpectedProfile::new(UUID, "Pump_Test").unwrap();
    let pump = Pump::admit(scene, stream.clone(), profile, now).unwrap();
    (pump, stream)
}

fn next(pump: &mut Pump<Stream>, scene: &mut Scene, now: Instant) -> Event {
    for _ in 0..32 {
        match pump.poll(scene, now).unwrap() {
            Step::Event(event) => return event,
            Step::Progress | Step::Pending => {}
            Step::Eof => panic!("unexpected EOF"),
        }
    }
    panic!("no event after 32 polls");
}

fn expect_flush(
    pump: &mut Pump<Stream>,
    scene: &mut Scene,
    stream: &Stream,
    now: Instant,
    bytes: &[u8],
) {
    stream.0.borrow_mut().writes.push_back(Ok(bytes.len()));
    stream.0.borrow_mut().flushes.push_back(Ok(()));
    for _ in 0..2 {
        assert_eq!(pump.poll(scene, now), Ok(Step::Progress));
    }
    check_flushed(stream, bytes);
}

fn check_flushed(stream: &Stream, bytes: &[u8]) {
    let mut script = stream.0.borrow_mut();
    assert_eq!(std::mem::take(&mut script.sent), bytes);
    assert_eq!(std::mem::take(&mut script.flushed), 1);
}

fn expect_join(pump: &mut Pump<Stream>, scene: &mut Scene, stream: &Stream, now: Instant) {
    assert!(matches!(next(pump, scene, now), Event::Join(_)));
    let remaining = {
        let mut script = stream.0.borrow_mut();
        assert!(script.sent.is_empty());
        assert_eq!(script.flushed, 0);
        // Reserve the existing write and flush scripts for the next event.
        script.writes.push_front(Ok(SETTINGS.len()));
        script.flushes.push_front(Ok(()));
        script.reads.len()
    };
    assert_eq!(pump.poll(scene, now), Ok(Step::Progress));
    assert_eq!(stream.0.borrow().sent, SETTINGS);
    assert_eq!(pump.poll(scene, now), Ok(Step::Progress));
    check_flushed(stream, SETTINGS);
    assert_eq!(stream.0.borrow().reads.len(), remaining);
}

fn on_floor(scene: &mut Scene, now: Instant) -> (Pump<Stream>, Stream) {
    // One full skylit column with a stone floor cell below the player.
    let (mut pump, stream) = admit(
        scene,
        Script {
            reads: [
                Ok(LOGIN),
                Ok(JOIN),
                Ok(&[0x8d, 0x62, 0x26, 1, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 16]),
                Ok(&[0; 12_288 + 256 - 1]),
                Ok(&CORRECTION),
            ]
            .into(),
            ..Script::default()
        },
        now,
    );
    expect_join(&mut pump, scene, &stream, now);
    assert_eq!(next(&mut pump, scene, now), Event::Terrain);
    assert_eq!(next(&mut pump, scene, now), Event::Correction);
    let mut ack = CORRECTION;
    ack[1] = 6;
    expect_flush(&mut pump, scene, &stream, now, &ack);
    assert_eq!(pump.session(scene).unwrap().readiness(), Readiness::Ready);
    (pump, stream)
}

fn expect_idle(
    pump: &mut Pump<Stream>,
    scene: &mut Scene,
    stream: &Stream,
    now: Instant,
    expected: Step,
) {
    stream
        .0
        .borrow_mut()
        .reads
        .push_back(Err(ErrorKind::WouldBlock.into()));
    assert_eq!(pump.poll(scene, now), Ok(expected));
    assert!(stream.0.borrow().reads.is_empty());
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_pump_slot_and_motion_both_progress_when_every_poll_turn_is_a_tick_apart() {
    let gpu = Offscreen::rgba8(true).unwrap();
    let mut scene = Scene::new(gpu.device(), FORMAT, 32, [[0; 4]; 256]);
    let now = Instant::now();
    let (mut pump, stream) = on_floor(&mut scene, now);
    pump.input(&scene, Input::Focus(true)).unwrap();
    for tick in 1..=6 {
        let at = now + Duration::from_millis(50 * tick);
        let slot = tick as u8;
        pump.input(&scene, Input::SelectSlot(slot)).unwrap();
        expect_idle(&mut pump, &mut scene, &stream, at, Step::Progress);
        if tick % 2 == 0 {
            expect_flush(&mut pump, &mut scene, &stream, at, &[3, 9, 0, slot]);
        } else {
            expect_flush(&mut pump, &mut scene, &stream, at, &[2, 3, 1]);
        }
    }
    assert_eq!(pump.session(&scene).unwrap().selected_slot(), Some(6));
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_pump_slot_sends_only_focused_valid_changes_as_big_endian_shorts() {
    let gpu = Offscreen::rgba8(true).unwrap();
    let mut scene = Scene::new(gpu.device(), FORMAT, 32, [[0; 4]; 256]);
    let now = Instant::now();
    let (mut pump, stream) = on_floor(&mut scene, now);
    pump.input(&scene, Input::SelectSlot(4)).unwrap();
    pump.input(&scene, Input::Focus(true)).unwrap();
    expect_idle(&mut pump, &mut scene, &stream, now, Step::Pending);
    for invalid in [9, u8::MAX] {
        pump.input(&scene, Input::SelectSlot(invalid)).unwrap();
        expect_idle(&mut pump, &mut scene, &stream, now, Step::Pending);
    }
    assert_eq!(pump.session(&scene).unwrap().selected_slot(), None);

    // A fragmented server selection wins the race with an unsampled request
    // for the same slot. Never echo it or send ahead of the final byte.
    pump.input(&scene, Input::SelectSlot(4)).unwrap();
    stream.0.borrow_mut().reads.push_back(Ok(&[2, 0x09]));
    assert_eq!(pump.poll(&mut scene, now), Ok(Step::Progress));
    expect_idle(&mut pump, &mut scene, &stream, now, Step::Pending);
    assert_eq!(pump.session(&scene).unwrap().selected_slot(), None);
    stream.0.borrow_mut().reads.push_back(Ok(&[4]));
    assert_eq!(next(&mut pump, &mut scene, now), Event::HeldItem);
    assert_eq!(pump.session(&scene).unwrap().selected_slot(), Some(4));
    expect_idle(&mut pump, &mut scene, &stream, now, Step::Pending);

    for slot in [8, 0] {
        pump.input(&scene, Input::SelectSlot(slot)).unwrap();
        expect_idle(&mut pump, &mut scene, &stream, now, Step::Progress);
        expect_flush(&mut pump, &mut scene, &stream, now, &[3, 0x09, 0, slot]);
        assert_eq!(pump.session(&scene).unwrap().selected_slot(), Some(slot));
        pump.input(&scene, Input::SelectSlot(slot)).unwrap();
        expect_idle(&mut pump, &mut scene, &stream, now, Step::Pending);
    }
    // A duplicate must not simply be deferred until movement is sampled.
    let tick = now + Duration::from_millis(50);
    expect_idle(&mut pump, &mut scene, &stream, tick, Step::Progress);
    expect_flush(&mut pump, &mut scene, &stream, tick, &[2, 3, 1]);
    assert_eq!(pump.session(&scene).unwrap().selected_slot(), Some(0));
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_pump_slot_scroll_wraps_from_known_or_requested_slots_only() {
    let gpu = Offscreen::rgba8(true).unwrap();
    let mut scene = Scene::new(gpu.device(), FORMAT, 32, [[0; 4]; 256]);
    let now = Instant::now();
    let (mut pump, stream) = on_floor(&mut scene, now);
    pump.input(&scene, Input::Focus(true)).unwrap();
    pump.input(&scene, Input::ScrollSlot(1)).unwrap();
    expect_idle(&mut pump, &mut scene, &stream, now, Step::Pending);
    assert_eq!(pump.session(&scene).unwrap().selected_slot(), None);

    // A number key gives the wheel a base before the first server selection.
    pump.input(&scene, Input::SelectSlot(7)).unwrap();
    for delta in [1, 1, 0] {
        pump.input(&scene, Input::ScrollSlot(delta)).unwrap();
    }
    expect_idle(&mut pump, &mut scene, &stream, now, Step::Progress);
    expect_flush(&mut pump, &mut scene, &stream, now, &[3, 9, 0, 0]);
    for (delta, slot) in [(-1, 8), (i8::MAX, 0), (i8::MIN, 7), (11, 0)] {
        pump.input(&scene, Input::ScrollSlot(delta)).unwrap();
        expect_idle(&mut pump, &mut scene, &stream, now, Step::Progress);
        expect_flush(&mut pump, &mut scene, &stream, now, &[3, 9, 0, slot]);
        assert_eq!(pump.session(&scene).unwrap().selected_slot(), Some(slot));
    }
    for delta in [0, -9, 18] {
        pump.input(&scene, Input::ScrollSlot(delta)).unwrap();
        expect_idle(&mut pump, &mut scene, &stream, now, Step::Pending);
    }
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_pump_slot_scroll_reverses_blocked_writes_and_queues_after_a_prefix() {
    let gpu = Offscreen::rgba8(true).unwrap();
    let mut scene = Scene::new(gpu.device(), FORMAT, 32, [[0; 4]; 256]);
    let now = Instant::now();
    let (mut pump, stream) = on_floor(&mut scene, now);
    pump.input(&scene, Input::Focus(true)).unwrap();
    stream.0.borrow_mut().reads.push_back(Ok(&[2, 9, 0]));
    assert_eq!(next(&mut pump, &mut scene, now), Event::HeldItem);

    pump.input(&scene, Input::ScrollSlot(-1)).unwrap();
    expect_idle(&mut pump, &mut scene, &stream, now, Step::Progress);
    stream
        .0
        .borrow_mut()
        .writes
        .push_back(Err(ErrorKind::WouldBlock.into()));
    assert_eq!(pump.poll(&mut scene, now), Ok(Step::Pending));
    pump.input(&scene, Input::ScrollSlot(1)).unwrap();
    expect_idle(&mut pump, &mut scene, &stream, now, Step::Pending);
    assert!(stream.0.borrow().sent.is_empty());

    pump.input(&scene, Input::ScrollSlot(-1)).unwrap();
    expect_idle(&mut pump, &mut scene, &stream, now, Step::Progress);
    stream.0.borrow_mut().writes.extend([Ok(2), Ok(2)]);
    stream
        .0
        .borrow_mut()
        .flushes
        .extend([Err(ErrorKind::WouldBlock.into()), Ok(())]);
    assert_eq!(pump.poll(&mut scene, now), Ok(Step::Progress));
    assert_eq!(stream.0.borrow().sent, [3, 9]);
    // Return to zero from the in-flight eight, then advance from the queued
    // target twice while the original frame is still awaiting its flush.
    pump.input(&scene, Input::ScrollSlot(1)).unwrap();
    assert_eq!(pump.poll(&mut scene, now), Ok(Step::Progress));
    assert_eq!(pump.poll(&mut scene, now), Ok(Step::Pending));
    assert_eq!(pump.session(&scene).unwrap().selected_slot(), Some(0));
    pump.input(&scene, Input::ScrollSlot(1)).unwrap();
    pump.input(&scene, Input::ScrollSlot(2)).unwrap();
    assert_eq!(pump.poll(&mut scene, now), Ok(Step::Progress));
    check_flushed(&stream, &[3, 9, 0, 8]);
    assert_eq!(pump.session(&scene).unwrap().selected_slot(), Some(8));
    expect_idle(&mut pump, &mut scene, &stream, now, Step::Progress);
    expect_flush(&mut pump, &mut scene, &stream, now, &[3, 9, 0, 3]);
    assert_eq!(pump.session(&scene).unwrap().selected_slot(), Some(3));
    expect_idle(&mut pump, &mut scene, &stream, now, Step::Pending);
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_pump_slot_scroll_respects_focus_server_override_and_scene_replacement() {
    let gpu = Offscreen::rgba8(true).unwrap();
    let mut scene = Scene::new(gpu.device(), FORMAT, 32, [[0; 4]; 256]);
    let now = Instant::now();
    let (mut pump, stream) = on_floor(&mut scene, now);
    pump.input(&scene, Input::Focus(true)).unwrap();
    stream.0.borrow_mut().reads.push_back(Ok(&[2, 9, 3]));
    assert_eq!(next(&mut pump, &mut scene, now), Event::HeldItem);
    pump.input(&scene, Input::ScrollSlot(1)).unwrap();
    pump.input(&scene, Input::Focus(false)).unwrap();
    pump.input(&scene, Input::ScrollSlot(1)).unwrap();
    pump.input(&scene, Input::Focus(true)).unwrap();
    expect_idle(&mut pump, &mut scene, &stream, now, Step::Pending);

    pump.input(&scene, Input::ScrollSlot(1)).unwrap();
    stream.0.borrow_mut().reads.push_back(Ok(&[2, 9, 6]));
    assert_eq!(next(&mut pump, &mut scene, now), Event::HeldItem);
    expect_idle(&mut pump, &mut scene, &stream, now, Step::Pending);
    pump.input(&scene, Input::ScrollSlot(-1)).unwrap();
    expect_idle(&mut pump, &mut scene, &stream, now, Step::Progress);
    expect_flush(&mut pump, &mut scene, &stream, now, &[3, 9, 0, 5]);

    pump.input(&scene, Input::ScrollSlot(1)).unwrap();
    expect_idle(&mut pump, &mut scene, &stream, now, Step::Progress);
    let replacement = scene.reset();
    assert_eq!(
        pump.input(&scene, Input::ScrollSlot(1)),
        Err(Error::Presentation(session::Error::WrongSession))
    );
    assert_eq!(
        pump.poll(&mut scene, now),
        Err(Error::Presentation(session::Error::WrongSession))
    );
    assert!(scene.is_current(&replacement));
    assert!(stream.0.borrow().sent.is_empty());
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_pump_slot_focus_loss_discards_requests_until_the_first_byte() {
    let gpu = Offscreen::rgba8(true).unwrap();
    let mut scene = Scene::new(gpu.device(), FORMAT, 32, [[0; 4]; 256]);
    let now = Instant::now();
    let (mut pump, stream) = on_floor(&mut scene, now);
    pump.input(&scene, Input::Focus(true)).unwrap();
    for blocked in [false, true] {
        pump.input(&scene, Input::SelectSlot(5)).unwrap();
        if blocked {
            expect_idle(&mut pump, &mut scene, &stream, now, Step::Progress);
            stream
                .0
                .borrow_mut()
                .writes
                .push_back(Err(ErrorKind::WouldBlock.into()));
            assert_eq!(pump.poll(&mut scene, now), Ok(Step::Pending));
        }
        pump.input(&scene, Input::Focus(false)).unwrap();
        pump.input(&scene, Input::Focus(true)).unwrap();
        expect_idle(&mut pump, &mut scene, &stream, now, Step::Pending);
        assert_eq!(pump.session(&scene).unwrap().selected_slot(), None);
        assert!(stream.0.borrow().sent.is_empty());
    }
    pump.input(&scene, Input::SelectSlot(5)).unwrap();
    expect_idle(&mut pump, &mut scene, &stream, now, Step::Progress);
    expect_flush(&mut pump, &mut scene, &stream, now, &[3, 0x09, 0, 5]);
    assert_eq!(pump.session(&scene).unwrap().selected_slot(), Some(5));
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_pump_slot_partial_write_survives_focus_loss_and_commits_only_after_flush() {
    let gpu = Offscreen::rgba8(true).unwrap();
    let mut scene = Scene::new(gpu.device(), FORMAT, 32, [[0; 4]; 256]);
    let now = Instant::now();
    let frame = [3, 0x09, 0, 7];
    for split in 1..frame.len() {
        let (mut pump, stream) = on_floor(&mut scene, now);
        pump.input(&scene, Input::Focus(true)).unwrap();
        pump.input(&scene, Input::SelectSlot(7)).unwrap();
        expect_idle(&mut pump, &mut scene, &stream, now, Step::Progress);
        {
            let mut script = stream.0.borrow_mut();
            script.reads.push_back(Ok(ECHO));
            script.writes.extend([
                Ok(split),
                Err(ErrorKind::Interrupted.into()),
                Ok(frame.len() - split),
            ]);
            script
                .flushes
                .extend([Err(ErrorKind::WouldBlock.into()), Ok(())]);
        }
        assert_eq!(pump.poll(&mut scene, now), Ok(Step::Progress));
        assert_eq!(stream.0.borrow().sent, frame[..split]);
        // A later selection must neither replace the prefix nor survive blur.
        pump.input(&scene, Input::SelectSlot(2)).unwrap();
        pump.input(&scene, Input::Focus(false)).unwrap();
        for step in [Step::Pending, Step::Progress, Step::Pending] {
            assert_eq!(pump.poll(&mut scene, now), Ok(step));
            assert_eq!(pump.session(&scene).unwrap().selected_slot(), None);
        }
        assert_eq!(stream.0.borrow().sent, frame);
        assert_eq!(pump.poll(&mut scene, now), Ok(Step::Progress));
        assert_eq!(pump.session(&scene).unwrap().selected_slot(), Some(7));
        check_flushed(&stream, &frame);
        assert_eq!(next(&mut pump, &mut scene, now), Event::KeepAlive(300));
        expect_flush(&mut pump, &mut scene, &stream, now, ECHO);
        pump.input(&scene, Input::Focus(true)).unwrap();
        expect_idle(&mut pump, &mut scene, &stream, now, Step::Pending);
    }
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_pump_slot_reverting_before_or_after_the_first_byte() {
    let gpu = Offscreen::rgba8(true).unwrap();
    let mut scene = Scene::new(gpu.device(), FORMAT, 32, [[0; 4]; 256]);
    let now = Instant::now();
    let (mut pump, stream) = on_floor(&mut scene, now);
    pump.input(&scene, Input::Focus(true)).unwrap();
    stream.0.borrow_mut().reads.push_back(Ok(&[2, 0x09, 0]));
    assert_eq!(next(&mut pump, &mut scene, now), Event::HeldItem);
    assert_eq!(pump.session(&scene).unwrap().selected_slot(), Some(0));

    for prefix in [Err(ErrorKind::WouldBlock.into()), Ok(1)] {
        let started = prefix.is_ok();
        pump.input(&scene, Input::SelectSlot(4)).unwrap();
        expect_idle(&mut pump, &mut scene, &stream, now, Step::Progress);
        stream.0.borrow_mut().writes.push_back(prefix);
        let step = if started {
            Step::Progress
        } else {
            Step::Pending
        };
        assert_eq!(pump.poll(&mut scene, now), Ok(step));
        pump.input(&scene, Input::SelectSlot(0)).unwrap();
        assert_eq!(pump.session(&scene).unwrap().selected_slot(), Some(0));
        if started {
            // The queued return to zero is relative to the in-flight four.
            assert_eq!(stream.0.borrow().sent, [3]);
            stream.0.borrow_mut().writes.push_back(Ok(3));
            stream.0.borrow_mut().flushes.push_back(Ok(()));
            assert_eq!(pump.poll(&mut scene, now), Ok(Step::Progress));
            assert_eq!(pump.session(&scene).unwrap().selected_slot(), Some(0));
            assert_eq!(pump.poll(&mut scene, now), Ok(Step::Progress));
            assert_eq!(pump.session(&scene).unwrap().selected_slot(), Some(4));
            check_flushed(&stream, &[3, 9, 0, 4]);
            expect_idle(&mut pump, &mut scene, &stream, now, Step::Progress);
            expect_flush(&mut pump, &mut scene, &stream, now, &[3, 9, 0, 0]);
        }
        expect_idle(&mut pump, &mut scene, &stream, now, Step::Pending);
        assert!(stream.0.borrow().sent.is_empty());
        assert_eq!(pump.session(&scene).unwrap().selected_slot(), Some(0));
    }
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_pump_slot_retarget_preserves_the_original_write_deadline() {
    let gpu = Offscreen::rgba8(true).unwrap();
    let mut scene = Scene::new(gpu.device(), FORMAT, 32, [[0; 4]; 256]);
    let now = Instant::now();
    let (mut pump, stream) = on_floor(&mut scene, now);
    let epoch = scene.epoch();
    pump.input(&scene, Input::Focus(true)).unwrap();
    // First prove a replacement actually changes the untouched frame.
    pump.input(&scene, Input::SelectSlot(4)).unwrap();
    expect_idle(&mut pump, &mut scene, &stream, now, Step::Progress);
    pump.input(&scene, Input::SelectSlot(2)).unwrap();
    expect_flush(&mut pump, &mut scene, &stream, now, &[3, 9, 0, 2]);
    assert_eq!(pump.session(&scene).unwrap().selected_slot(), Some(2));

    pump.input(&scene, Input::SelectSlot(4)).unwrap();
    expect_idle(&mut pump, &mut scene, &stream, now, Step::Progress);
    stream.0.borrow_mut().writes.extend([
        Err(ErrorKind::WouldBlock.into()),
        Err(ErrorKind::WouldBlock.into()),
        Ok(4),
    ]);
    let last = now + Duration::from_millis(4999);
    assert_eq!(pump.poll(&mut scene, last), Ok(Step::Pending));
    pump.input(&scene, Input::SelectSlot(6)).unwrap();
    // A stalled selection must check inbound changes before retrying.
    expect_idle(&mut pump, &mut scene, &stream, last, Step::Progress);
    assert_eq!(pump.poll(&mut scene, last), Ok(Step::Pending));
    let deadline = now + Duration::from_secs(5);
    assert_eq!(pump.poll(&mut scene, deadline), Err(Error::Timeout));
    assert!(stream.0.borrow().sent.is_empty());
    assert!(!scene.is_current(&epoch));
    assert_eq!(pump.poll(&mut scene, deadline), Err(Error::Closed));
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_pump_slot_server_override_while_first_write_is_blocked() {
    let gpu = Offscreen::rgba8(true).unwrap();
    let mut scene = Scene::new(gpu.device(), FORMAT, 32, [[0; 4]; 256]);
    let now = Instant::now();
    let (mut pump, stream) = on_floor(&mut scene, now);
    pump.input(&scene, Input::Focus(true)).unwrap();
    pump.input(&scene, Input::SelectSlot(4)).unwrap();
    expect_idle(&mut pump, &mut scene, &stream, now, Step::Progress);
    stream
        .0
        .borrow_mut()
        .writes
        .push_back(Err(ErrorKind::WouldBlock.into()));
    assert_eq!(pump.poll(&mut scene, now), Ok(Step::Pending));

    // Both directions are ready on retry. No prefix was accepted, so a
    // fragmented server override must take precedence over the stale choice.
    {
        let mut script = stream.0.borrow_mut();
        script.reads.push_back(Ok(&[2, 9]));
        script.reads.push_back(Ok(&[2]));
        script.writes.push_back(Ok(4));
        script.flushes.push_back(Ok(()));
    }
    assert_eq!(next(&mut pump, &mut scene, now), Event::HeldItem);
    assert!(stream.0.borrow().sent.is_empty());
    assert_eq!(pump.session(&scene).unwrap().selected_slot(), Some(2));
    expect_idle(&mut pump, &mut scene, &stream, now, Step::Pending);
    assert!(stream.0.borrow().sent.is_empty());
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_pump_slot_server_reassertion_after_event_budget_supersedes_pending_input() {
    // One read. Sixteen time updates exhaust the event budget before a
    // server reassertion of the existing slot. No selection may overtake it.
    const BURST: &[u8] = &{
        // Each 0x03 payload contains two zero-valued 64-bit times.
        let mut frames = [0; 16 * 18 + 3];
        let mut i = 0;
        while i < 16 * 18 {
            frames[i] = 17;
            frames[i + 1] = 3;
            i += 18;
        }
        frames[i] = 2;
        frames[i + 1] = 0x09;
        frames
    };
    let gpu = Offscreen::rgba8(true).unwrap();
    let mut scene = Scene::new(gpu.device(), FORMAT, 32, [[0; 4]; 256]);
    let now = Instant::now();
    let (mut pump, stream) = on_floor(&mut scene, now);
    pump.input(&scene, Input::Focus(true)).unwrap();
    pump.input(&scene, Input::SelectSlot(0)).unwrap();
    expect_idle(&mut pump, &mut scene, &stream, now, Step::Progress);
    expect_flush(&mut pump, &mut scene, &stream, now, &[3, 9, 0, 0]);
    pump.input(&scene, Input::SelectSlot(4)).unwrap();
    stream.0.borrow_mut().reads.push_back(Ok(BURST));
    for _ in 0..16 {
        assert_eq!(next(&mut pump, &mut scene, now), Event::Time);
    }
    assert_eq!(next(&mut pump, &mut scene, now), Event::HeldItem);
    expect_idle(&mut pump, &mut scene, &stream, now, Step::Pending);
    assert_eq!(pump.session(&scene).unwrap().selected_slot(), Some(0));
    assert!(stream.0.borrow().sent.is_empty());
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_pump_local_impulse_clears_controls_and_requires_fresh_input_after_correction() {
    let gpu = Offscreen::rgba8(true).unwrap();
    let mut scene = Scene::new(gpu.device(), FORMAT, 32, [[0; 4]; 256]);
    let start = Instant::now();
    let (mut pump, stream) = on_floor(&mut scene, start);
    let initial = pump.display_pose(&scene).unwrap().unwrap();
    pump.input(&scene, Input::Focus(true)).unwrap();
    pump.input(&scene, Input::Key(Key::Forward, true)).unwrap();
    pump.input(&scene, Input::Look(20., -5.)).unwrap();
    assert_eq!(pump.display_pose(&scene).unwrap().unwrap().yaw, 20.);
    stream.0.borrow_mut().reads.push_back(Ok(IMPULSE));
    assert_eq!(next(&mut pump, &mut scene, start), Event::Impulse);
    assert_eq!(pump.display_pose(&scene), Ok(Some(initial)));
    pump.input(&scene, Input::Key(Key::Right, true)).unwrap();
    pump.input(&scene, Input::Look(-10., 3.)).unwrap();
    assert_eq!(pump.display_pose(&scene), Ok(Some(initial)));

    let idle = || {
        stream
            .0
            .borrow_mut()
            .reads
            .push_back(Err(ErrorKind::WouldBlock.into()))
    };
    let later = start + Duration::from_secs(2);
    stream.0.borrow_mut().reads.push_back(Ok(ECHO));
    assert_eq!(next(&mut pump, &mut scene, later), Event::KeepAlive(300));
    expect_flush(&mut pump, &mut scene, &stream, later, ECHO);
    idle();
    assert_eq!(pump.poll(&mut scene, later), Ok(Step::Pending));
    assert_eq!(
        pump.session(&scene).unwrap().readiness(),
        Readiness::WaitingCorrection
    );

    stream.0.borrow_mut().reads.push_back(Ok(&CORRECTION));
    assert_eq!(next(&mut pump, &mut scene, later), Event::Correction);
    let mut ack = CORRECTION;
    ack[1] = 6;
    expect_flush(&mut pump, &mut scene, &stream, later, &ack);
    assert_eq!(pump.session(&scene).unwrap().readiness(), Readiness::Ready);
    let tick = Duration::from_millis(50);
    idle();
    assert_eq!(pump.poll(&mut scene, later + tick), Ok(Step::Progress));
    expect_flush(&mut pump, &mut scene, &stream, later + tick, &[2, 3, 1]);
    assert_eq!(pump.display_pose(&scene), Ok(Some(initial)));

    pump.input(&scene, Input::Key(Key::Forward, true)).unwrap();
    idle();
    let moved = later + tick * 2;
    assert_eq!(pump.poll(&mut scene, moved), Ok(Step::Progress));
    let mut step = vec![26, 4];
    for value in [0.5_f64, 1., 0.6] {
        step.extend(value.to_be_bytes());
    }
    step.push(1);
    expect_flush(&mut pump, &mut scene, &stream, moved, &step);
    assert_eq!(
        pump.session(&scene).unwrap().pose().unwrap().feet,
        [0.5, 1., 0.6]
    );
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_pump_impulses_and_keepalives_cannot_extend_the_correction_deadline() {
    let gpu = Offscreen::rgba8(true).unwrap();
    let mut scene = Scene::new(gpu.device(), FORMAT, 32, [[0; 4]; 256]);
    let start = Instant::now();
    let (mut pump, stream) = on_floor(&mut scene, start);
    let epoch = scene.epoch();
    let first = start + Duration::from_secs(3);
    for now in [first, first + Duration::from_secs(29)] {
        stream.0.borrow_mut().reads.extend([Ok(IMPULSE), Ok(ECHO)]);
        assert_eq!(next(&mut pump, &mut scene, now), Event::Impulse);
        assert_eq!(next(&mut pump, &mut scene, now), Event::KeepAlive(300));
        expect_flush(&mut pump, &mut scene, &stream, now, ECHO);
    }
    let deadline = first + Duration::from_secs(30);
    stream.0.borrow_mut().reads.push_back(Ok(&CORRECTION));
    assert_eq!(pump.poll(&mut scene, deadline), Err(Error::Timeout));
    assert!(!scene.is_current(&epoch));
    assert_eq!(pump.poll(&mut scene, deadline), Err(Error::Closed));
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_pump_only_a_real_dismount_starts_the_post_ride_correction_deadline() {
    const MOUNT: &[u8] = &[10, 0x1b, 0, 0, 0, 66, 0, 0, 0, 7, 0];
    const DETACH: &[u8] = &[10, 0x1b, 0, 0, 0, 66, 255, 255, 255, 255, 0];
    let gpu = Offscreen::rgba8(true).unwrap();
    let mut scene = Scene::new(gpu.device(), FORMAT, 32, [[0; 4]; 256]);
    let start = Instant::now();
    let (mut pump, stream) = on_floor(&mut scene, start);
    let epoch = scene.epoch();
    let at = |seconds| start + Duration::from_secs(seconds);

    // Mounting supersedes an existing impulse deadline. A new impulse
    // during the ride must not start another one.
    for (seconds, frame, event) in [
        (0, IMPULSE, Event::Impulse),
        (1, MOUNT, Event::Riding),
        (2, IMPULSE, Event::Impulse),
    ] {
        stream.0.borrow_mut().reads.push_back(Ok(frame));
        assert_eq!(next(&mut pump, &mut scene, at(seconds)), event);
    }
    for now in [at(20), at(40)] {
        stream.0.borrow_mut().reads.push_back(Ok(ECHO));
        assert_eq!(next(&mut pump, &mut scene, now), Event::KeepAlive(300));
        expect_flush(&mut pump, &mut scene, &stream, now, ECHO);
    }

    let dismount = at(42);
    stream.0.borrow_mut().reads.push_back(Ok(DETACH));
    assert_eq!(next(&mut pump, &mut scene, dismount), Event::Riding);
    assert_eq!(
        pump.session(&scene).unwrap().readiness(),
        Readiness::WaitingCorrection
    );
    // The duplicate refreshes inbound activity just before expiry, so
    // only the correction deadline can close this otherwise live stream.
    let deadline = dismount + Duration::from_secs(30);
    let last = deadline - Duration::from_millis(1);
    stream.0.borrow_mut().reads.push_back(Ok(DETACH));
    assert_eq!(next(&mut pump, &mut scene, last), Event::Unsupported(0x1b));
    stream.0.borrow_mut().reads.push_back(Ok(&CORRECTION));
    assert_eq!(pump.poll(&mut scene, deadline), Err(Error::Timeout));
    assert!(!scene.is_current(&epoch));
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_pump_resumes_a_partial_pack_decline_before_a_buffered_keepalive() {
    // Offer and keepalive arrive in the same read.
    const OFFER_AND_ECHO: &[u8] = b"\x42\x48\x17https://a.invalid/p.zip\
        \x280123456789abcdef0123456789abcdef01234567\x03\0\xac\x02";
    const DECLINE: &[u8] = b"\x2b\x19\x280123456789abcdef0123456789abcdef01234567\x01";
    let gpu = Offscreen::rgba8(true).unwrap();
    let mut scene = Scene::new(gpu.device(), FORMAT, 32, [[0; 4]; 256]);
    let now = Instant::now();
    for split in 1..DECLINE.len() {
        let (mut pump, stream) = admit(
            &mut scene,
            Script {
                reads: [Ok(LOGIN), Ok(JOIN), Ok(OFFER_AND_ECHO)].into(),
                writes: [
                    Ok(split),
                    Err(ErrorKind::WouldBlock.into()),
                    Ok(DECLINE.len() - split),
                ]
                .into(),
                flushes: [Err(ErrorKind::WouldBlock.into()), Ok(())].into(),
                ..Script::default()
            },
            now,
        );
        expect_join(&mut pump, &mut scene, &stream, now);
        assert_eq!(next(&mut pump, &mut scene, now), Event::PackDeclined);
        assert_eq!(pump.poll(&mut scene, now), Ok(Step::Progress));
        assert_eq!(pump.poll(&mut scene, now), Ok(Step::Pending));
        assert_eq!(stream.0.borrow().sent, DECLINE[..split]);
        assert_eq!(pump.poll(&mut scene, now), Ok(Step::Progress));
        assert_eq!(pump.poll(&mut scene, now), Ok(Step::Pending));
        assert_eq!(stream.0.borrow().sent, DECLINE);
        assert_eq!(stream.0.borrow().flushed, 0);
        assert_eq!(pump.poll(&mut scene, now), Ok(Step::Progress));
        check_flushed(&stream, DECLINE);
        assert_eq!(next(&mut pump, &mut scene, now), Event::KeepAlive(300));
        expect_flush(&mut pump, &mut scene, &stream, now, ECHO);
        expect_idle(&mut pump, &mut scene, &stream, now, Step::Pending);
    }
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_pump_retries_echo_before_next_event_and_resets_on_disconnect() {
    let gpu = Offscreen::rgba8(true).unwrap();
    let mut scene = Scene::new(gpu.device(), FORMAT, 32, [[0; 4]; 256]);
    let before_admission = scene.epoch();
    let now = Instant::now();
    let (mut pump, stream) = admit(
        &mut scene,
        Script {
            reads: [
                Ok(LOGIN),
                Ok(JOIN),
                Ok(&ECHO[..2]),
                Err(ErrorKind::Interrupted.into()),
                Err(ErrorKind::WouldBlock.into()),
                // The rest of keepalive, then difficulty and disconnect. Correct
                // ordering must hold even if no further read is needed.
                Ok(b"\xac\x02\x02\x41\x01\x04\x40\x02{}".as_slice()),
            ]
            .into(),
            writes: [
                Ok(1),
                Err(ErrorKind::WouldBlock.into()),
                Err(ErrorKind::Interrupted.into()),
                Ok(3),
            ]
            .into(),
            flushes: [
                Err(ErrorKind::WouldBlock.into()),
                Err(ErrorKind::Interrupted.into()),
                Ok(()),
            ]
            .into(),
            ..Script::default()
        },
        now,
    );
    assert!(!scene.is_current(&before_admission));
    expect_join(&mut pump, &mut scene, &stream, now);
    let active = scene.epoch();
    assert_eq!(next(&mut pump, &mut scene, now), Event::KeepAlive(300));
    assert_eq!(next(&mut pump, &mut scene, now), Event::Unsupported(0x41));
    {
        let script = stream.0.borrow();
        assert_eq!(script.sent, ECHO);
        assert_eq!(script.flushed, 1);
        assert!(script.reads.is_empty());
        assert!(script.writes.is_empty());
        assert!(script.flushes.is_empty());
    }
    assert!(scene.is_current(&active));
    assert_eq!(next(&mut pump, &mut scene, now), Event::Disconnect);
    assert!(!scene.is_current(&active));
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_pump_does_not_resume_a_partial_reply_after_scene_replacement() {
    let gpu = Offscreen::rgba8(true).unwrap();
    let mut scene = Scene::new(gpu.device(), FORMAT, 32, [[0; 4]; 256]);
    let now = Instant::now();
    let (mut pump, stream) = admit(
        &mut scene,
        Script {
            reads: [Ok(LOGIN), Ok(JOIN), Ok(ECHO)].into(),
            writes: [Ok(1), Err(ErrorKind::WouldBlock.into())].into(),
            ..Script::default()
        },
        now,
    );
    expect_join(&mut pump, &mut scene, &stream, now);
    assert_eq!(next(&mut pump, &mut scene, now), Event::KeepAlive(300));
    for _ in 0..2 {
        if stream.0.borrow().sent == ECHO[..1] {
            break;
        }
        assert!(matches!(
            pump.poll(&mut scene, now).unwrap(),
            Step::Progress | Step::Pending
        ));
    }
    assert_eq!(stream.0.borrow().sent, ECHO[..1]);
    let replacement = scene.reset();
    assert!(matches!(
        pump.poll(&mut scene, now),
        Err(Error::Presentation(session::Error::WrongSession))
    ));
    assert!(scene.is_current(&replacement));
    assert_eq!(stream.0.borrow().sent, ECHO[..1]);
    assert_eq!(stream.0.borrow().flushed, 0);
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_pump_distinguishes_partial_frame_from_boundary_eof() {
    let gpu = Offscreen::rgba8(true).unwrap();
    let mut scene = Scene::new(gpu.device(), FORMAT, 32, [[0; 4]; 256]);
    let now = Instant::now();
    for partial in [&ECHO[..1], &ECHO[..3]] {
        let (mut pump, stream) = admit(
            &mut scene,
            Script {
                reads: [Ok(LOGIN), Ok(JOIN), Ok(partial), Ok(&[][..])].into(),
                ..Script::default()
            },
            now,
        );
        expect_join(&mut pump, &mut scene, &stream, now);
        let epoch = scene.epoch();
        assert_eq!(pump.poll(&mut scene, now), Ok(Step::Progress));
        assert_eq!(
            pump.poll(&mut scene, now),
            Err(Error::Wire(kestrel_protocol::Error::Io(
                ErrorKind::UnexpectedEof
            )))
        );
        assert!(!scene.is_current(&epoch));
        assert_eq!(pump.poll(&mut scene, now), Err(Error::Closed));
    }
    let (mut pump, stream) = admit(
        &mut scene,
        Script {
            reads: [Ok(LOGIN), Ok(JOIN), Ok(&[][..])].into(),
            ..Script::default()
        },
        now,
    );
    expect_join(&mut pump, &mut scene, &stream, now);
    let epoch = scene.epoch();
    assert_eq!(pump.poll(&mut scene, now), Ok(Step::Eof));
    assert!(!scene.is_current(&epoch));
    assert_eq!(pump.poll(&mut scene, now), Err(Error::Closed));
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_pump_idle_deadline_tracks_completed_frames_not_dribbled_bytes() {
    let gpu = Offscreen::rgba8(true).unwrap();
    let mut scene = Scene::new(gpu.device(), FORMAT, 32, [[0; 4]; 256]);
    let admitted = Instant::now();
    let joined = admitted + Duration::from_secs(10);
    let (mut pump, stream) = admit(
        &mut scene,
        Script {
            reads: [
                Ok(LOGIN),
                Ok(JOIN),
                Err(ErrorKind::WouldBlock.into()),
                Ok(&ECHO[..1]),
                Ok(&ECHO[1..2]),
            ]
            .into(),
            ..Script::default()
        },
        admitted,
    );
    expect_join(&mut pump, &mut scene, &stream, joined);
    let epoch = scene.epoch();
    assert_eq!(
        pump.poll(&mut scene, joined + Duration::from_secs(25)),
        Ok(Step::Pending)
    );
    for seconds in [28, 29] {
        assert_eq!(
            pump.poll(&mut scene, joined + Duration::from_secs(seconds)),
            Ok(Step::Progress)
        );
    }
    let deadline = joined + Duration::from_secs(30);
    assert_eq!(pump.poll(&mut scene, deadline), Err(Error::Timeout));
    assert!(!scene.is_current(&epoch));
    assert_eq!(pump.poll(&mut scene, deadline), Err(Error::Closed));
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_pump_retires_response_on_zero_write_or_stall() {
    let gpu = Offscreen::rgba8(true).unwrap();
    let mut scene = Scene::new(gpu.device(), FORMAT, 32, [[0; 4]; 256]);
    let now = Instant::now();
    let (mut pump, stream) = admit(
        &mut scene,
        Script {
            reads: [Ok(LOGIN), Ok(JOIN), Ok(ECHO)].into(),
            writes: [Ok(0)].into(),
            ..Script::default()
        },
        now,
    );
    expect_join(&mut pump, &mut scene, &stream, now);
    assert_eq!(next(&mut pump, &mut scene, now), Event::KeepAlive(300));
    let epoch = scene.epoch();
    assert_eq!(
        pump.poll(&mut scene, now),
        Err(Error::Wire(kestrel_protocol::Error::Io(
            ErrorKind::WriteZero
        )))
    );
    assert!(stream.0.borrow().sent.is_empty());
    assert!(!scene.is_current(&epoch));
    assert_eq!(pump.poll(&mut scene, now), Err(Error::Closed));

    let (mut pump, stream) = admit(
        &mut scene,
        Script {
            reads: [Ok(LOGIN), Ok(JOIN), Ok(ECHO)].into(),
            writes: [Err(ErrorKind::WouldBlock.into()), Ok(1)].into(),
            ..Script::default()
        },
        now,
    );
    expect_join(&mut pump, &mut scene, &stream, now);
    let received = now + Duration::from_secs(2);
    assert_eq!(next(&mut pump, &mut scene, received), Event::KeepAlive(300));
    let epoch = scene.epoch();
    assert_eq!(pump.poll(&mut scene, received), Ok(Step::Pending));
    assert_eq!(
        pump.poll(&mut scene, received + Duration::from_secs(4)),
        Ok(Step::Progress)
    );
    let deadline = received + Duration::from_secs(5);
    assert_eq!(pump.poll(&mut scene, deadline), Err(Error::Timeout));
    assert_eq!(stream.0.borrow().sent, ECHO[..1]);
    assert_eq!(stream.0.borrow().flushed, 0);
    assert!(!scene.is_current(&epoch));
    assert_eq!(pump.poll(&mut scene, deadline), Err(Error::Closed));
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_pump_rejects_wrong_identity_without_resetting_and_retires_backwards_clock() {
    let gpu = Offscreen::rgba8(true).unwrap();
    let mut scene = Scene::new(gpu.device(), FORMAT, 32, [[0; 4]; 256]);
    let now = Instant::now();
    let (mut pump, stream) = admit(
        &mut scene,
        Script {
            reads: [Ok(LOGIN), Ok(JOIN), Err(ErrorKind::WouldBlock.into())].into(),
            ..Script::default()
        },
        now,
    );
    expect_join(&mut pump, &mut scene, &stream, now);
    let epoch = scene.epoch();
    let wrong = Stream(Rc::new(RefCell::new(Script {
        reads: [Ok(LOGIN)].into(),
        ..Script::default()
    })));
    let profile = ExpectedProfile::new(UUID, "Pump_test").unwrap();
    assert!(matches!(
        Pump::admit(&mut scene, wrong, profile, now),
        Err(Error::Wire(kestrel_protocol::Error::Packet))
    ));
    assert!(scene.is_current(&epoch));
    assert_eq!(pump.session(&scene).unwrap().dimension(), Some(0));

    assert_eq!(
        pump.poll(&mut scene, now + Duration::from_secs(2)),
        Ok(Step::Pending)
    );
    let earlier = now + Duration::from_secs(1);
    assert_eq!(pump.poll(&mut scene, earlier), Err(Error::Order));
    assert!(!scene.is_current(&epoch));
    assert_eq!(pump.poll(&mut scene, earlier), Err(Error::Closed));
}
