//! Scripted input through a protected-stream stand-in and offscreen scene.

use kestrel_client::{
    Error,
    controls::Key,
    play::Event,
    transport::{Input, Pump, Step},
};
use kestrel_protocol::{admission::ExpectedProfile, pose::Pose};
use kestrel_scene::session::{self, Scene};
use kestrel_studio::capture::{FORMAT, Offscreen};
use std::{
    cell::RefCell,
    io::{self, Cursor, ErrorKind, Read, Write},
    rc::Rc,
    time::{Duration, Instant},
};

const LOGIN: &[u8] = b"\x30\x02\x2400112233-4455-4677-8899-aabbccddeeff\x09Pump_Test";
const JOIN: &[u8] = b"\x0f\x01\0\0\0\x42\0\0\x01\x02\x04flat\0";

struct Stream {
    incoming: Cursor<Vec<u8>>,
    outgoing: Rc<RefCell<Vec<u8>>>,
}

impl Read for Stream {
    fn read(&mut self, into: &mut [u8]) -> io::Result<usize> {
        match self.incoming.read(into)? {
            0 => Err(ErrorKind::WouldBlock.into()),
            count => Ok(count),
        }
    }
}

impl Write for Stream {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.outgoing.borrow_mut().extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn pose_frame(id: u8, feet: [f64; 3], yaw: f32, pitch: f32) -> Vec<u8> {
    let mut frame = vec![34, id];
    for coordinate in feet {
        frame.extend(coordinate.to_be_bytes());
    }
    frame.extend(yaw.to_be_bytes());
    frame.extend(pitch.to_be_bytes());
    frame.push(0);
    frame
}

fn next(pump: &mut Pump<Stream>, scene: &mut Scene, now: Instant) -> Event {
    for _ in 0..32 {
        match pump.poll(scene, now).unwrap() {
            Step::Event(event) => return event,
            Step::Pending | Step::Progress => {}
            Step::Eof => panic!("unexpected EOF"),
        }
    }
    panic!("no event after 32 polls");
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_focused_input_cannot_move_over_unknown_terrain_or_cross_scene_epoch() {
    let feet = [10.0, 64.0, -20.0];

    let gpu = Offscreen::rgba8(true).unwrap();
    let mut scene = Scene::new(gpu.device(), FORMAT, 32, [[0; 4]; 256]);
    let outgoing = Rc::new(RefCell::new(Vec::new()));
    let stream = Stream {
        incoming: Cursor::new([LOGIN, JOIN, &pose_frame(0x08, feet, 90.0, -10.0)].concat()),
        outgoing: outgoing.clone(),
    };
    let uuid = 0x00112233_4455_4677_8899_aabbccddeeff_u128.to_be_bytes();
    let profile = ExpectedProfile::new(uuid, "Pump_Test").unwrap();
    let now = Instant::now();
    let mut pump = Pump::admit(&mut scene, stream, profile, now).unwrap();
    assert!(matches!(next(&mut pump, &mut scene, now), Event::Join(_)));
    assert_eq!(next(&mut pump, &mut scene, now), Event::Correction);
    for _ in 0..8 {
        let step = pump.poll(&mut scene, now).unwrap();
        if step == Step::Pending {
            break;
        }
        assert_eq!(step, Step::Progress);
    }
    let echo = pose_frame(0x06, feet, 90.0, -10.0);
    assert_eq!(*outgoing.borrow(), echo);

    let session = pump.session(&scene).unwrap();
    assert_eq!(session.view().state([10, 63, -20]), None);
    let original_pose = session.pose().unwrap();
    let camera = |pump: &Pump<Stream>, scene: &Scene| {
        let view = pump
            .session(scene)
            .unwrap()
            .camera(1.62, 1.0, 128.0)
            .unwrap();
        (view.eye, view.yaw, view.pitch)
    };
    let original_camera = camera(&pump, &scene);
    pump.input(&scene, Input::Focus(true)).unwrap();
    pump.input(&scene, Input::Key(Key::Forward, true)).unwrap();
    pump.input(&scene, Input::Look(30.0, 15.0)).unwrap();
    let preview = Pose {
        yaw: 120.0,
        pitch: 5.0,
        ..original_pose
    };
    assert_eq!(pump.display_pose(&scene), Ok(Some(preview)));
    for tick in 1..=4 {
        let time = now + Duration::from_millis(tick * 50);
        for _ in 0..4 {
            assert!(matches!(
                pump.poll(&mut scene, time),
                Ok(Step::Progress | Step::Pending)
            ));
        }
        assert_eq!(*outgoing.borrow(), echo);
        assert_eq!(pump.session(&scene).unwrap().pose(), Some(original_pose));
        assert_eq!(camera(&pump, &scene), original_camera);
        assert_eq!(pump.display_pose(&scene), Ok(Some(preview)));
    }

    pump.input(&scene, Input::Look(20.0, -10.0)).unwrap();
    assert_eq!(
        pump.display_pose(&scene),
        Ok(Some(Pose {
            yaw: 140.0,
            pitch: -5.0,
            ..original_pose
        }))
    );
    let replacement = scene.reset();
    let wrong_session = Error::Presentation(session::Error::WrongSession);
    assert_eq!(pump.display_pose(&scene).as_ref(), Err(&wrong_session));
    assert_eq!(
        pump.input(&scene, Input::Look(10.0, 10.0)),
        Err(wrong_session)
    );
    assert_eq!(
        pump.poll(&mut scene, now + Duration::from_millis(250)),
        Err(Error::Presentation(session::Error::WrongSession))
    );
    assert!(matches!(pump.session(&scene), Err(Error::Closed)));
    assert_eq!(pump.display_pose(&scene), Err(Error::Closed));
    assert!(scene.is_current(&replacement));
    assert_eq!(*outgoing.borrow(), echo);
}

fn floor_column() -> Vec<u8> {
    // One skylit section in column (0, 0), with a complete floor at Y=3.
    let mut body = vec![0x26, 1, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1];
    let mut section = [0; 12_288 + 256];
    for cell in 256 * 3..256 * 4 {
        section[2 * cell] = 16;
    }
    body.extend(section);
    let length = body.len();
    assert!(length < 1 << 14);
    let mut frame = vec![length as u8 | 128, (length >> 7) as u8];
    frame.extend(body);
    frame
}

fn settle(pump: &mut Pump<Stream>, scene: &mut Scene, now: Instant) {
    for _ in 0..32 {
        match pump.poll(scene, now).unwrap() {
            Step::Pending => return,
            Step::Progress => {}
            event => panic!("unexpected pump step {event:?}"),
        }
    }
    panic!("pump did not become idle");
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_same_dimension_respawn_clears_held_and_pending_input_but_preserves_focus() {
    const RESPAWN: &[u8] = b"\x0c\x07\0\0\0\0\x01\0\x04flat";
    let gpu = Offscreen::rgba8(true).unwrap();
    let mut scene = Scene::new(gpu.device(), FORMAT, 32, [[0; 4]; 256]);
    let outgoing = Rc::new(RefCell::new(Vec::new()));
    let respawn_feet = [8.0, 4.0, 8.0];
    let incoming = [
        LOGIN,
        JOIN,
        &floor_column(),
        &pose_frame(0x08, [4.5, 4.0, 4.5], 0.0, 0.0),
        RESPAWN,
        &pose_frame(0x08, respawn_feet, 0.0, 0.0),
    ]
    .concat();
    let stream = Stream {
        incoming: Cursor::new(incoming),
        outgoing: outgoing.clone(),
    };
    let uuid = 0x00112233_4455_4677_8899_aabbccddeeff_u128.to_be_bytes();
    let profile = ExpectedProfile::new(uuid, "Pump_Test").unwrap();
    let now = Instant::now();
    let mut pump = Pump::admit(&mut scene, stream, profile, now).unwrap();

    assert!(matches!(next(&mut pump, &mut scene, now), Event::Join(_)));
    assert_eq!(next(&mut pump, &mut scene, now), Event::Terrain);
    assert_eq!(next(&mut pump, &mut scene, now), Event::Correction);
    let epoch = scene.epoch();
    pump.input(&scene, Input::Focus(true)).unwrap();
    pump.input(&scene, Input::Key(Key::Forward, true)).unwrap();
    pump.input(&scene, Input::Look(30.0, 15.0)).unwrap();
    assert_eq!(
        pump.display_pose(&scene),
        Ok(Some(Pose {
            feet: [4.5, 4.0, 4.5],
            yaw: 30.0,
            pitch: 15.0,
        }))
    );
    assert_eq!(next(&mut pump, &mut scene, now), Event::Respawn);
    assert!(scene.is_current(&epoch));
    assert_eq!(pump.session(&scene).unwrap().pose(), None);
    assert_eq!(pump.display_pose(&scene), Ok(None));
    assert_eq!(next(&mut pump, &mut scene, now), Event::Correction);
    settle(&mut pump, &mut scene, now);
    assert_eq!(
        std::mem::take(&mut *outgoing.borrow_mut()),
        [
            pose_frame(0x06, [4.5, 4.0, 4.5], 0.0, 0.0),
            pose_frame(0x06, respawn_feet, 0.0, 0.0),
        ]
        .concat()
    );

    let session = pump.session(&scene).unwrap();
    assert_eq!(session.view().state([8, 3, 8]), Some(16));
    let corrected = session.pose().unwrap();
    assert_eq!(corrected.feet, respawn_feet);
    assert_eq!(pump.display_pose(&scene), Ok(Some(corrected)));
    settle(&mut pump, &mut scene, now + Duration::from_millis(50));
    assert_eq!(*outgoing.borrow(), [2, 3, 1]);
    assert_eq!(pump.session(&scene).unwrap().pose(), Some(corrected));
    assert_eq!(pump.display_pose(&scene), Ok(Some(corrected)));
    outgoing.borrow_mut().clear();

    pump.input(&scene, Input::Key(Key::Forward, true)).unwrap();
    settle(&mut pump, &mut scene, now + Duration::from_millis(100));
    let mut expected = vec![26, 4];
    for coordinate in [8.0_f64, 4.0, 8.1] {
        expected.extend(coordinate.to_be_bytes());
    }
    expected.push(1);
    assert_eq!(*outgoing.borrow(), expected);
}
