//! Clientbound protocol 47 fixtures only. No account, network or live input.

use kestrel_client::{
    Error,
    play::{Event, Readiness, Session},
};
use kestrel_protocol::{Error as WireError, abilities::Abilities, framing::Framing};
use kestrel_scene::session::Scene;
use kestrel_studio::capture::{FORMAT, Offscreen};

fn receive(session: &mut Session, scene: &mut Scene, mut frame: &[u8]) -> Event {
    let event = session.receive(scene, &mut frame).unwrap();
    assert!(frame.is_empty());
    event
}

fn joined(scene: &mut Scene) -> Session {
    let mut session = Session::new(scene, Framing::default());
    let join = b"\x0f\x01\0\0\0\x42\0\0\x01\x02\x04flat\0";
    assert!(matches!(receive(&mut session, scene, join), Event::Join(_)));
    assert_eq!(session.abilities(), None);
    session
}

fn abilities(flags: u8, walking_speed: f32) -> Vec<u8> {
    let mut frame = vec![10, 0x39, flags];
    frame.extend(0.05_f32.to_be_bytes());
    frame.extend(walking_speed.to_be_bytes());
    frame
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_flight_and_zero_speed_suspend_ground_readiness_until_replaced() {
    let gpu = Offscreen::rgba8(true).unwrap();
    let mut scene = Scene::new(gpu.device(), FORMAT, 32, [[0; 4]; 256]);
    let mut session = joined(&mut scene);
    // Bulk column (0,0), section zero, one supporting stone at the origin.
    let mut column = vec![0x8d, 0x62, 0x26, 1, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1];
    column.resize(column.len() + 12_288 + 256, 0);
    column[15] = 16;
    assert_eq!(receive(&mut session, &mut scene, &column), Event::Terrain);
    let mut correction = vec![34, 8];
    for coordinate in [0.5_f64, 1., 0.5] {
        correction.extend(coordinate.to_be_bytes());
    }
    correction.extend([0; 9]);
    assert_eq!(
        receive(&mut session, &mut scene, &correction),
        Event::Correction
    );
    assert!(session.take_reply(&scene).unwrap().is_some());
    let pose = session.pose();
    assert_eq!(session.readiness(), Readiness::Ready);

    for (flags, walking_speed, expected) in [
        (0x04, 0.1, Readiness::Ready), // Permission to fly, still grounded.
        (0x06, 0.1, Readiness::Unsupported),
        (0, 0.1, Readiness::Ready),
        (0, 0., Readiness::Unsupported),
        (0, 0.1, Readiness::Ready),
    ] {
        let previous = (session.abilities(), session.readiness());
        let frame = abilities(flags, walking_speed);
        let (mut head, tail) = frame.split_at(frame.len() - 1);
        assert_eq!(session.ingest(&mut scene, &mut head), Ok(None));
        assert!(head.is_empty());
        assert_eq!((session.abilities(), session.readiness()), previous);
        assert_eq!(receive(&mut session, &mut scene, tail), Event::Abilities);
        assert_eq!(
            session.abilities(),
            Some(Abilities {
                flags,
                flying_speed: 0.05,
                walking_speed,
            })
        );
        assert_eq!(session.readiness(), expected);
        assert_eq!(session.pose(), pose);
        assert_eq!(session.take_reply(&scene), Ok(None));
    }

    // A capability change neither resolves server motion nor replaces death.
    let impulse = [8, 0x12, 0x42, 0, 1, 0, 0, 0, 0];
    assert_eq!(receive(&mut session, &mut scene, &impulse), Event::Impulse);
    assert_eq!(
        receive(&mut session, &mut scene, &abilities(6, 0.1)),
        Event::Abilities
    );
    assert_eq!(session.readiness(), Readiness::WaitingCorrection);
    let death = [10, 6, 0, 0, 0, 0, 17, 0, 0, 0, 0];
    assert_eq!(receive(&mut session, &mut scene, &death), Event::Vitals);
    assert_eq!(session.readiness(), Readiness::Dead);
    assert_eq!(
        receive(&mut session, &mut scene, &abilities(0, 0.1)),
        Event::Abilities
    );
    assert_eq!(session.readiness(), Readiness::Dead);
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_both_respawn_paths_discard_the_old_abilities() {
    let gpu = Offscreen::rgba8(true).unwrap();
    let mut scene = Scene::new(gpu.device(), FORMAT, 32, [[0; 4]; 256]);
    let mut session = joined(&mut scene);
    for dimension in [0_i32, -1] {
        assert_eq!(
            receive(&mut session, &mut scene, &abilities(6, 0.1)),
            Event::Abilities
        );
        assert_eq!(session.readiness(), Readiness::WaitingPosition);
        assert!(session.abilities().unwrap().flying());
        let mut respawn = *b"\x0c\x07\0\0\0\0\x01\0\x04flat";
        respawn[2..6].copy_from_slice(&dimension.to_be_bytes());
        assert_eq!(receive(&mut session, &mut scene, &respawn), Event::Respawn);
        assert_eq!(session.abilities(), None);
        assert_eq!(session.readiness(), Readiness::WaitingPosition);
    }
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_disconnect_and_malformed_updates_retire_the_ability_state_and_stream() {
    let gpu = Offscreen::rgba8(true).unwrap();
    let mut scene = Scene::new(gpu.device(), FORMAT, 32, [[0; 4]; 256]);
    let valid = abilities(4, 0.1);
    for (last, result) in [
        (b"\x04\x40\x02{}".to_vec(), Ok(Event::Disconnect)),
        (abilities(6, f32::NAN), Err(Error::Wire(WireError::Packet))),
        (vec![10, 0x39, 6], Err(Error::Wire(WireError::FrameSize))),
    ] {
        let mut session = joined(&mut scene);
        assert_eq!(receive(&mut session, &mut scene, &valid), Event::Abilities);
        assert!(session.abilities().is_some());
        let mut input = last.as_slice();
        assert_eq!(session.receive(&mut scene, &mut input), result);
        assert_eq!(session.abilities(), None);
        assert_eq!(session.dimension(), None);
        assert_eq!(session.take_reply(&scene), Err(Error::Closed));
        let mut next = valid.as_slice();
        assert_eq!(session.receive(&mut scene, &mut next), Err(Error::Closed));
        assert_eq!(next, valid.as_slice());
    }
}
