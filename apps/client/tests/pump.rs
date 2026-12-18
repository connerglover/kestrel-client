//! Synthetic decrypted transport scripts. They do not open network connections.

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
    let mut script = stream.0.borrow_mut();
    assert_eq!(std::mem::take(&mut script.sent), bytes);
    assert_eq!(std::mem::take(&mut script.flushed), 1);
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
    assert!(matches!(next(&mut pump, scene, now), Event::Join(_)));
    assert_eq!(next(&mut pump, scene, now), Event::Terrain);
    assert_eq!(next(&mut pump, scene, now), Event::Correction);
    let mut ack = CORRECTION;
    ack[1] = 6;
    expect_flush(&mut pump, scene, &stream, now, &ack);
    assert_eq!(pump.session(scene).unwrap().readiness(), Readiness::Ready);
    (pump, stream)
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
                // The rest of keepalive, then two complete packets. Correct
                // ordering must hold even if no further read is needed.
                Ok(b"\xac\x02\x02\x03\x00\x04\x40\x02{}".as_slice()),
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
    assert!(matches!(next(&mut pump, &mut scene, now), Event::Join(_)));
    let active = scene.epoch();
    assert_eq!(next(&mut pump, &mut scene, now), Event::KeepAlive(300));
    assert_eq!(next(&mut pump, &mut scene, now), Event::Unsupported(3));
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
    assert!(matches!(next(&mut pump, &mut scene, now), Event::Join(_)));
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
        let (mut pump, _) = admit(
            &mut scene,
            Script {
                reads: [Ok(LOGIN), Ok(JOIN), Ok(partial), Ok(&[][..])].into(),
                ..Script::default()
            },
            now,
        );
        assert!(matches!(next(&mut pump, &mut scene, now), Event::Join(_)));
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
    let (mut pump, _) = admit(
        &mut scene,
        Script {
            reads: [Ok(LOGIN), Ok(JOIN), Ok(&[][..])].into(),
            ..Script::default()
        },
        now,
    );
    assert!(matches!(next(&mut pump, &mut scene, now), Event::Join(_)));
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
    let (mut pump, _) = admit(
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
    assert!(matches!(
        next(&mut pump, &mut scene, joined),
        Event::Join(_)
    ));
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
    assert!(matches!(next(&mut pump, &mut scene, now), Event::Join(_)));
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
    assert!(matches!(next(&mut pump, &mut scene, now), Event::Join(_)));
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
    let (mut pump, _) = admit(
        &mut scene,
        Script {
            reads: [Ok(LOGIN), Ok(JOIN), Err(ErrorKind::WouldBlock.into())].into(),
            ..Script::default()
        },
        now,
    );
    assert!(matches!(next(&mut pump, &mut scene, now), Event::Join(_)));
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
