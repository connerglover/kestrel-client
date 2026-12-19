//! Primary clicks through the play window and an encrypted in-memory peer.
use super::*;
use winit::event::{DeviceId, ElementState, MouseButton};

pub(super) fn transcript() -> Vec<Vec<u8>> {
    // Sheep 300 at (8.5, 3.5, 11), 2.5 blocks ahead of the camera.
    let mut sheep = vec![0x0f, 0xac, 0x02, 91];
    for coordinate in [272_i32, 112, 352] {
        sheep.extend(coordinate.to_be_bytes());
    }
    sheep.extend([0; 9]); // Three angles and three velocity components.
    sheep.push(127);
    let wall = |state| zipped(&[&[0x23][..], &packed([8, 4, 9]), &[state]].concat());
    vec![
        flat_spawn(),
        zipped(&sheep),
        wall(16),
        wall(0),
        zipped(&[0x1c, 0xac, 0x02, 0, 32, 127]), // Invisible.
    ]
}

pub(super) fn left(state: ElementState) -> WindowEvent {
    WindowEvent::MouseInput {
        device_id: DeviceId::dummy(),
        state,
        button: MouseButton::Left,
    }
}

// A quick click may already have ended by the next poll.
pub(super) fn click<T: Read + Write>(session: &mut Viewport<T>, now: Instant) {
    for state in [ElementState::Pressed, ElementState::Released] {
        session
            .window_event(WindowId::dummy(), &left(state))
            .unwrap();
    }
    assert_eq!(sample(session, now), Step::Pending);
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_primary_click_attacks_the_visible_actor_once_and_only_swings_behind_stone() {
    use ElementState::{Pressed, Released};

    let mut gpu = Offscreen::new().unwrap();
    let window = WindowId::dummy();
    let base = tempfile::tempdir().unwrap();
    write_tile(base.path(), "blocks/stone", &[[255, 0, 0]]);
    let (mut account, phase, writes) = staged_fixture(transcript);
    let mut session = viewport::connect(
        window,
        gpu.device(),
        capture::FORMAT,
        Terrain::load(Some(base.path()), &[]).unwrap(),
        &mut account,
        Instant::now() + Duration::from_secs(15),
    )
    .unwrap();
    let now = Instant::now();
    assert!(matches!(next(&mut session, now), Event::Join(_)));
    assert_eq!(next(&mut session, now), Event::Correction);
    assert_eq!(next(&mut session, now), Event::Terrain);
    assert_eq!(sample(&mut session, now), Step::Pending);
    session
        .window_event(window, &WindowEvent::Focused(true))
        .unwrap();
    session.set_captured(true).unwrap();
    assert!(session.is_captured());
    let mut options = Options {
        eye_height: 1.25,
        observe: Some(([8, 2, 8], 300)),
        ..reconnect_options()
    };
    let center = |pixels: &[u8]| rgb(pixels, [WIDTH / 2, HEIGHT / 2, 1, 1]);
    let (empty, start) = settle(&mut gpu, &mut session, now, &options);
    assert!(start.observation.is_none());
    phase.store(1, Ordering::Release);
    assert_eq!(next(&mut session, now), Event::Object);
    let swing = zipped(&[0x0a]);
    let hit = [swing.clone(), zipped(&[0x02, 0xac, 0x02, 1])].concat();
    let mut offset = writes.lock().unwrap().len();
    let mut check = |expected: &[u8]| {
        let bytes = writes.lock().unwrap();
        assert_eq!(&bytes[offset..], expected);
        offset = bytes.len();
    };

    // The sheep has arrived but is not on screen yet. Holding through the
    // first present must not turn this press into a delayed attack.
    session.window_event(window, &left(Pressed)).unwrap();
    assert_eq!(sample(&mut session, now), Step::Pending);
    check(&[]);
    let (visible, frame) = settle(&mut gpu, &mut session, now, &options);
    let seen = frame.observation.unwrap();
    assert_eq!(seen.state, 16);
    assert_ne!(center(&visible), center(&empty));
    assert!(center(&visible)[1] > 100);
    for (state, expected) in [
        (Pressed, &[][..]),
        (Released, &[]),
        (Pressed, hit.as_slice()),
        (Pressed, &[]),
        (Released, &[]),
    ] {
        session.window_event(window, &left(state)).unwrap();
        assert_eq!(sample(&mut session, now), Step::Pending);
        check(expected);
    }

    // The sheep still exists, but the center pixel now belongs to the wall.
    phase.store(2, Ordering::Release);
    assert_eq!(next(&mut session, now), Event::Terrain);
    let (blocked, frame) = settle(&mut gpu, &mut session, now, &options);
    let behind = frame.observation.unwrap();
    assert_eq!(behind.entity_revision, seen.entity_revision);
    assert!(behind.section_revision > seen.section_revision);
    let pixel = center(&blocked);
    assert!(pixel[0] > 100 && pixel[1..] == [0, 0]);
    click(&mut session, now);
    check(&swing);

    // Removing the obstruction in CPU state alone does not permit a hit.
    phase.store(3, Ordering::Release);
    assert_eq!(next(&mut session, now), Event::Terrain);
    options.sections = 0;
    let (_, pending) = draw(&mut gpu, &mut session, now, &options);
    assert!(pending.unwrap().unwrap().sections.pending > 0);
    click(&mut session, now);
    check(&[]);
    options.sections = 8;
    let (clear, restored) = settle(&mut gpu, &mut session, now, &options);
    assert_eq!(center(&clear), center(&visible));
    let uncovered = restored.observation.unwrap();
    assert_eq!(uncovered.entity_revision, seen.entity_revision);
    assert!(uncovered.section_revision > behind.section_revision);
    click(&mut session, now);
    check(&hit);

    // The same actor remains tracked, but no longer appears in the frame.
    phase.store(4, Ordering::Release);
    assert_eq!(next(&mut session, now), Event::Object);
    let (hidden, final_frame) = settle(&mut gpu, &mut session, now, &options);
    assert!(final_frame.observation.is_none());
    assert_eq!(center(&hidden), center(&empty));
    click(&mut session, now);
    check(&swing);
    session.close().unwrap();
}
