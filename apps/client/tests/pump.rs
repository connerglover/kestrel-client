//! Synthetic decrypted transport scripts. They do not open network connections.
#[path = "pump/settings.rs"]
mod settings;
#[path = "pump/settings_failure.rs"]
mod settings_failure;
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
const DEAD: &[u8] = &[10, 6, 0, 0, 0, 0, 17, 0, 0, 0, 0];
const RESPAWN: &[u8] = b"\x0c\x07\0\0\0\0\x01\0\x04flat";
const MOUNT: &[u8] = &[10, 0x1b, 0, 0, 0, 66, 0, 0, 0, 7, 0];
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
fn gpu_pump_observer_never_predicts_or_sends_player_input() {
    let gpu = Offscreen::rgba8(true).unwrap();
    let mut scene = Scene::new(gpu.device(), FORMAT, 32, [[0; 4]; 256]);
    let now = Instant::now();
    let (mut pump, stream) = on_floor(&mut scene, now);
    let initial = pump.session(&scene).unwrap().pose().unwrap();
    stream.0.borrow_mut().reads.push_back(Ok(&[2, 9, 3]));
    assert_eq!(next(&mut pump, &mut scene, now), Event::HeldItem);
    // No writes are scripted. Any movement, selection or idle packet fails.
    for (index, input) in [
        Input::Focus(true),
        Input::Key(Key::Forward, true),
        Input::Look(20., -5.),
        Input::Sneak(true),
        Input::SelectSlot(4),
        Input::ScrollSlot(-1),
        Input::Sneak(false),
        Input::Key(Key::Forward, false),
        Input::Focus(false),
    ]
    .into_iter()
    .enumerate()
    {
        pump.input(&scene, input).unwrap();
        assert_eq!(pump.display_pose(&scene), Ok(Some(initial)));
        let at = now + Duration::from_secs(index as u64 + 1);
        expect_idle(&mut pump, &mut scene, &stream, at, Step::Pending);
        assert_eq!(pump.sneaking(&scene), Ok(false));
        assert_eq!(pump.session(&scene).unwrap().selected_slot(), Some(3));
        assert_eq!(pump.session(&scene).unwrap().pose(), Some(initial));
    }
    let replacement = scene.reset();
    assert_eq!(
        pump.input(&scene, Input::ScrollSlot(1)),
        Err(Error::Presentation(session::Error::WrongSession))
    );
    assert_eq!(
        pump.poll(&mut scene, now + Duration::from_secs(10)),
        Err(Error::Presentation(session::Error::WrongSession))
    );
    assert!(scene.is_current(&replacement));
    assert!(stream.0.borrow().sent.is_empty());
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_pump_only_completed_server_frames_change_the_observed_slot() {
    let gpu = Offscreen::rgba8(true).unwrap();
    let mut scene = Scene::new(gpu.device(), FORMAT, 32, [[0; 4]; 256]);
    let now = Instant::now();
    let (mut pump, stream) = on_floor(&mut scene, now);
    pump.input(&scene, Input::Focus(true)).unwrap();
    pump.input(&scene, Input::SelectSlot(4)).unwrap();
    stream.0.borrow_mut().reads.push_back(Ok(&[2, 0x09]));
    assert_eq!(pump.poll(&mut scene, now), Ok(Step::Progress));
    expect_idle(&mut pump, &mut scene, &stream, now, Step::Pending);
    assert_eq!(pump.session(&scene).unwrap().selected_slot(), None);
    stream.0.borrow_mut().reads.push_back(Ok(&[4, 2, 9, 8]));
    for slot in [4, 8] {
        assert_eq!(next(&mut pump, &mut scene, now), Event::HeldItem);
        assert_eq!(pump.session(&scene).unwrap().selected_slot(), Some(slot));
        pump.input(&scene, Input::ScrollSlot(1)).unwrap();
    }
    expect_idle(&mut pump, &mut scene, &stream, now, Step::Pending);
    assert_eq!(pump.session(&scene).unwrap().selected_slot(), Some(8));
    assert!(stream.0.borrow().sent.is_empty());
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_pump_buffered_server_updates_stay_ordered_across_input() {
    const BURST: &[u8] = &{
        let mut frames = [0; 16 * 18 + 3];
        let mut i = 0;
        while i < 16 * 18 {
            frames[i] = 17;
            frames[i + 1] = 3; // Two zero-valued 64-bit times.
            i += 18;
        }
        frames[i] = 2;
        frames[i + 1] = 0x09; // Server selects slot zero.
        frames
    };
    let gpu = Offscreen::rgba8(true).unwrap();
    let mut scene = Scene::new(gpu.device(), FORMAT, 32, [[0; 4]; 256]);
    let now = Instant::now();
    let (mut pump, stream) = on_floor(&mut scene, now);
    pump.input(&scene, Input::Focus(true)).unwrap();
    stream.0.borrow_mut().reads.push_back(Ok(BURST));
    for _ in 0..16 {
        pump.input(&scene, Input::SelectSlot(4)).unwrap();
        assert_eq!(pump.poll(&mut scene, now), Ok(Step::Event(Event::Time)));
        assert_eq!(pump.session(&scene).unwrap().selected_slot(), None);
    }
    assert_eq!(next(&mut pump, &mut scene, now), Event::HeldItem);
    expect_idle(&mut pump, &mut scene, &stream, now, Step::Pending);
    assert_eq!(pump.session(&scene).unwrap().selected_slot(), Some(0));
    assert!(stream.0.borrow().sent.is_empty());
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_pump_respawn_requires_the_server_event() {
    let gpu = Offscreen::rgba8(true).unwrap();
    let mut scene = Scene::new(gpu.device(), FORMAT, 32, [[0; 4]; 256]);
    let now = Instant::now();
    let (mut pump, stream) = on_floor(&mut scene, now);
    stream.0.borrow_mut().reads.push_back(Ok(DEAD));
    assert_eq!(next(&mut pump, &mut scene, now), Event::Vitals);
    pump.input(&scene, Input::Focus(true)).unwrap();
    pump.input(&scene, Input::RequestRespawn).unwrap();
    let later = now + Duration::from_secs(1);
    expect_idle(&mut pump, &mut scene, &stream, later, Step::Pending);
    assert_eq!(pump.session(&scene).unwrap().readiness(), Readiness::Dead);
    stream.0.borrow_mut().reads.push_back(Ok(RESPAWN));
    assert_eq!(next(&mut pump, &mut scene, later), Event::Respawn);
    assert_eq!(pump.display_pose(&scene), Ok(None));
    assert_eq!(
        pump.session(&scene).unwrap().readiness(),
        Readiness::WaitingPosition
    );
    expect_idle(&mut pump, &mut scene, &stream, later, Step::Pending);
    assert!(stream.0.borrow().sent.is_empty());
}

fn heartbeat(pump: &mut Pump<Stream>, scene: &mut Scene, stream: &Stream, now: Instant) {
    stream.0.borrow_mut().reads.push_back(Ok(ECHO));
    assert_eq!(next(pump, scene, now), Event::KeepAlive(300));
    expect_flush(pump, scene, stream, now, ECHO);
}

// The heartbeat excludes the idle timer as the reason for a close. A
// correction at the deadline is too late even if it is already readable.
fn check_pose_deadline(
    pump: &mut Pump<Stream>,
    scene: &mut Scene,
    stream: &Stream,
    start: Instant,
    in_time: bool,
) {
    let end = start + Duration::from_secs(30);
    let before = end - Duration::from_millis(1);
    heartbeat(pump, scene, stream, before);
    stream.0.borrow_mut().reads.push_back(Ok(&CORRECTION));
    if in_time {
        assert_eq!(next(pump, scene, before), Event::Correction);
        let mut ack = CORRECTION;
        ack[1] = 6;
        expect_flush(pump, scene, stream, before, &ack);
        heartbeat(pump, scene, stream, end);
        pump.close(scene).unwrap();
    } else {
        assert_eq!(pump.poll(scene, end), Err(Error::Timeout));
        assert_eq!(stream.0.borrow().reads.len(), 1);
        assert_eq!(pump.poll(scene, end), Err(Error::Closed));
    }
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_pump_death_cancels_displacement_and_later_impulses_do_not_restart_it() {
    let gpu = Offscreen::rgba8(true).unwrap();
    let mut scene = Scene::new(gpu.device(), FORMAT, 32, [[0; 4]; 256]);
    let start = Instant::now();
    let (mut pump, stream) = on_floor(&mut scene, start);
    let at = |seconds| start + Duration::from_secs(seconds);
    stream
        .0
        .borrow_mut()
        .reads
        .extend([Ok(IMPULSE), Ok(DEAD), Ok(IMPULSE)]);
    assert_eq!(next(&mut pump, &mut scene, start), Event::Impulse);
    assert_eq!(next(&mut pump, &mut scene, at(1)), Event::Vitals);
    assert_eq!(next(&mut pump, &mut scene, at(2)), Event::Impulse);
    for now in [at(20), at(30), at(32)] {
        heartbeat(&mut pump, &mut scene, &stream, now);
        assert_eq!(pump.session(&scene).unwrap().readiness(), Readiness::Dead);
    }
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_pump_respawn_replaces_displacement_with_a_full_first_position_wait() {
    let gpu = Offscreen::rgba8(true).unwrap();
    let mut scene = Scene::new(gpu.device(), FORMAT, 32, [[0; 4]; 256]);
    let start = Instant::now();
    for in_time in [false, true] {
        let (mut pump, stream) = on_floor(&mut scene, start);
        stream
            .0
            .borrow_mut()
            .reads
            .extend([Ok(IMPULSE), Ok(RESPAWN)]);
        assert_eq!(next(&mut pump, &mut scene, start), Event::Impulse);
        let respawn = start + Duration::from_secs(29);
        assert_eq!(next(&mut pump, &mut scene, respawn), Event::Respawn);
        check_pose_deadline(&mut pump, &mut scene, &stream, respawn, in_time);
    }
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_pump_one_timely_correction_clears_the_displacement_deadline() {
    let gpu = Offscreen::rgba8(true).unwrap();
    let mut scene = Scene::new(gpu.device(), FORMAT, 32, [[0; 4]; 256]);
    let start = Instant::now();
    let (mut pump, stream) = on_floor(&mut scene, start);
    stream.0.borrow_mut().reads.push_back(Ok(IMPULSE));
    assert_eq!(next(&mut pump, &mut scene, start), Event::Impulse);
    check_pose_deadline(&mut pump, &mut scene, &stream, start, true);
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_pump_suspension_cannot_cancel_a_missing_spawn_or_respawn_position() {
    const BED: &[u8] = &[10, 0x0a, 66, 0, 0, 0, 0, 0, 0, 0, 0];
    let gpu = Offscreen::rgba8(true).unwrap();
    let mut scene = Scene::new(gpu.device(), FORMAT, 32, [[0; 4]; 256]);
    let start = Instant::now();
    for (packet, event) in [(MOUNT, Event::Riding), (BED, Event::Sleeping)] {
        for in_time in [false, true] {
            let (mut pump, stream) = if event == Event::Sleeping {
                let (mut pump, stream) = on_floor(&mut scene, start);
                stream.0.borrow_mut().reads.push_back(Ok(RESPAWN));
                assert_eq!(next(&mut pump, &mut scene, start), Event::Respawn);
                (pump, stream)
            } else {
                let script = Script {
                    reads: [Ok(LOGIN), Ok(JOIN)].into(),
                    ..Script::default()
                };
                let (mut pump, stream) = admit(&mut scene, script, start);
                expect_join(&mut pump, &mut scene, &stream, start);
                (pump, stream)
            };
            stream.0.borrow_mut().reads.push_back(Ok(packet));
            assert_eq!(
                next(&mut pump, &mut scene, start + Duration::from_secs(1)),
                event
            );
            check_pose_deadline(&mut pump, &mut scene, &stream, start, in_time);
        }
    }
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_pump_impulse_waits_for_an_authoritative_pose_and_still_echoes_keepalives() {
    let gpu = Offscreen::rgba8(true).unwrap();
    let mut scene = Scene::new(gpu.device(), FORMAT, 32, [[0; 4]; 256]);
    let start = Instant::now();
    let (mut pump, stream) = on_floor(&mut scene, start);
    let initial = pump.display_pose(&scene).unwrap().unwrap();
    pump.input(&scene, Input::Focus(true)).unwrap();
    stream.0.borrow_mut().reads.push_back(Ok(IMPULSE));
    assert_eq!(next(&mut pump, &mut scene, start), Event::Impulse);
    pump.input(&scene, Input::Key(Key::Right, true)).unwrap();
    pump.input(&scene, Input::Look(-10., 3.)).unwrap();
    assert_eq!(pump.display_pose(&scene), Ok(Some(initial)));

    let later = start + Duration::from_secs(2);
    stream.0.borrow_mut().reads.push_back(Ok(ECHO));
    assert_eq!(next(&mut pump, &mut scene, later), Event::KeepAlive(300));
    expect_flush(&mut pump, &mut scene, &stream, later, ECHO);
    expect_idle(&mut pump, &mut scene, &stream, later, Step::Pending);
    assert_eq!(
        pump.session(&scene).unwrap().readiness(),
        Readiness::WaitingCorrection
    );

    const TURN: [u8; 35] = {
        let mut frame = CORRECTION;
        frame[26] = 0x42;
        frame[27] = 0xb4; // yaw 90 degrees
        frame
    };
    stream.0.borrow_mut().reads.push_back(Ok(&TURN));
    assert_eq!(next(&mut pump, &mut scene, later), Event::Correction);
    let mut ack = TURN;
    ack[1] = 6;
    expect_flush(&mut pump, &mut scene, &stream, later, &ack);
    assert_eq!(pump.session(&scene).unwrap().readiness(), Readiness::Ready);
    pump.input(&scene, Input::Look(30., 0.)).unwrap();
    let at = later + Duration::from_secs(1);
    expect_idle(&mut pump, &mut scene, &stream, at, Step::Pending);
    let observed = pump.display_pose(&scene).unwrap().unwrap();
    assert_eq!(observed.yaw, 90.);
    assert_eq!(observed.feet, initial.feet);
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
