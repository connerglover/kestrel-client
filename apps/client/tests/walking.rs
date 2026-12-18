//! Offscreen pump tests with authored protocol 47 input and no sockets.
use kestrel_client::{
    controls::Key,
    play::Event,
    transport::{Input, Pump, Step},
};
use kestrel_protocol::{admission::ExpectedProfile, pose::Pose};
use kestrel_scene::session::Scene;
use kestrel_studio::capture::{FORMAT, Offscreen};
use std::{
    cell::RefCell,
    collections::VecDeque,
    io::{self, Cursor, ErrorKind, Read, Write},
    rc::Rc,
    time::{Duration, Instant},
};

const LOGIN: &[u8] = b"\x30\x02\x2400112233-4455-4677-8899-aabbccddeeff\x09Pump_Test";
const JOIN: &[u8] = b"\x0f\x01\0\0\0\x42\0\0\x01\x02\x04flat\0";
const SPAWN: [f64; 3] = [4.5, 4.0, 1.45];

#[derive(Default)]
struct Script {
    incoming: Cursor<Vec<u8>>,
    writes: VecDeque<io::Result<usize>>,
    flushes: VecDeque<io::Result<()>>,
    sent: Vec<u8>,
    flushed: usize,
}

#[derive(Clone)]
struct Stream(Rc<RefCell<Script>>);

impl Read for Stream {
    fn read(&mut self, output: &mut [u8]) -> io::Result<usize> {
        match self.0.borrow_mut().incoming.read(output)? {
            0 => Err(ErrorKind::WouldBlock.into()),
            n => Ok(n),
        }
    }
}

impl Write for Stream {
    fn write(&mut self, body: &[u8]) -> io::Result<usize> {
        let mut script = self.0.borrow_mut();
        let count = script.writes.pop_front().unwrap_or(Ok(body.len()))?;
        script.sent.extend_from_slice(&body[..count]);
        Ok(count)
    }

    fn flush(&mut self) -> io::Result<()> {
        let mut script = self.0.borrow_mut();
        script.flushes.pop_front().unwrap_or(Ok(()))?;
        script.flushed += 1;
        Ok(())
    }
}

fn framed(bytes: &mut Vec<u8>, body: &[u8]) {
    // The largest fixture is the one-section bulk packet.
    assert!(body.len() < 1 << 14);
    if body.len() >= 128 {
        bytes.push(body.len() as u8 | 128);
        bytes.push((body.len() >> 7) as u8);
    } else {
        bytes.push(body.len() as u8);
    }
    bytes.extend(body);
}

fn fixture() -> Vec<u8> {
    let mut incoming = [LOGIN, JOIN].concat();
    // One full column (0, 0), skylight present and section 0 loaded.
    let mut body = vec![0x26, 1, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1];
    let mut section = [0; 12_288 + 256];
    for x in 0..16 {
        for z in 0..16 {
            section[2 * (x + 16 * z + 256 * 3)] = 16;
        }
        // First body cell of the wall spans the X axis at Z=2.
        section[2 * (x + 16 * 2 + 256 * 4)] = 16;
    }
    body.extend(section);
    framed(&mut incoming, &body);
    append_correction(&mut incoming);
    incoming
}

fn append_correction(incoming: &mut Vec<u8>) {
    let mut correction = vec![8];
    for coordinate in SPAWN {
        correction.extend(coordinate.to_be_bytes());
    }
    correction.extend([0; 9]);
    framed(incoming, &correction);
}

fn settle(pump: &mut Pump<Stream>, scene: &mut Scene, now: Instant) -> Vec<Event> {
    let mut events = Vec::new();
    for _ in 0..32 {
        match pump.poll(scene, now).unwrap() {
            Step::Pending => return events,
            Step::Event(event) => events.push(event),
            Step::Progress => {}
            Step::Eof => panic!("unexpected EOF"),
        }
    }
    panic!("pump did not become idle");
}

fn admit(scene: &mut Scene, now: Instant) -> (Pump<Stream>, Stream) {
    let stream = Stream(Rc::new(RefCell::new(Script {
        incoming: Cursor::new(fixture()),
        ..Script::default()
    })));
    let uuid = 0x00112233_4455_4677_8899_aabbccddeeff_u128.to_be_bytes();
    let profile = ExpectedProfile::new(uuid, "Pump_Test").unwrap();
    let mut pump = Pump::admit(scene, stream.clone(), profile, now).unwrap();
    assert!(matches!(
        pump.poll(scene, now),
        Ok(Step::Event(Event::Join(_)))
    ));
    // Settings must flush before the already buffered terrain and correction.
    assert!(stream.0.borrow().sent.is_empty());
    assert_eq!(pump.poll(scene, now), Ok(Step::Progress));
    assert_eq!(stream.0.borrow().flushed, 0);
    assert_eq!(pump.poll(scene, now), Ok(Step::Progress));
    {
        let mut script = stream.0.borrow_mut();
        assert_eq!(script.sent.as_slice(), b"\x0b\x15\x05en_US\x06\x02\x00\x00");
        assert_eq!(script.flushed, 1);
        // Count movement writes and flushes from the initial correction.
        script.sent.clear();
        script.flushed = 0;
    }
    assert_eq!(
        settle(&mut pump, scene, now),
        [Event::Terrain, Event::Correction]
    );
    assert_eq!(pose(&pump, scene).feet, SPAWN);
    let mut script = stream.0.borrow_mut();
    assert_eq!(script.sent.len(), 35);
    assert_eq!(script.sent[..2], [34, 6]);
    assert_eq!(script.flushed, 1);
    script.sent.clear();
    drop(script);
    (pump, stream)
}

fn pose(pump: &Pump<Stream>, scene: &Scene) -> Pose {
    pump.session(scene).unwrap().pose().unwrap()
}

fn forward(pump: &mut Pump<Stream>, scene: &Scene) {
    pump.input(scene, Input::Focus(true)).unwrap();
    pump.input(scene, Input::Key(Key::Forward, true)).unwrap();
}

fn check_position(stream: &Stream, expected: [f64; 3]) {
    let mut script = stream.0.borrow_mut();
    let frame = &script.sent;
    assert_eq!(frame.len(), 27);
    assert_eq!(frame[..2], [26, 4]);
    for (coordinate, bytes) in expected.into_iter().zip(frame[2..26].as_chunks::<8>().0) {
        let actual = f64::from_be_bytes(*bytes);
        assert!((actual - coordinate).abs() < 1e-12);
    }
    assert_eq!(frame[26], 1);
    script.sent.clear();
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_walking_on_top_of_full_column_uses_omitted_air_until_unload() {
    let gpu = Offscreen::rgba8(true).unwrap();
    let mut scene = Scene::new(gpu.device(), FORMAT, 32, [[0; 4]; 256]);
    let now = Instant::now();
    let at = |ms| now + Duration::from_millis(ms);
    let (mut pump, stream) = admit(&mut scene, now);
    let push = |body: &[u8]| framed(stream.0.borrow_mut().incoming.get_mut(), body);

    // Full column with only section 0 on the wire. Its top layer is solid;
    // the omitted section above it supplies the player's feet and head air.
    let mut body = vec![0x26, 1, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1];
    let mut section = vec![0; 12_288 + 256];
    for state in section[2 * 3840..2 * 4096].as_chunks_mut::<2>().0 {
        state[0] = 16;
    }
    body.extend(section);
    push(&body);
    let mut correction = vec![8];
    for coord in [8.5f64, 16., 8.55] {
        correction.extend(coord.to_be_bytes());
    }
    correction.extend([0; 9]);
    push(&correction);
    assert_eq!(
        settle(&mut pump, &mut scene, now),
        [Event::Terrain, Event::Correction]
    );
    stream.0.borrow_mut().sent.clear();
    forward(&mut pump, &scene);
    settle(&mut pump, &mut scene, at(50));
    check_position(&stream, [8.5, 16., 8.65]);

    // Only the proposed footprint reaches z=9. Editing the omitted
    // section must block that step while leaving the current pose supported.
    let edit = |state| {
        let mut block = vec![0x23];
        block.extend(((8u64 << 38) | (17 << 26) | 9).to_be_bytes());
        block.push(state);
        push(&block);
    };
    edit(16);
    assert_eq!(settle(&mut pump, &mut scene, at(100)), [Event::Terrain]);
    assert_eq!(stream.0.borrow().sent, [2, 3, 1]);
    stream.0.borrow_mut().sent.clear();
    edit(0);
    assert_eq!(settle(&mut pump, &mut scene, at(150)), [Event::Terrain]);
    check_position(&stream, [8.5, 16., 8.75]);

    // An unloaded column supplies neither support nor known air.
    push(&[0x21, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0]);
    assert_eq!(settle(&mut pump, &mut scene, at(200)), [Event::Terrain]);
    settle(&mut pump, &mut scene, at(250));
    assert!(stream.0.borrow().sent.is_empty());
    assert!((pose(&pump, &scene).feet[2] - 8.75).abs() < 1e-12);
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_walking_crosses_podzol_and_planks_but_stops_at_unknown_metadata() {
    let gpu = Offscreen::rgba8(true).unwrap();
    let mut scene = Scene::new(gpu.device(), FORMAT, 32, [[0; 4]; 256]);
    let now = Instant::now();
    let at = |ms| now + Duration::from_millis(ms);
    let (mut pump, stream) = admit(&mut scene, now);

    // Clear the wall in the player's lane. The two plank words differ
    // only in metadata: dark oak is supported, the next value is unknown.
    for (y, z, state) in [
        (4u64, 2u64, 0),
        (3, 1, (3 << 4) | 2),
        (3, 2, (5 << 4) | 5),
        (3, 3, (5 << 4) | 6),
    ] {
        let mut edit = vec![0x23];
        edit.extend(((4u64 << 38) | (y << 26) | z).to_be_bytes());
        edit.push(state);
        framed(stream.0.borrow_mut().incoming.get_mut(), &edit);
    }
    assert_eq!(settle(&mut pump, &mut scene, now), [Event::Terrain; 4]);
    forward(&mut pump, &scene);
    for tick in 1..=12 {
        settle(&mut pump, &mut scene, at(tick * 50));
        check_position(&stream, [4.5, 4., SPAWN[2] + tick as f64 / 10.]);
    }

    // The next footprint reaches z=3. No forward position may be sent.
    let stopped = pose(&pump, &scene);
    assert!((stopped.feet[2] - 2.65).abs() < 1e-12);
    settle(&mut pump, &mut scene, at(650));
    assert_eq!(pose(&pump, &scene), stopped);
    assert_eq!(std::mem::take(&mut stream.0.borrow_mut().sent), [2, 3, 1]);

    // A correction to the podzol replaces the old position. Even with
    // forward held the next step waits for a full sample after the ack.
    append_correction(stream.0.borrow_mut().incoming.get_mut());
    assert_eq!(settle(&mut pump, &mut scene, at(675)), [Event::Correction]);
    assert_eq!(pose(&pump, &scene).feet, SPAWN);
    let mut ack = vec![34, 6];
    for coordinate in SPAWN {
        ack.extend(coordinate.to_be_bytes());
    }
    ack.extend([0; 9]);
    assert_eq!(std::mem::take(&mut stream.0.borrow_mut().sent), ack);
    settle(&mut pump, &mut scene, at(724));
    assert!(stream.0.borrow().sent.is_empty());
    settle(&mut pump, &mut scene, at(725));
    check_position(&stream, [4.5, 4., 1.55]);
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_walking_through_pump_stops_at_wall_and_never_catches_up() {
    let gpu = Offscreen::rgba8(true).unwrap();
    let mut scene = Scene::new(gpu.device(), FORMAT, 32, [[0; 4]; 256]);
    let now = Instant::now();
    let (mut pump, stream) = admit(&mut scene, now);
    forward(&mut pump, &scene);
    settle(&mut pump, &mut scene, now + Duration::from_millis(50));
    check_position(&stream, [4.5, 4.0, 1.55]);

    let late = now + Duration::from_secs(2);
    settle(&mut pump, &mut scene, late);
    check_position(&stream, [4.5, 4.0, 1.65]);
    settle(&mut pump, &mut scene, late);
    assert!(stream.0.borrow().sent.is_empty());

    let stopped = pose(&pump, &scene);
    settle(&mut pump, &mut scene, late + Duration::from_millis(50));
    assert_eq!(pose(&pump, &scene), stopped);
    assert_eq!(stream.0.borrow().sent, [2, 3, 1]);
    stream.0.borrow_mut().sent.clear();

    pump.input(&scene, Input::Look(15.0, 5.0)).unwrap();
    settle(&mut pump, &mut scene, late + Duration::from_millis(100));
    assert_eq!(pose(&pump, &scene).feet, stopped.feet);
    assert_eq!(pose(&pump, &scene).yaw, 15.0);
    assert_eq!(
        stream.0.borrow().sent.as_slice(),
        [
            &[10, 5][..],
            &15f32.to_be_bytes(),
            &5f32.to_be_bytes(),
            &[1]
        ]
        .concat()
    );
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_camera_previews_pending_look_once_and_waits_for_flushed_feet() {
    let gpu = Offscreen::rgba8(true).unwrap();
    let mut scene = Scene::new(gpu.device(), FORMAT, 32, [[0; 4]; 256]);
    let now = Instant::now();
    let at = |ms| now + Duration::from_millis(ms);
    let (mut pump, stream) = admit(&mut scene, now);
    let display = |pump: &Pump<Stream>, scene: &Scene| pump.display_pose(scene).unwrap().unwrap();
    let initial = pose(&pump, &scene);
    forward(&mut pump, &scene);
    pump.input(&scene, Input::Look(90.0, 95.0)).unwrap();
    let first = Pose {
        yaw: 90.0,
        pitch: 90.0,
        feet: SPAWN,
    };
    assert_eq!(display(&pump, &scene), first);
    {
        let mut script = stream.0.borrow_mut();
        script
            .writes
            .extend([Ok(1), Err(ErrorKind::WouldBlock.into())]);
        script.flushes.push_back(Err(ErrorKind::WouldBlock.into()));
    }
    settle(&mut pump, &mut scene, at(50));
    assert_eq!(stream.0.borrow().sent, [34]);
    assert_eq!(pose(&pump, &scene), initial);
    assert_eq!(display(&pump, &scene), first);

    // A second mouse delta arrives between the prefix and the blocked flush.
    pump.input(&scene, Input::Key(Key::Forward, false)).unwrap();
    pump.input(&scene, Input::Look(-10.0, -5.0)).unwrap();
    let mut second = Pose {
        yaw: 80.0,
        pitch: 85.0,
        feet: SPAWN,
    };
    assert_eq!(display(&pump, &scene), second);
    settle(&mut pump, &mut scene, at(55));
    assert_eq!(stream.0.borrow().sent.len(), 35);
    assert_eq!(stream.0.borrow().flushed, 1);
    assert_eq!(pose(&pump, &scene), initial);
    assert_eq!(display(&pump, &scene), second);

    settle(&mut pump, &mut scene, at(60));
    let committed = pose(&pump, &scene);
    assert_eq!(committed.feet, [4.4, 4.0, 1.45]);
    assert_eq!((committed.yaw, committed.pitch), (90.0, 90.0));
    second.feet = committed.feet;
    assert_eq!(display(&pump, &scene), second);
    stream.0.borrow_mut().sent.clear();
    settle(&mut pump, &mut scene, at(110));
    assert_eq!(stream.0.borrow().sent.len(), 11);
    assert_eq!(pose(&pump, &scene), second);
    assert_eq!(display(&pump, &scene), second);

    // Blur drops both a sampled look with no accepted bytes and fresh motion.
    {
        let mut script = stream.0.borrow_mut();
        script.sent.clear();
        script.writes.push_back(Err(ErrorKind::WouldBlock.into()));
    }
    pump.input(&scene, Input::Look(12.0, -2.0)).unwrap();
    settle(&mut pump, &mut scene, at(160));
    pump.input(&scene, Input::Look(3.0, -1.0)).unwrap();
    assert_eq!(display(&pump, &scene).yaw, 95.0);
    pump.input(&scene, Input::Focus(false)).unwrap();
    assert_eq!(display(&pump, &scene), second);
    settle(&mut pump, &mut scene, at(210));
    assert!(stream.0.borrow().sent.is_empty());
    assert_eq!(pose(&pump, &scene), second);
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_unsent_step_rechecks_the_server_before_retrying() {
    let gpu = Offscreen::rgba8(true).unwrap();
    let mut scene = Scene::new(gpu.device(), FORMAT, 32, [[0; 4]; 256]);
    for interrupt in [true, false] {
        let now = Instant::now();
        let (mut pump, stream) = admit(&mut scene, now);
        forward(&mut pump, &scene);
        stream
            .0
            .borrow_mut()
            .writes
            .push_back(Err(ErrorKind::WouldBlock.into()));
        let tick = now + Duration::from_millis(50);
        assert!(settle(&mut pump, &mut scene, tick).is_empty());
        assert!(stream.0.borrow().sent.is_empty());
        if interrupt {
            // Switching the camera and immediately reversing it still breaks
            // the gesture. No frame prefix committed before the interruption.
            for id in [99, 0x42] {
                framed(stream.0.borrow_mut().incoming.get_mut(), &[0x43, id]);
            }
            assert_eq!(settle(&mut pump, &mut scene, tick), [Event::Camera; 2]);
            settle(&mut pump, &mut scene, tick + Duration::from_millis(50));
            assert_eq!(pose(&pump, &scene).feet, SPAWN);
            assert!(stream.0.borrow().sent.is_empty());
        } else {
            // No server update. A retry can complete without another sample.
            assert!(settle(&mut pump, &mut scene, tick).is_empty());
            check_position(&stream, [4.5, 4., 1.55]);
        }
    }
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_mount_or_sleep_cancels_a_stalled_step_before_the_first_byte() {
    let gpu = Offscreen::rgba8(true).unwrap();
    let mut scene = Scene::new(gpu.device(), FORMAT, 32, [[0; 4]; 256]);
    let attach = |vehicle: i32| {
        let mut body = vec![0x1b];
        body.extend(0x42_i32.to_be_bytes());
        body.extend(vehicle.to_be_bytes());
        body.push(0);
        body
    };
    let mut bed = vec![0x0a, 0x42];
    bed.extend(((4u64 << 38) | (4 << 26) | 1).to_be_bytes());
    for (event, interrupt, release) in [
        (Event::Riding, attach(99), attach(-1)),
        (Event::Sleeping, bed, vec![0x0b, 0x42, 2]),
    ] {
        let now = Instant::now();
        let at = |ms| now + Duration::from_millis(ms);
        let (mut pump, stream) = admit(&mut scene, now);
        let initial = pose(&pump, &scene);
        forward(&mut pump, &scene);
        pump.input(&scene, Input::Look(20., -5.)).unwrap();
        stream
            .0
            .borrow_mut()
            .writes
            .push_back(Err(ErrorKind::WouldBlock.into()));
        assert!(settle(&mut pump, &mut scene, at(50)).is_empty());
        assert!(stream.0.borrow().writes.is_empty());
        assert!(stream.0.borrow().sent.is_empty());
        assert_eq!(pump.display_pose(&scene).unwrap().unwrap().yaw, 20.);

        // The stream can write again, but the server update takes priority over the retry.
        framed(stream.0.borrow_mut().incoming.get_mut(), &interrupt);
        assert_eq!(settle(&mut pump, &mut scene, at(50)), [event]);
        assert_eq!(pump.display_pose(&scene), Ok(Some(initial)));
        // An early focus request cannot authorize the first post-recovery sample.
        pump.input(&scene, Input::Focus(true)).unwrap();
        pump.input(&scene, Input::Key(Key::Right, true)).unwrap();
        pump.input(&scene, Input::Look(-10., 3.)).unwrap();
        pump.input(&scene, Input::SelectSlot(2)).unwrap();
        assert!(settle(&mut pump, &mut scene, at(100)).is_empty());
        assert_eq!(pump.display_pose(&scene), Ok(Some(initial)));
        assert!(stream.0.borrow().sent.is_empty());

        framed(stream.0.borrow_mut().incoming.get_mut(), &release);
        assert_eq!(settle(&mut pump, &mut scene, at(150)), [event]);
        assert_eq!(pose(&pump, &scene), initial);
        assert!(stream.0.borrow().sent.is_empty());
        pump.input(&scene, Input::Focus(true)).unwrap();
        append_correction(stream.0.borrow_mut().incoming.get_mut());
        assert_eq!(settle(&mut pump, &mut scene, at(200)), [Event::Correction]);
        assert!(settle(&mut pump, &mut scene, at(250)).is_empty());
        let mut ack = vec![34, 6];
        for coordinate in SPAWN {
            ack.extend(coordinate.to_be_bytes());
        }
        ack.extend([0; 9]);
        assert_eq!(std::mem::take(&mut stream.0.borrow_mut().sent), ack);

        // Regaining focus alone must not revive either key.
        pump.input(&scene, Input::Focus(true)).unwrap();
        settle(&mut pump, &mut scene, at(300));
        assert_eq!(std::mem::take(&mut stream.0.borrow_mut().sent), [2, 3, 1]);
        assert_eq!(pose(&pump, &scene), initial);
        pump.input(&scene, Input::Key(Key::Forward, true)).unwrap();
        settle(&mut pump, &mut scene, at(350));
        check_position(&stream, [4.5, 4., 1.55]);
    }
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_releasing_forward_withdraws_a_blocked_step_without_losing_the_turn() {
    let gpu = Offscreen::rgba8(true).unwrap();
    let mut scene = Scene::new(gpu.device(), FORMAT, 32, [[0; 4]; 256]);
    let now = Instant::now();
    let at = |ms| now + Duration::from_millis(ms);
    let (mut pump, stream) = admit(&mut scene, now);
    let initial = pose(&pump, &scene);
    forward(&mut pump, &scene);
    pump.input(&scene, Input::Look(20., 120.)).unwrap();
    stream
        .0
        .borrow_mut()
        .writes
        .push_back(Err(ErrorKind::WouldBlock.into()));
    assert!(settle(&mut pump, &mut scene, at(50)).is_empty());
    assert!(stream.0.borrow().writes.is_empty());
    assert!(stream.0.borrow().sent.is_empty());

    // The first turn has already saturated at 90 degrees. A second delta
    // must be applied to that visible angle, even if the step is withdrawn.
    pump.input(&scene, Input::Look(10., -5.)).unwrap();
    let turned = Pose {
        yaw: 30.,
        pitch: 85.,
        ..initial
    };
    assert_eq!(pump.display_pose(&scene), Ok(Some(turned)));
    pump.input(&scene, Input::Key(Key::Forward, false)).unwrap();
    assert_eq!(pump.display_pose(&scene), Ok(Some(turned)));

    // Remove and restore the support block underneath the original feet.
    let floor = |state| {
        let mut body = vec![0x23];
        body.extend(((4u64 << 38) | (3 << 26) | 1).to_be_bytes());
        body.push(state);
        framed(stream.0.borrow_mut().incoming.get_mut(), &body);
    };
    floor(0);
    assert_eq!(settle(&mut pump, &mut scene, at(100)), [Event::Terrain]);
    assert_eq!(stream.0.borrow().sent.as_slice(), b"");
    assert_eq!(stream.0.borrow().flushed, 1); // Initial correction only.
    assert_eq!(pose(&pump, &scene), initial);
    assert_eq!(pump.display_pose(&scene), Ok(Some(turned)));

    floor(16);
    assert_eq!(settle(&mut pump, &mut scene, at(150)), [Event::Terrain]);
    let mut look = vec![10, 5];
    look.extend(turned.yaw.to_be_bytes());
    look.extend(turned.pitch.to_be_bytes());
    look.push(1);
    assert_eq!(stream.0.borrow().sent, look);
    assert_eq!(pose(&pump, &scene), turned);
    assert_eq!(pump.display_pose(&scene), Ok(Some(turned)));
    stream.0.borrow_mut().sent.clear();
    assert!(settle(&mut pump, &mut scene, at(200)).is_empty());
    assert_eq!(stream.0.borrow().sent, [2, 3, 1]);
    assert_eq!(pose(&pump, &scene), turned);
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_repeated_key_changes_cannot_extend_a_blocked_write() {
    let gpu = Offscreen::rgba8(true).unwrap();
    let mut scene = Scene::new(gpu.device(), FORMAT, 32, [[0; 4]; 256]);
    let now = Instant::now();
    let (mut pump, stream) = admit(&mut scene, now);
    forward(&mut pump, &scene);
    for tick in 1..=100 {
        let at = now + Duration::from_millis(tick * 50);
        stream
            .0
            .borrow_mut()
            .writes
            .push_back(Err(ErrorKind::WouldBlock.into()));
        assert!(settle(&mut pump, &mut scene, at).is_empty());
        assert!(stream.0.borrow().writes.is_empty());
        pump.input(&scene, Input::Key(Key::Forward, tick % 2 == 0))
            .unwrap();
    }
    let deadline = now + Duration::from_millis(5050);
    assert_eq!(pump.poll(&mut scene, deadline), Ok(Step::Progress));
    assert_eq!(
        pump.poll(&mut scene, deadline),
        Err(kestrel_client::Error::Timeout)
    );
    assert!(stream.0.borrow().sent.is_empty());
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_focus_loss_cancels_only_an_unsent_movement_frame() {
    let gpu = Offscreen::rgba8(true).unwrap();
    let mut scene = Scene::new(gpu.device(), FORMAT, 32, [[0; 4]; 256]);
    let now = Instant::now();
    let (mut pump, stream) = admit(&mut scene, now);
    forward(&mut pump, &scene);
    stream
        .0
        .borrow_mut()
        .writes
        .push_back(Err(ErrorKind::WouldBlock.into()));
    let first_sample = now + Duration::from_millis(50);
    settle(&mut pump, &mut scene, first_sample);
    assert!(stream.0.borrow().writes.is_empty());
    assert!(stream.0.borrow().sent.is_empty());
    pump.input(&scene, Input::Focus(false)).unwrap();
    settle(&mut pump, &mut scene, first_sample);
    assert!(stream.0.borrow().sent.is_empty());
    assert_eq!(pose(&pump, &scene).feet, SPAWN);
    assert_eq!(stream.0.borrow().flushed, 1);

    forward(&mut pump, &scene);
    stream
        .0
        .borrow_mut()
        .writes
        .extend([Ok(1), Err(ErrorKind::WouldBlock.into())]);
    let second_sample = now + Duration::from_millis(100);
    settle(&mut pump, &mut scene, second_sample);
    assert_eq!(stream.0.borrow().sent, [26]);
    assert_eq!(pose(&pump, &scene).feet, SPAWN);
    pump.input(&scene, Input::Focus(false)).unwrap();
    settle(&mut pump, &mut scene, second_sample);
    check_position(&stream, [4.5, 4.0, 1.55]);
    assert!((pose(&pump, &scene).feet[2] - 1.55).abs() < 1e-12);
    assert_eq!(stream.0.borrow().flushed, 2);
    settle(&mut pump, &mut scene, now + Duration::from_millis(150));
    assert!(stream.0.borrow().sent.is_empty());
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_delayed_translation_flush_waits_a_full_sample_before_next_step() {
    let gpu = Offscreen::rgba8(true).unwrap();
    let mut scene = Scene::new(gpu.device(), FORMAT, 32, [[0; 4]; 256]);
    let now = Instant::now();
    let at = |ms| now + Duration::from_millis(ms);
    let (mut pump, stream) = admit(&mut scene, now);
    forward(&mut pump, &scene);
    stream
        .0
        .borrow_mut()
        .flushes
        .push_back(Err(ErrorKind::WouldBlock.into()));

    settle(&mut pump, &mut scene, at(50));
    check_position(&stream, [4.5, 4.0, 1.55]);
    assert_eq!(pose(&pump, &scene).feet, SPAWN);
    assert_eq!(stream.0.borrow().flushed, 1);

    for ms in [200, 249] {
        settle(&mut pump, &mut scene, at(ms));
        assert!(stream.0.borrow().sent.is_empty(), "early step at {ms} ms");
        assert_eq!(stream.0.borrow().flushed, 2);
        assert!((pose(&pump, &scene).feet[2] - 1.55).abs() < 1e-12);
    }
    settle(&mut pump, &mut scene, at(250));
    check_position(&stream, [4.5, 4.0, 1.65]);
    assert_eq!(stream.0.borrow().flushed, 3);
    assert!((pose(&pump, &scene).feet[2] - 1.65).abs() < 1e-12);
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_replacement_refresh_uses_its_own_sample_time() {
    let gpu = Offscreen::rgba8(true).unwrap();
    let mut scene = Scene::new(gpu.device(), FORMAT, 32, [[0; 4]; 256]);
    let now = Instant::now();
    let (mut pump, stream) = admit(&mut scene, now);
    forward(&mut pump, &scene);
    stream
        .0
        .borrow_mut()
        .writes
        .push_back(Err(ErrorKind::WouldBlock.into()));
    settle(&mut pump, &mut scene, now + Duration::from_millis(950));
    pump.input(&scene, Input::Key(Key::Forward, false)).unwrap();
    // A stationary replacement is due for a position refresh, even though
    // its withdrawn predecessor was sampled before that boundary.
    settle(&mut pump, &mut scene, now + Duration::from_millis(1000));
    check_position(&stream, SPAWN);
    settle(&mut pump, &mut scene, now + Duration::from_millis(1050));
    assert_eq!(stream.0.borrow().sent, [2, 3, 1]);
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_delayed_ground_flush_does_not_postpone_position_refresh() {
    let gpu = Offscreen::rgba8(true).unwrap();
    let mut scene = Scene::new(gpu.device(), FORMAT, 32, [[0; 4]; 256]);
    let now = Instant::now();
    let (mut pump, stream) = admit(&mut scene, now);
    pump.input(&scene, Input::Focus(true)).unwrap();
    stream
        .0
        .borrow_mut()
        .flushes
        .push_back(Err(ErrorKind::WouldBlock.into()));

    settle(&mut pump, &mut scene, now + Duration::from_millis(50));
    {
        let mut script = stream.0.borrow_mut();
        assert_eq!(script.sent, [2, 3, 1]);
        assert_eq!(script.flushed, 1);
        assert!(script.flushes.is_empty());
        script.sent.clear();
    }

    let ground_flush = now + Duration::from_millis(1001);
    assert_eq!(pump.poll(&mut scene, ground_flush), Ok(Step::Progress));
    assert_eq!(stream.0.borrow().flushed, 2);
    assert!(stream.0.borrow().sent.is_empty());

    settle(
        &mut pump,
        &mut scene,
        ground_flush + Duration::from_millis(50),
    );
    check_position(&stream, SPAWN);
    assert_eq!(stream.0.borrow().flushed, 3);
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_incoming_burst_allows_movement_before_draining() {
    let gpu = Offscreen::rgba8(true).unwrap();
    let mut scene = Scene::new(gpu.device(), FORMAT, 32, [[0; 4]; 256]);
    let now = Instant::now();
    let (mut pump, stream) = admit(&mut scene, now);
    // A sample while unfocused resets the completed-frame count.
    settle(&mut pump, &mut scene, now + Duration::from_millis(50));
    forward(&mut pump, &scene);
    // Time Update carries the two 64-bit time fields and needs no reply.
    let mut time_update = [0; 17];
    time_update[0] = 3;
    for _ in 0..32 {
        framed(stream.0.borrow_mut().incoming.get_mut(), &time_update);
    }

    let sample = now + Duration::from_millis(100);
    for _ in 0..16 {
        assert_eq!(pump.poll(&mut scene, sample), Ok(Step::Event(Event::Time)));
        assert!(stream.0.borrow().sent.is_empty());
    }
    assert_eq!(pump.poll(&mut scene, sample), Ok(Step::Progress));
    check_position(&stream, [4.5, 4.0, 1.55]);
    assert_eq!(pump.poll(&mut scene, sample), Ok(Step::Progress));
    assert_eq!(settle(&mut pump, &mut scene, sample), vec![Event::Time; 16]);
    assert!(stream.0.borrow().sent.is_empty());
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_keepalive_burst_allows_one_step_after_sixteenth_echo_flush() {
    let gpu = Offscreen::rgba8(true).unwrap();
    let mut scene = Scene::new(gpu.device(), FORMAT, 32, [[0; 4]; 256]);
    let now = Instant::now();
    let (mut pump, stream) = admit(&mut scene, now);
    settle(&mut pump, &mut scene, now + Duration::from_millis(50));
    forward(&mut pump, &scene);
    for id in 1..=32 {
        framed(stream.0.borrow_mut().incoming.get_mut(), &[0, id]);
    }

    let sample = now + Duration::from_millis(100);
    for id in 1..=32 {
        assert_eq!(
            pump.poll(&mut scene, sample),
            Ok(Step::Event(Event::KeepAlive(id)))
        );
        assert_eq!(pump.poll(&mut scene, sample), Ok(Step::Progress));
        assert_eq!(stream.0.borrow().sent, [2, 0, id as u8]);
        stream.0.borrow_mut().sent.clear();
        if id == 16 {
            stream
                .0
                .borrow_mut()
                .flushes
                .push_back(Err(ErrorKind::WouldBlock.into()));
            assert_eq!(pump.poll(&mut scene, sample), Ok(Step::Pending));
            assert_eq!(pose(&pump, &scene).feet, SPAWN);
        }
        assert_eq!(pump.poll(&mut scene, sample), Ok(Step::Progress));
        if id == 16 {
            assert_eq!(pump.poll(&mut scene, sample), Ok(Step::Progress));
            check_position(&stream, [4.5, 4.0, 1.55]);
            assert_eq!(pose(&pump, &scene).feet, SPAWN);
            assert_eq!(pump.poll(&mut scene, sample), Ok(Step::Progress));
            assert!((pose(&pump, &scene).feet[2] - 1.55).abs() < 1e-12);
        }
    }
    assert_eq!(pump.poll(&mut scene, sample), Ok(Step::Pending));
    assert!(stream.0.borrow().sent.is_empty());
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_camera_corrections_replace_preview_and_acknowledge_only_server_angles() {
    let gpu = Offscreen::rgba8(true).unwrap();
    let mut scene = Scene::new(gpu.device(), FORMAT, 32, [[0; 4]; 256]);
    let now = Instant::now();
    let at = |ms| now + Duration::from_millis(ms);
    let (mut pump, stream) = admit(&mut scene, now);
    pump.input(&scene, Input::Focus(true)).unwrap();
    for (ms, flags, expected) in [(10, 0, (20f32, -10f32)), (20, 24, (40., -20.))] {
        pump.input(&scene, Input::Look(-35., 12.)).unwrap();
        assert_ne!(
            pump.display_pose(&scene).unwrap(),
            Some(pose(&pump, &scene))
        );
        let mut body = vec![8];
        for coordinate in SPAWN {
            body.extend(coordinate.to_be_bytes());
        }
        body.extend(20f32.to_be_bytes());
        body.extend((-10f32).to_be_bytes());
        body.push(flags);
        framed(stream.0.borrow_mut().incoming.get_mut(), &body);
        assert_eq!(settle(&mut pump, &mut scene, at(ms)), [Event::Correction]);
        let corrected = Pose {
            feet: SPAWN,
            yaw: expected.0,
            pitch: expected.1,
        };
        assert_eq!(pose(&pump, &scene), corrected);
        assert_eq!(pump.display_pose(&scene).unwrap(), Some(corrected));
        let mut ack = vec![34, 6];
        ack.extend(&body[1..25]);
        ack.extend(expected.0.to_be_bytes());
        ack.extend(expected.1.to_be_bytes());
        ack.push(0);
        assert_eq!(std::mem::take(&mut stream.0.borrow_mut().sent), ack);
    }
    settle(&mut pump, &mut scene, at(70));
    assert_eq!(stream.0.borrow().sent, [2, 3, 1]);
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_delayed_correction_ack_preserves_next_correction_priority() {
    let gpu = Offscreen::rgba8(true).unwrap();
    let mut scene = Scene::new(gpu.device(), FORMAT, 32, [[0; 4]; 256]);
    let now = Instant::now();
    let (mut pump, stream) = admit(&mut scene, now);
    forward(&mut pump, &scene);
    {
        let mut script = stream.0.borrow_mut();
        let incoming = script.incoming.get_mut();
        for _ in 0..15 {
            framed(incoming, &[3; 17]);
        }
        append_correction(incoming);
        append_correction(incoming);
        script.flushes.push_back(Err(ErrorKind::WouldBlock.into()));
    }

    let sample = now + Duration::from_millis(50);
    let mut expected = vec![Event::Time; 15];
    expected.push(Event::Correction);
    assert_eq!(settle(&mut pump, &mut scene, sample), expected);
    let resumed = sample + Duration::from_millis(100);
    assert_eq!(settle(&mut pump, &mut scene, resumed), [Event::Correction]);
    let script = stream.0.borrow();
    assert_eq!(script.sent.len(), 70);
    assert_eq!(script.sent[..2], [34, 6]);
    assert_eq!(script.sent[35..37], [34, 6]);
    assert_eq!(pose(&pump, &scene).feet, SPAWN);
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_desktop_capture_gates_motion_and_clears_transient_input() {
    use kestrel_client::desktop::DesktopInput;
    use winit::{
        event::{DeviceEvent, WindowEvent},
        window::WindowId,
    };

    let gpu = Offscreen::rgba8(true).unwrap();
    let mut scene = Scene::new(gpu.device(), FORMAT, 32, [[0; 4]; 256]);
    let now = Instant::now();
    let (mut pump, stream) = admit(&mut scene, now);
    let at = |ms| now + Duration::from_millis(ms);
    let window = WindowId::dummy();
    let mut input = DesktopInput::new(window);
    let motion = DeviceEvent::MouseMotion {
        delta: (20.0, -10.0),
    };

    input.set_captured(&mut pump, &scene, true).unwrap();
    input.device_event(&mut pump, &scene, &motion).unwrap();
    input
        .window_event(&mut pump, &scene, window, &WindowEvent::Focused(true))
        .unwrap();
    input.device_event(&mut pump, &scene, &motion).unwrap();
    assert!(!input.is_captured(&scene));
    settle(&mut pump, &mut scene, at(50));
    assert!(stream.0.borrow().sent.is_empty());

    input.set_captured(&mut pump, &scene, true).unwrap();
    input.device_event(&mut pump, &scene, &motion).unwrap();
    settle(&mut pump, &mut scene, at(100));
    let turned = pose(&pump, &scene);
    assert_eq!((turned.yaw, turned.pitch), (3.0, -1.5));
    assert_eq!(turned.feet, SPAWN);
    assert_eq!(stream.0.borrow().sent[..2], [10, 5]);
    stream.0.borrow_mut().sent.clear();

    // Use the typed movement intent at the same boundary as mapped WASD.
    pump.input(&scene, Input::Key(Key::Forward, true)).unwrap();
    settle(&mut pump, &mut scene, at(150));
    let walked = pose(&pump, &scene);
    assert!(walked.feet[2] > SPAWN[2]);
    assert_eq!(stream.0.borrow().sent[..2], [26, 4]);
    stream.0.borrow_mut().sent.clear();

    input.device_event(&mut pump, &scene, &motion).unwrap();
    input.set_captured(&mut pump, &scene, false).unwrap();
    settle(&mut pump, &mut scene, at(200));
    assert!(stream.0.borrow().sent.is_empty());
    input.set_captured(&mut pump, &scene, true).unwrap();
    settle(&mut pump, &mut scene, at(250));
    assert_eq!(pose(&pump, &scene), walked);
    assert_eq!(stream.0.borrow().sent, [2, 3, 1]);
    stream.0.borrow_mut().sent.clear();

    pump.input(&scene, Input::Key(Key::Right, true)).unwrap();
    input.device_event(&mut pump, &scene, &motion).unwrap();
    input
        .window_event(&mut pump, &scene, window, &WindowEvent::Focused(false))
        .unwrap();
    input
        .window_event(&mut pump, &scene, window, &WindowEvent::Focused(true))
        .unwrap();
    input.device_event(&mut pump, &scene, &motion).unwrap();
    assert!(!input.is_captured(&scene));
    settle(&mut pump, &mut scene, at(300));
    assert!(stream.0.borrow().sent.is_empty());
    input.set_captured(&mut pump, &scene, true).unwrap();
    settle(&mut pump, &mut scene, at(350));
    assert_eq!(pose(&pump, &scene), walked);
    assert_eq!(stream.0.borrow().sent, [2, 3, 1]);

    stream
        .0
        .borrow_mut()
        .incoming
        .get_mut()
        .extend(b"\x0c\x07\0\0\0\0\x01\0\x04flat");
    assert_eq!(
        input.poll(&mut pump, &mut scene, at(400)).unwrap(),
        Step::Event(Event::Respawn)
    );
    assert!(!input.is_captured(&scene));
    assert!(pump.session(&scene).unwrap().pose().is_none());
    input.set_captured(&mut pump, &scene, true).unwrap();
    assert!(!input.is_captured(&scene));

    pump.close(&mut scene).unwrap();
    let (mut replacement, stream) = admit(&mut scene, at(400));
    input
        .device_event(&mut replacement, &scene, &motion)
        .unwrap();
    settle(&mut replacement, &mut scene, at(450));
    assert_eq!(pose(&replacement, &scene).feet, SPAWN);
    assert!(stream.0.borrow().sent.is_empty());
    assert!(!input.is_captured(&scene));
}
