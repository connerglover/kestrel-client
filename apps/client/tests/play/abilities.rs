//! An encrypted peer changes abilities while the observer has input focus.
use super::*;

fn abilities(flags: u8, walking_speed: f32) -> Vec<u8> {
    let mut body = vec![0x39, flags];
    body.extend(0.05_f32.to_be_bytes());
    body.extend(walking_speed.to_be_bytes());
    zipped(&body)
}

fn transcript() -> Vec<Vec<u8>> {
    vec![
        [flat_spawn(), zipped(&[0x09, 0]), abilities(0, 0.1)].concat(),
        abilities(0x06, 0.1), // May fly and is flying.
        abilities(0, 0.1),
        abilities(0, 0.),
        abilities(0, 0.1),
        zipped(BYE),
    ]
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_encrypted_abilities_revoke_capture_without_changing_the_observer_pose() {
    let mut gpu = Offscreen::new().unwrap();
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

    let offset = writes.lock().unwrap().len();
    let options = Options {
        observe: None,
        ..reconnect_options()
    };
    let (_, initial) = settle(&mut gpu, &mut session, now, &options);
    session
        .window_event(window, &WindowEvent::Focused(true))
        .unwrap();
    session.set_captured(true).unwrap();
    let forward = physical_press(KeyCode::KeyW);
    let select = physical_press(KeyCode::Digit9);
    for (stop, flags, speed) in [(1, 0x06, 0.1), (3, 0, 0.)] {
        // Even with capture, local input cannot predict motion or turn the camera.
        assert!(session.is_captured());
        session.keyboard_event(window, forward).unwrap();
        session.keyboard_event(window, select).unwrap();
        session
            .device_event(&DeviceEvent::MouseMotion { delta: (5., 1.) })
            .unwrap();
        let (_, presented) = settle(&mut gpu, &mut session, now, &options);
        assert_eq!(presented.pose, initial.pose);
        now += tick;
        assert_eq!(sample(&mut session, now), Step::Pending);
        assert_eq!(writes.lock().unwrap().len(), offset);
        assert_eq!(session.selected_slot().unwrap(), Some(0));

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
        assert_eq!(writes.lock().unwrap().len(), offset);

        // Restoration alone cannot recapture, and recapture sends no packets.
        phase.store(stop + 1, Ordering::Release);
        assert_eq!(next(&mut session, now), Event::Abilities);
        assert_eq!(session.abilities().unwrap(), Some(normal));
        assert_eq!(session.readiness(), Ok(Readiness::Ready));
        assert!(!session.is_captured());
        now += tick;
        assert_eq!(sample(&mut session, now), Step::Pending);
        assert_eq!(writes.lock().unwrap().len(), offset);
        session.set_captured(true).unwrap();
        assert!(session.is_captured());
        now += tick;
        assert_eq!(sample(&mut session, now), Step::Pending);
        assert_eq!(writes.lock().unwrap().len(), offset);
        assert_eq!(session.selected_slot().unwrap(), Some(0));
    }
    session.keyboard_event(window, select).unwrap();
    assert_eq!(sample(&mut session, now), Step::Pending);
    assert_eq!(writes.lock().unwrap().len(), offset);
    assert_eq!(session.selected_slot().unwrap(), Some(0));
    phase.store(5, Ordering::Release);
    assert_eq!(next(&mut session, now), Event::Disconnect);
    assert_eq!(session.abilities(), Err(Error::Closed));
}
