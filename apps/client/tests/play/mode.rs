//! Server game mode transitions during a captured, encrypted flat-ground walk.
use super::*;

fn transcript() -> Vec<Vec<u8>> {
    let change = |reason: u8, value: f32| {
        let mut body = vec![0x2b, reason];
        body.extend(value.to_be_bytes());
        zipped(&body)
    };
    vec![
        flat_spawn(),
        // Rain level and an unsupported reason share the game mode packet ID.
        [change(7, 0.625), change(5, 0.0)].concat(),
        change(3, 3.0), // Spectator.
        change(3, 0.0), // Survival.
        zipped(BYE),
    ]
}

fn position(z: f64) -> Vec<u8> {
    let mut body = vec![4];
    body.extend([8.5, 3., z].into_iter().flat_map(f64::to_be_bytes));
    body.push(1);
    zipped(&body)
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_host_invalidates_previously_presented_frame_on_transient_restrictions() {
    fn changes() -> Vec<Vec<u8>> {
        let mode = transcript();
        let flight = |flags| zipped(&[0x39, flags, 0x3d, 0x4c, 0xcc, 0xcd, 0x3d, 0xcc, 0xcc, 0xcd]);
        vec![
            flat_spawn(),
            mode[1].clone(),
            mode[2..=3].concat(),
            [flight(6), flight(4)].concat(),
            [zipped(&[0x43, 99]), zipped(&[0x43, 0x42])].concat(),
        ]
    }
    let gpu = Offscreen::new().unwrap();
    let window = WindowId::dummy();
    let (mut account, phase, _) = staged_fixture(changes);
    let mut session = viewport::connect(
        window,
        gpu.device(),
        capture::FORMAT,
        Terrain::load(None, &[]).unwrap(),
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
    for index in 1..=4 {
        session.set_captured(true).unwrap();
        assert!(session.is_captured());
        phase.store(index, Ordering::Release);
        drain_edits(&mut session, index != 1);
        assert_eq!(session.readiness(), Ok(Readiness::Ready));
        assert_eq!(session.is_captured(), index == 1);
    }
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_encrypted_spectator_interrupts_held_walk_until_fresh_capture_and_press() {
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
    assert_eq!(sample(&mut session, now), Step::Pending);
    let offset = writes.lock().unwrap().len();
    session
        .window_event(window, &WindowEvent::Focused(true))
        .unwrap();
    session.set_captured(true).unwrap();
    let forward = physical_press(KeyCode::KeyW);
    session.keyboard_event(window, forward).unwrap();

    // Unrelated changes leave the original press and capture intact.
    phase.store(1, Ordering::Release);
    for event in [Event::Weather, Event::Unsupported(0x2b)] {
        assert_eq!(next(&mut session, now), event);
        assert_eq!(session.game_mode(), Ok(Some(0)));
        assert_eq!(session.readiness(), Ok(Readiness::Ready));
        assert!(session.is_captured());
    }
    now += tick;
    assert_eq!(sample(&mut session, now), Step::Pending);
    assert_eq!(&writes.lock().unwrap()[offset..], position(8.6));

    // A mode change available at the next movement deadline wins over W.
    let offset = writes.lock().unwrap().len();
    phase.store(2, Ordering::Release);
    now += tick;
    assert_eq!(next(&mut session, now), Event::GameMode);
    assert_eq!(session.game_mode(), Ok(Some(3)));
    assert_eq!(session.readiness(), Ok(Readiness::Unsupported));
    assert!(!session.is_captured());
    assert_eq!(sample(&mut session, now), Step::Pending);
    session.keyboard_event(window, forward).unwrap();
    now += tick;
    assert_eq!(sample(&mut session, now), Step::Pending);
    assert_eq!(writes.lock().unwrap().len(), offset);

    phase.store(3, Ordering::Release);
    assert_eq!(next(&mut session, now), Event::GameMode);
    assert_eq!(session.game_mode(), Ok(Some(0)));
    assert_eq!(session.readiness(), Ok(Readiness::Ready));
    assert!(!session.is_captured());
    session.keyboard_event(window, forward).unwrap();
    now += tick;
    assert_eq!(sample(&mut session, now), Step::Pending);
    assert_eq!(writes.lock().unwrap().len(), offset);

    session.set_captured(true).unwrap();
    assert!(session.is_captured());
    now += tick;
    assert_eq!(sample(&mut session, now), Step::Pending);
    assert_eq!(&writes.lock().unwrap()[offset..], zipped(&[3, 1]));
    let offset = writes.lock().unwrap().len();
    session.keyboard_event(window, forward).unwrap();
    now += tick;
    assert_eq!(sample(&mut session, now), Step::Pending);
    assert_eq!(&writes.lock().unwrap()[offset..], position(8.6 + 0.1));
    phase.store(4, Ordering::Release);
    assert_eq!(next(&mut session, now), Event::Disconnect);
    assert_eq!(session.game_mode(), Err(Error::Closed));
}
