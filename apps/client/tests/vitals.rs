//! Authored protocol 47 frames exercising public play state. No live session.

use kestrel_client::{
    Error,
    play::{Event, Readiness, Session},
};
use kestrel_protocol::{Error as WireError, framing::Framing, vitals::Vitals};
use kestrel_scene::session::Scene;
use kestrel_studio::capture::{FORMAT, Offscreen};

const JOIN: &[u8] = b"\x0f\x01\0\0\0\x42\0\0\x01\x02\x04flat\0";
const HEALTH: &[u8] = &[10, 6, 0x41, 0xac, 0, 0, 17, 0x40, 0x90, 0, 0];
const DEATH: &[u8] = &[10, 6, 0, 0, 0, 0, 17, 0x40, 0x90, 0, 0];
const VELOCITY: &[u8] = &[8, 0x12, 0x42, 0xff, 0xff, 0, 0, 0, 0];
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

fn receive(session: &mut Session, scene: &mut Scene, mut input: &[u8]) -> Event {
    let event = session.receive(scene, &mut input).unwrap();
    assert!(input.is_empty());
    event
}

fn update(session: &mut Session, scene: &mut Scene) {
    assert_eq!(receive(session, scene, HEALTH), Event::Vitals);
    assert_eq!(session.vitals(), Some(ALIVE));
}

fn correction(feet: [f64; 3], yaw: f32, flags: u8) -> Vec<u8> {
    let mut correction = vec![34, 8];
    for coordinate in feet {
        correction.extend(coordinate.to_be_bytes());
    }
    correction.extend(yaw.to_be_bytes());
    correction.extend([0, 0, 0, 0, flags]);
    correction
}

fn correct(session: &mut Session, scene: &mut Scene, feet: [f64; 3]) {
    assert_eq!(
        receive(session, scene, &correction(feet, 0., 0)),
        Event::Correction
    );
    assert_eq!(session.pose().unwrap().feet, feet);
    assert!(session.take_reply(scene).unwrap().is_some());
}

fn respawn(session: &mut Session, scene: &mut Scene, dimension: i32) {
    let mut frame = *b"\x0c\x07\0\0\0\0\x01\0\x04flat";
    frame[2..6].copy_from_slice(&dimension.to_be_bytes());
    assert_eq!(receive(session, scene, &frame), Event::Respawn);
    assert_eq!(session.dimension(), Some(dimension));
}

fn explosion(z_motion: f32) -> Vec<u8> {
    let mut frame = vec![36, 0x27];
    for value in [1_f32, 64., -2., 3.] {
        frame.extend(value.to_be_bytes());
    }
    frame.extend([0, 0, 0, 1, 1, 0xff, 2]); // One affected block at [2, 63, 0], outside known terrain.
    frame.extend([0; 8]);
    frame.extend(z_motion.to_be_bytes());
    frame
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_only_local_nonzero_motion_requires_a_new_server_position() {
    let gpu = Offscreen::rgba8(true).unwrap();
    let mut scene = Scene::new(gpu.device(), FORMAT, 32, [[0; 4]; 256]);
    let mut session = joined(&mut scene);
    let check_neutral = |session: &mut Session, scene: &mut Scene, expected| {
        let mut remote = VELOCITY.to_vec();
        remote[2] = 0x43;
        for (frame, event) in [
            (remote, Event::Unsupported(0x12)),
            (vec![8, 0x12, 0x42, 0, 0, 0, 0, 0, 0], Event::Object),
            (explosion(-0.), Event::Terrain),
        ] {
            assert_eq!(receive(session, scene, &frame), event);
            assert_eq!(session.readiness(), expected);
        }
        assert_eq!(session.view().biome(2, 0), None);
        assert_eq!(session.view().state([2, 63, 0]), None);
    };
    correct(&mut session, &mut scene, [0.5, 64., -2.]);
    check_neutral(&mut session, &mut scene, Readiness::WaitingTerrain);
    for impulse in [VELOCITY.to_vec(), explosion(-0.125)] {
        let pose = session.pose();
        let (mut head, tail) = impulse.split_at(impulse.len() - 1);
        assert_eq!(session.ingest(&mut scene, &mut head), Ok(None));
        assert_eq!(session.readiness(), Readiness::WaitingTerrain);
        assert_eq!(receive(&mut session, &mut scene, tail), Event::Impulse);
        assert_eq!(session.readiness(), Readiness::WaitingCorrection);
        check_neutral(&mut session, &mut scene, Readiness::WaitingCorrection);
        update(&mut session, &mut scene);
        assert_eq!(session.readiness(), Readiness::WaitingCorrection);
        assert_eq!(session.pose(), pose);
        assert_eq!(session.take_reply(&scene), Ok(None));
        correct(&mut session, &mut scene, [1.5, 64., -2.]);
        assert_eq!(session.readiness(), Readiness::WaitingTerrain);
    }
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_impulse_invalidates_relative_coordinates_but_preserves_relative_yaw() {
    let gpu = Offscreen::rgba8(true).unwrap();
    let mut scene = Scene::new(gpu.device(), FORMAT, 32, [[0; 4]; 256]);
    for flags in [1, 2, 4, 7, 8] {
        let mut session = joined(&mut scene);
        let initial = correction([1., 64., 1.], 45., 0);
        assert_eq!(
            receive(&mut session, &mut scene, &initial),
            Event::Correction
        );
        assert!(session.take_reply(&scene).unwrap().is_some());
        assert_eq!(receive(&mut session, &mut scene, VELOCITY), Event::Impulse);
        let feet = [2., 64., -1.];
        let next = correction(feet, -15., flags);
        let result = session.receive(&mut scene, &mut next.as_slice());
        if flags == 8 {
            assert_eq!(result, Ok(Event::Correction));
            let pose = session.pose().unwrap();
            assert_eq!(pose.feet, feet);
            assert_eq!(pose.yaw, 30.);
            assert_eq!(session.readiness(), Readiness::WaitingTerrain);
            assert!(session.take_reply(&scene).unwrap().is_some());
        } else {
            assert_eq!(result, Err(Error::Phase));
            assert_eq!(session.pose(), None);
            assert_eq!(session.take_reply(&scene), Err(Error::Closed));
        }
    }
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_death_overrides_impulses_until_same_or_new_world_respawn() {
    let gpu = Offscreen::rgba8(true).unwrap();
    let mut scene = Scene::new(gpu.device(), FORMAT, 32, [[0; 4]; 256]);
    let mut session = joined(&mut scene);
    for dimension in [0, -1] {
        correct(&mut session, &mut scene, [1., 64.5, -2.]);
        assert_eq!(session.readiness(), Readiness::Unsupported);
        assert_eq!(receive(&mut session, &mut scene, VELOCITY), Event::Impulse);
        assert_eq!(session.readiness(), Readiness::WaitingCorrection);
        assert_eq!(receive(&mut session, &mut scene, DEATH), Event::Vitals);
        assert_eq!(session.readiness(), Readiness::Dead);
        assert_eq!(
            receive(&mut session, &mut scene, &explosion(0.5)),
            Event::Impulse
        );
        assert_eq!(session.readiness(), Readiness::Dead);
        respawn(&mut session, &mut scene, dimension);
        assert_eq!(session.readiness(), Readiness::WaitingPosition);
        correct(&mut session, &mut scene, [1., 64., -2.]);
        assert_eq!(session.readiness(), Readiness::WaitingTerrain);
    }
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_only_respawn_clears_death_despite_recovery_and_correction() {
    let gpu = Offscreen::rgba8(true).unwrap();
    let mut scene = Scene::new(gpu.device(), FORMAT, 32, [[0; 4]; 256]);
    let mut session = joined(&mut scene);
    assert_eq!(session.readiness(), Readiness::WaitingPosition);
    correct(&mut session, &mut scene, [0.5, 64., -2.]);
    for dimension in [0_i32, -1] {
        assert_eq!(session.readiness(), Readiness::WaitingTerrain);
        assert_eq!(receive(&mut session, &mut scene, DEATH), Event::Vitals);
        assert_eq!(session.readiness(), Readiness::Dead);
        update(&mut session, &mut scene);
        assert_eq!(session.readiness(), Readiness::Dead);
        // Even a new unsupported position must leave respawn input available.
        correct(&mut session, &mut scene, [1., 64.5, -2.]);
        assert_eq!(session.readiness(), Readiness::Dead);

        respawn(&mut session, &mut scene, dimension);
        assert_eq!(session.readiness(), Readiness::WaitingPosition);
        update(&mut session, &mut scene);
        assert_eq!(session.readiness(), Readiness::WaitingPosition);
        correct(&mut session, &mut scene, [2., 64., -2.]);
        assert_eq!(session.readiness(), Readiness::WaitingTerrain);
    }
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_vitals_replace_atomically_and_death_keeps_the_server_pose() {
    let gpu = Offscreen::rgba8(true).unwrap();
    let mut scene = Scene::new(gpu.device(), FORMAT, 32, [[0; 4]; 256]);
    let mut session = joined(&mut scene);
    update(&mut session, &mut scene);
    correct(&mut session, &mut scene, [0.5, 64., -2.]);
    let pose = session.pose().unwrap();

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
        assert_eq!(session.readiness(), Readiness::Dead);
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
        respawn(&mut session, &mut scene, dimension);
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
    let bad_motion = explosion(f32::NAN);
    for (last, result) in [
        (b"\x04\x40\x02{}".as_slice(), Ok(Event::Disconnect)),
        (b"\x03\x40\x02{", Err(Error::Wire(WireError::Packet))),
        (bad_food.as_slice(), Err(Error::Wire(WireError::Packet))),
        (&[3, 0x12, 0x42, 1], Err(Error::Wire(WireError::FrameSize))),
        (bad_motion.as_slice(), Err(Error::Wire(WireError::Packet))),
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
