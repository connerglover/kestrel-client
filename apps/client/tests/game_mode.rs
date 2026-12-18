//! Authored protocol 47 frames. Exercise one session without network access.

use kestrel_client::{
    Error,
    play::{Event, Readiness, Session},
};
use kestrel_protocol::{Error as WireError, framing::Framing};
use kestrel_scene::session::Scene;
use kestrel_studio::capture::{FORMAT, Offscreen};

fn receive(session: &mut Session, scene: &mut Scene, mut frame: &[u8]) -> Event {
    let event = session.receive(scene, &mut frame).unwrap();
    assert!(frame.is_empty());
    event
}

fn joined(scene: &mut Scene, mode: u8) -> Session {
    let mut session = Session::new(scene, Framing::default());
    assert_eq!(session.game_mode(), None);
    let mut join = *b"\x0f\x01\0\0\0\x42\0\0\x01\x02\x04flat\0";
    join[6] = 0x08 | mode;
    assert!(matches!(
        receive(&mut session, scene, &join),
        Event::Join(info) if info.hardcore && info.game_mode == mode
    ));
    assert_eq!(session.game_mode(), Some(mode));
    session
}

fn position(session: &mut Session, scene: &mut Scene) {
    let mut frame = vec![34, 8];
    for coordinate in [0.5_f64, 1., 0.5] {
        frame.extend(coordinate.to_be_bytes());
    }
    frame.extend([0; 9]);
    assert_eq!(receive(session, scene, &frame), Event::Correction);
    assert!(session.take_reply(scene).unwrap().is_some());
}

fn change(reason: u8, value: f32) -> Vec<u8> {
    let mut frame = vec![6, 0x2b, reason];
    frame.extend(value.to_be_bytes());
    frame
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_spectator_restricts_supported_footing_only_after_a_complete_change() {
    let gpu = Offscreen::rgba8(true).unwrap();
    let mut scene = Scene::new(gpu.device(), FORMAT, 32, [[0; 4]; 256]);
    let mut session = joined(&mut scene, 0);
    // Full skylit column with one solid block at the origin.
    let mut column = vec![0x8d, 0x62, 0x26, 1, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 16];
    column.resize(2 + 13 + 12_288 + 256, 0);
    assert_eq!(receive(&mut session, &mut scene, &column), Event::Terrain);
    position(&mut session, &mut scene);
    assert_eq!(session.readiness(), Readiness::Ready);
    let pose = session.pose();

    let frame = change(3, 3.);
    let (mut head, mut tail) = frame.split_at(frame.len() - 1);
    assert_eq!(session.ingest(&mut scene, &mut head), Ok(None));
    assert!(head.is_empty());
    assert_eq!(session.game_mode(), Some(0));
    assert_eq!(session.readiness(), Readiness::Ready);
    assert_eq!(
        session.ingest(&mut scene, &mut tail),
        Ok(Some(Event::GameMode))
    );
    assert!(tail.is_empty());
    assert_eq!(session.game_mode(), Some(3));
    assert_eq!(session.readiness(), Readiness::Unsupported);

    // A different reason carrying an otherwise valid mode cannot restore walking.
    assert_eq!(
        receive(&mut session, &mut scene, &change(7, 1.)),
        Event::Unsupported(0x2b)
    );
    assert_eq!(session.game_mode(), Some(3));
    assert_eq!(session.readiness(), Readiness::Unsupported);
    assert_eq!(
        receive(&mut session, &mut scene, &change(3, 2.)),
        Event::GameMode
    );
    assert_eq!(session.game_mode(), Some(2));
    assert_eq!(session.readiness(), Readiness::Ready);
    assert_eq!(session.pose(), pose);
    assert_eq!(session.take_reply(&scene), Ok(None));

    for (dimension, mode) in [(0_i32, 3), (-1, 1)] {
        let mut respawn = *b"\x0c\x07\0\0\0\0\x01\0\x04flat";
        respawn[2..6].copy_from_slice(&dimension.to_be_bytes());
        respawn[7] = mode;
        assert_eq!(receive(&mut session, &mut scene, &respawn), Event::Respawn);
        assert_eq!(session.dimension(), Some(dimension));
        assert_eq!(session.game_mode(), Some(mode));
        assert_eq!(session.readiness(), Readiness::WaitingPosition);
        position(&mut session, &mut scene);
        let expected = if dimension == 0 {
            Readiness::Unsupported
        } else {
            Readiness::WaitingTerrain
        };
        assert_eq!(session.readiness(), expected);
    }
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_disconnect_or_invalid_mode_retires_state_before_the_next_frame() {
    let gpu = Offscreen::rgba8(true).unwrap();
    let mut scene = Scene::new(gpu.device(), FORMAT, 32, [[0; 4]; 256]);
    for (last, expected) in [
        (b"\x04\x40\x02{}".to_vec(), Ok(Event::Disconnect)),
        (change(3, 1.5), Err(Error::Wire(WireError::Packet))),
        (change(3, f32::NAN), Err(Error::Wire(WireError::Packet))),
        (change(3, 4.), Err(Error::Wire(WireError::Packet))),
        (
            vec![5, 0x2b, 3, 0, 0, 0],
            Err(Error::Wire(WireError::FrameSize)),
        ),
    ] {
        let mut session = joined(&mut scene, 3);
        let following = change(3, 0.);
        let frames = [last.as_slice(), &following].concat();
        let mut input = frames.as_slice();
        assert_eq!(session.receive(&mut scene, &mut input), expected);
        assert_eq!(session.game_mode(), None);
        assert_eq!(input, following.as_slice());
        assert_eq!(session.receive(&mut scene, &mut input), Err(Error::Closed));
        assert_eq!(input, following.as_slice());
    }
}
