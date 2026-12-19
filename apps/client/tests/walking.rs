//! Offscreen pump tests with authored protocol 47 input and no sockets.
use kestrel_client::{
    controls::Key,
    play::{Event, Readiness},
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
        // Count mandatory writes and flushes from the initial correction.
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

#[test]
#[ignore = "requires wgpu"]
fn gpu_observer_tracks_edits_to_an_omitted_section_until_unload() {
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
    correction[0] = 6;
    let mut ack = Vec::new();
    framed(&mut ack, &correction);
    assert_eq!(std::mem::take(&mut stream.0.borrow_mut().sent), ack);
    let initial = pose(&pump, &scene);
    assert_eq!(initial.feet, [8.5, 16., 8.55]);
    forward(&mut pump, &scene);
    let session = pump.session(&scene).unwrap();
    assert_eq!(session.readiness(), Readiness::Ready);
    assert_eq!(session.view().state([8, 17, 9]), None);

    let edit = |state| {
        let mut block = vec![0x23];
        block.extend(((8u64 << 38) | (17 << 26) | 9).to_be_bytes());
        block.push(state);
        push(&block);
    };
    for (time, state) in [(100, 16), (150, 0)] {
        edit(state);
        assert_eq!(settle(&mut pump, &mut scene, at(time)), [Event::Terrain]);
        let session = pump.session(&scene).unwrap();
        assert_eq!(session.view().state([8, 17, 9]), Some(u16::from(state)));
        assert_eq!(session.readiness(), Readiness::Ready);
        assert_eq!(pump.display_pose(&scene), Ok(Some(initial)));
    }

    push(&[0x21, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0]);
    assert_eq!(settle(&mut pump, &mut scene, at(200)), [Event::Terrain]);
    settle(&mut pump, &mut scene, at(250));
    assert!(stream.0.borrow().sent.is_empty());
    let session = pump.session(&scene).unwrap();
    assert_eq!(session.readiness(), Readiness::WaitingTerrain);
    assert_eq!(session.view().state([8, 17, 9]), None);
    assert_eq!(session.pose(), Some(initial));
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_observer_keeps_wire_metadata_and_never_predicts_a_step() {
    let gpu = Offscreen::rgba8(true).unwrap();
    let mut scene = Scene::new(gpu.device(), FORMAT, 32, [[0; 4]; 256]);
    let now = Instant::now();
    let at = |ms| now + Duration::from_millis(ms);
    let (mut pump, stream) = admit(&mut scene, now);

    // A resource mapping cannot change the received metadata.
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
    let session = pump.session(&scene).unwrap();
    assert_eq!(session.view().state([4, 4, 2]), Some(0));
    assert_eq!(session.view().state([4, 3, 1]), Some(50));
    assert_eq!(session.view().state([4, 3, 2]), Some(85));
    assert_eq!(session.view().state([4, 3, 3]), Some(86));
    let initial = pose(&pump, &scene);
    for input in [
        Input::Focus(true),
        Input::Key(Key::Forward, true),
        Input::Look(90., -20.),
        Input::Sneak(true),
        Input::SelectSlot(3),
        Input::ScrollSlot(1),
        Input::RequestRespawn,
    ] {
        pump.input(&scene, input).unwrap();
        assert_eq!(pump.display_pose(&scene), Ok(Some(initial)));
    }
    for ms in [50, 100, 1000, 5000] {
        assert!(settle(&mut pump, &mut scene, at(ms)).is_empty());
        assert_eq!(pose(&pump, &scene), initial);
        assert_eq!(pump.display_pose(&scene), Ok(Some(initial)));
        assert_eq!(pump.sneaking(&scene), Ok(false));
        assert_eq!(pump.session(&scene).unwrap().selected_slot(), None);
        assert!(stream.0.borrow().sent.is_empty());
        assert_eq!(stream.0.borrow().flushed, 1);
    }
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_camera_switches_preserve_the_server_pose_and_silence() {
    let gpu = Offscreen::rgba8(true).unwrap();
    let mut scene = Scene::new(gpu.device(), FORMAT, 32, [[0; 4]; 256]);
    let now = Instant::now();
    let (mut pump, stream) = admit(&mut scene, now);
    let initial = pose(&pump, &scene);
    forward(&mut pump, &scene);
    for (id, expected) in [(99, Readiness::Unsupported), (0x42, Readiness::Ready)] {
        framed(stream.0.borrow_mut().incoming.get_mut(), &[0x43, id]);
        assert_eq!(settle(&mut pump, &mut scene, now), [Event::Camera]);
        let session = pump.session(&scene).unwrap();
        assert_eq!(session.camera_target(), Some(i32::from(id)));
        assert_eq!(session.readiness(), expected);
        assert_eq!(pump.display_pose(&scene), Ok(Some(initial)));
        assert!(stream.0.borrow().sent.is_empty());
    }
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_mount_and_sleep_wait_for_authoritative_recovery() {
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
        framed(stream.0.borrow_mut().incoming.get_mut(), &interrupt);
        assert_eq!(settle(&mut pump, &mut scene, at(50)), [event]);
        assert_eq!(pump.display_pose(&scene), Ok(Some(initial)));
        assert_eq!(
            pump.session(&scene).unwrap().readiness(),
            Readiness::Unsupported
        );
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
        assert_eq!(
            pump.session(&scene).unwrap().readiness(),
            Readiness::WaitingCorrection
        );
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

        assert_eq!(pump.session(&scene).unwrap().readiness(), Readiness::Ready);
        forward(&mut pump, &scene);
        settle(&mut pump, &mut scene, at(350));
        assert_eq!(pose(&pump, &scene), initial);
        assert!(stream.0.borrow().sent.is_empty());
    }
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_time_burst_does_not_trigger_movement() {
    let gpu = Offscreen::rgba8(true).unwrap();
    let mut scene = Scene::new(gpu.device(), FORMAT, 32, [[0; 4]; 256]);
    let now = Instant::now();
    let (mut pump, stream) = admit(&mut scene, now);
    forward(&mut pump, &scene);
    // Time Update carries the two 64-bit time fields and needs no reply.
    let mut time_update = [0; 17];
    time_update[0] = 3;
    for _ in 0..32 {
        framed(stream.0.borrow_mut().incoming.get_mut(), &time_update);
    }

    let sample = now + Duration::from_millis(100);
    for _ in 0..32 {
        assert_eq!(pump.poll(&mut scene, sample), Ok(Step::Event(Event::Time)));
        assert!(stream.0.borrow().sent.is_empty());
    }
    assert_eq!(pump.poll(&mut scene, sample), Ok(Step::Pending));
    assert_eq!(pose(&pump, &scene).feet, SPAWN);
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_keepalive_burst_echoes_only_the_server_ids_even_after_a_stalled_flush() {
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
    }
    assert_eq!(pump.poll(&mut scene, sample), Ok(Step::Pending));
    assert!(stream.0.borrow().sent.is_empty());
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_camera_corrections_acknowledge_only_server_angles() {
    let gpu = Offscreen::rgba8(true).unwrap();
    let mut scene = Scene::new(gpu.device(), FORMAT, 32, [[0; 4]; 256]);
    let now = Instant::now();
    let at = |ms| now + Duration::from_millis(ms);
    let (mut pump, stream) = admit(&mut scene, now);
    pump.input(&scene, Input::Focus(true)).unwrap();
    for (ms, flags, expected) in [(10, 0, (20f32, -10f32)), (20, 24, (40., -20.))] {
        pump.input(&scene, Input::Look(-35., 12.)).unwrap();
        assert_eq!(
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
    assert!(stream.0.borrow().sent.is_empty());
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
        script
            .writes
            .extend([Ok(1), Err(ErrorKind::WouldBlock.into())]);
        script.flushes.push_back(Err(ErrorKind::WouldBlock.into()));
    }

    let sample = now + Duration::from_millis(50);
    let mut expected = vec![Event::Time; 15];
    expected.push(Event::Correction);
    assert_eq!(settle(&mut pump, &mut scene, sample), expected);
    assert_eq!(stream.0.borrow().sent, [34]);
    pump.input(&scene, Input::Look(80., 10.)).unwrap();
    assert!(settle(&mut pump, &mut scene, sample).is_empty());
    assert_eq!(stream.0.borrow().sent.len(), 35);
    assert_eq!(stream.0.borrow().flushed, 1);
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
fn gpu_desktop_capture_never_drives_the_observer() {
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
    let initial = Pose {
        feet: SPAWN,
        yaw: 0.,
        pitch: 0.,
    };
    assert!(input.is_captured(&scene));
    assert_eq!(pump.display_pose(&scene), Ok(Some(initial)));
    assert!(stream.0.borrow().sent.is_empty());

    pump.input(&scene, Input::Key(Key::Forward, true)).unwrap();
    settle(&mut pump, &mut scene, at(150));
    assert_eq!(pose(&pump, &scene), initial);
    assert!(stream.0.borrow().sent.is_empty());

    input.device_event(&mut pump, &scene, &motion).unwrap();
    input.set_captured(&mut pump, &scene, false).unwrap();
    settle(&mut pump, &mut scene, at(200));
    assert!(stream.0.borrow().sent.is_empty());
    input.set_captured(&mut pump, &scene, true).unwrap();
    settle(&mut pump, &mut scene, at(250));
    assert_eq!(pose(&pump, &scene), initial);
    assert!(stream.0.borrow().sent.is_empty());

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
    assert_eq!(pose(&pump, &scene), initial);
    assert!(stream.0.borrow().sent.is_empty());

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
