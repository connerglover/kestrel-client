//! An encrypted in-memory peer changes abilities between focused walk samples.
use super::*;

fn abilities(flags: u8, walking_speed: f32) -> Vec<u8> {
    let mut body = vec![0x39, flags];
    body.extend(0.05_f32.to_be_bytes());
    body.extend(walking_speed.to_be_bytes());
    zipped(&body)
}

fn transcript() -> Vec<Vec<u8>> {
    vec![
        [
            frame(&[3, 0]),
            zipped(SUCCESS),
            zipped(JOIN),
            zipped(&correction([8.5, 3., 8.5], 0., 0)),
            walk::column(0, Some(16)),
            zipped(&[0x09, 0]),
            abilities(0, 0.1),
        ]
        .concat(),
        abilities(0x06, 0.1), // May fly and is flying.
        abilities(0, 0.1),
        abilities(0, 0.),
        abilities(0, 0.1),
        zipped(BYE),
    ]
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_encrypted_abilities_interrupt_walking_and_require_fresh_input() {
    let gpu = Offscreen::new().unwrap();
    let window = WindowId::dummy();
    let (mut account, phase, writes) = staged_fixture(transcript);
    let mut session = viewport::connect(
        window,
        gpu.device(),
        capture::FORMAT,
        Terrain::load(None, &[]).unwrap(),
        &mut account,
        Instant::now() + Duration::from_secs(15),
    )
    .unwrap();
    let mut now = Instant::now();
    let tick = Duration::from_millis(50);
    assert!(matches!(next(&mut session, now), Event::Join(_)));
    assert_eq!(next(&mut session, now), Event::Correction);
    assert_eq!(next(&mut session, now), Event::Terrain);
    assert_eq!(next(&mut session, now), Event::HeldItem);
    assert_eq!(session.abilities().unwrap(), None);
    assert_eq!(next(&mut session, now), Event::Abilities);
    let normal = session.abilities().unwrap().unwrap();
    assert_eq!((normal.flags, normal.walking_speed), (0, 0.1));
    assert_eq!(sample(&mut session, now), Step::Pending);

    let mut offset = writes.lock().unwrap().len();
    let mut expect = |bytes: &[u8]| {
        let written = writes.lock().unwrap();
        assert_eq!(&written[offset..], bytes);
        offset = written.len();
    };
    session
        .window_event(window, &WindowEvent::Focused(true))
        .unwrap();
    session.set_captured(true).unwrap();
    let forward = physical_press(KeyCode::KeyW);
    let select = physical_press(KeyCode::Digit9);
    let mut z = 8.5;
    for (stop, flags, speed) in [(1, 0x06, 0.1), (3, 0, 0.)] {
        // Each interruption must follow an actual position packet.
        assert!(session.is_captured());
        session.keyboard_event(window, forward).unwrap();
        now += tick;
        assert_eq!(sample(&mut session, now), Step::Pending);
        z += 0.1;
        let mut position = vec![4];
        position.extend([8.5_f64, 3., z].into_iter().flat_map(f64::to_be_bytes));
        position.push(1);
        expect(&zipped(&position));

        // Hold W, queue a slot change and turn before the peer intervenes.
        session.keyboard_event(window, select).unwrap();
        session
            .device_event(&DeviceEvent::MouseMotion { delta: (5., 1.) })
            .unwrap();
        phase.store(stop, Ordering::Release);
        assert_eq!(next(&mut session, now), Event::Abilities);
        let current = session.abilities().unwrap().unwrap();
        assert_eq!((current.flags, current.walking_speed), (flags, speed));
        assert_eq!(session.readiness(), Ok(Readiness::Unsupported));
        assert!(!session.is_captured());
        session.set_captured(true).unwrap();
        assert!(!session.is_captured());
        session.keyboard_event(window, forward).unwrap();
        session.keyboard_event(window, select).unwrap();
        now += tick;
        assert_eq!(sample(&mut session, now), Step::Pending);
        expect(&[]);

        // Restoration alone must not resume any input. Even after explicit
        // recapture the only permitted packet here is stationary ground.
        phase.store(stop + 1, Ordering::Release);
        assert_eq!(next(&mut session, now), Event::Abilities);
        assert_eq!(session.abilities().unwrap(), Some(normal));
        assert_eq!(session.readiness(), Ok(Readiness::Ready));
        assert!(!session.is_captured());
        now += tick;
        assert_eq!(sample(&mut session, now), Step::Pending);
        expect(&[]);
        session.set_captured(true).unwrap();
        assert!(session.is_captured());
        now += tick;
        assert_eq!(sample(&mut session, now), Step::Pending);
        expect(&zipped(&[3, 1]));
        assert_eq!(session.selected_slot().unwrap(), Some(0));
    }
    session.keyboard_event(window, select).unwrap();
    assert_eq!(sample(&mut session, now), Step::Pending);
    expect(&zipped(&[0x09, 0, 8]));
    assert_eq!(session.selected_slot().unwrap(), Some(8));
    phase.store(5, Ordering::Release);
    assert_eq!(next(&mut session, now), Event::Disconnect);
    assert_eq!(session.abilities(), Err(Error::Closed));
}
