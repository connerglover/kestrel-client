//! Authored protocol 47 frames exercising public play state. No live session.

use kestrel_client::{
    Error,
    play::{Event, Session},
};
use kestrel_protocol::{Error as WireError, framing::Framing, vitals::Vitals};
use kestrel_scene::session::Scene;
use kestrel_studio::capture::{FORMAT, Offscreen};

const JOIN: &[u8] = b"\x0f\x01\0\0\0\x42\0\0\x01\x02\x04flat\0";
const HEALTH: &[u8] = &[10, 6, 0x41, 0xac, 0, 0, 17, 0x40, 0x90, 0, 0];
const ALIVE: Vitals = Vitals {
    health: 21.5,
    food: 17,
    saturation: 4.5,
};

fn joined(scene: &mut Scene) -> Session {
    let mut session = Session::new(scene, Framing::default());
    assert_eq!(session.vitals(), None);
    let mut input = JOIN;
    assert!(matches!(
        session.receive(scene, &mut input),
        Ok(Event::Join(_))
    ));
    assert!(input.is_empty());
    assert_eq!(session.vitals(), None);
    session
}

fn update(session: &mut Session, scene: &mut Scene) {
    let mut input = HEALTH;
    assert_eq!(session.receive(scene, &mut input), Ok(Event::Vitals));
    assert!(input.is_empty());
    assert_eq!(session.vitals(), Some(ALIVE));
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_vitals_replace_atomically_and_death_keeps_the_server_pose() {
    let gpu = Offscreen::rgba8(true).unwrap();
    let mut scene = Scene::new(gpu.device(), FORMAT, 32, [[0; 4]; 256]);
    let mut session = joined(&mut scene);
    update(&mut session, &mut scene);

    let mut correction = vec![34, 8];
    for coordinate in [0.5_f64, 64., -2.] {
        correction.extend(coordinate.to_be_bytes());
    }
    correction.extend([0; 9]);
    assert_eq!(
        session.receive(&mut scene, &mut correction.as_slice()),
        Ok(Event::Correction)
    );
    let pose = session.pose().unwrap();
    assert_eq!(pose.feet, [0.5, 64., -2.]);
    assert!(session.take_reply(&scene).unwrap().is_some());

    for health in [0_f32, -0.5] {
        let mut death = [10, 6, 0, 0, 0, 0, 3, 0x3e, 0x80, 0, 0];
        death[2..6].copy_from_slice(&health.to_be_bytes());
        let (mut head, mut tail) = death.split_at(10);
        assert_eq!(session.ingest(&mut scene, &mut head), Ok(None));
        assert_eq!(session.vitals(), Some(ALIVE));
        assert_eq!(session.receive(&mut scene, &mut tail), Ok(Event::Vitals));
        assert_eq!(
            session.vitals(),
            Some(Vitals {
                health,
                food: 3,
                saturation: 0.25
            })
        );
        assert_eq!(session.pose(), Some(pose));
        assert_eq!(session.take_reply(&scene), Ok(None));
        update(&mut session, &mut scene);
    }
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_respawn_forgets_vitals_even_when_the_dimension_is_unchanged() {
    let gpu = Offscreen::rgba8(true).unwrap();
    let mut scene = Scene::new(gpu.device(), FORMAT, 32, [[0; 4]; 256]);
    let mut session = joined(&mut scene);
    for dimension in [0_i32, -1] {
        update(&mut session, &mut scene);
        let mut respawn = *b"\x0c\x07\0\0\0\0\x01\0\x04flat";
        respawn[2..6].copy_from_slice(&dimension.to_be_bytes());
        assert_eq!(
            session.receive(&mut scene, &mut respawn.as_slice()),
            Ok(Event::Respawn)
        );
        assert_eq!(session.dimension(), Some(dimension));
        assert_eq!(session.vitals(), None);
    }
    update(&mut session, &mut scene);
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_disconnect_and_invalid_frames_retire_vitals_and_reject_later_updates() {
    let gpu = Offscreen::rgba8(true).unwrap();
    let mut scene = Scene::new(gpu.device(), FORMAT, 32, [[0; 4]; 256]);
    let mut bad_food = HEALTH.to_vec();
    bad_food[6] = 21;
    for (last, result) in [
        (b"\x04\x40\x02{}".as_slice(), Ok(Event::Disconnect)),
        (b"\x03\x40\x02{", Err(Error::Wire(WireError::Packet))),
        (bad_food.as_slice(), Err(Error::Wire(WireError::Packet))),
    ] {
        let mut session = joined(&mut scene);
        update(&mut session, &mut scene);
        let frames = [last, HEALTH].concat();
        let mut input = frames.as_slice();
        assert_eq!(session.receive(&mut scene, &mut input), result);
        assert_eq!(session.vitals(), None);
        assert_eq!(session.receive(&mut scene, &mut input), Err(Error::Closed));
        assert_eq!(input, HEALTH);
    }
}
