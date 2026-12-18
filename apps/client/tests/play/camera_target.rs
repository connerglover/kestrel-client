//! A position correction concerns the player even while the camera is elsewhere.
use super::*;

const LOCAL: u8 = 0x42; // JOIN's entity ID
const CORRECTED: [f64; 3] = [8.5, 3., 9.5];

fn transcript() -> Vec<Vec<u8>> {
    vec![
        [
            frame(&[3, 0]),
            zipped(SUCCESS),
            zipped(JOIN),
            zipped(&correction([8.5, 3., 8.5], 0., 0)),
            walk::column(0, Some(16)),
        ]
        .concat(),
        zipped(&[0x43, 0xac, 0x02]), // Target 300 has no actor snapshot.
        zipped(&correction(CORRECTED, 0., 0)),
        zipped(&[0x43, LOCAL]),
        zipped(BYE),
    ]
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_camera_switch_requires_local_target_and_fresh_capture_after_correction() {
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
    let local = Some(i32::from(LOCAL));
    assert_eq!(session.camera_target(), Ok(None));
    assert!(matches!(next(&mut session, now), Event::Join(_)));
    assert_eq!(session.camera_target(), Ok(local));
    assert_eq!(next(&mut session, now), Event::Correction);
    assert_eq!(next(&mut session, now), Event::Terrain);
    assert_eq!(sample(&mut session, now), Step::Pending);
    assert_eq!(session.readiness(), Ok(Readiness::Ready));
    let offset = writes.lock().unwrap().len();
    session
        .window_event(window, &WindowEvent::Focused(true))
        .unwrap();
    session.set_captured(true).unwrap();
    assert!(session.is_captured());
    let forward = physical_press(KeyCode::KeyW);
    session.keyboard_event(window, forward).unwrap();
    session
        .keyboard_event(window, physical_press(KeyCode::Digit8))
        .unwrap();

    // The remote target revokes input before the next movement sample.
    phase.store(1, Ordering::Release);
    assert_eq!(next(&mut session, now), Event::Camera);
    assert!(!session.is_captured());
    assert_eq!(session.camera_target(), Ok(Some(300)));
    assert_eq!(session.readiness(), Ok(Readiness::Unsupported));
    now += tick;
    assert_eq!(sample(&mut session, now), Step::Pending);
    assert_eq!(writes.lock().unwrap().len(), offset);

    // Acknowledge the player's position without implicitly taking control.
    phase.store(2, Ordering::Release);
    assert_eq!(next(&mut session, now), Event::Correction);
    assert_eq!(session.camera_target(), Ok(Some(300)));
    assert_eq!(session.readiness(), Ok(Readiness::Unsupported));
    session.set_captured(true).unwrap();
    assert!(!session.is_captured());
    session.keyboard_event(window, forward).unwrap();
    now += tick;
    assert_eq!(sample(&mut session, now), Step::Pending);
    let mut ack = correction(CORRECTED, 0., 0);
    ack[0] = 6;
    let mut expected = zipped(&ack);
    assert_eq!(&writes.lock().unwrap()[offset..], expected);

    phase.store(3, Ordering::Release);
    assert_eq!(next(&mut session, now), Event::Camera);
    assert_eq!(session.camera_target(), Ok(local));
    assert_eq!(session.readiness(), Ok(Readiness::Ready));
    assert!(!session.is_captured());
    session.keyboard_event(window, forward).unwrap();
    now += tick;
    assert_eq!(sample(&mut session, now), Step::Pending);
    assert_eq!(&writes.lock().unwrap()[offset..], expected);

    // Recapture alone sends only the idle sample. A fresh key moves from
    // the corrected position, with no stale hotbar selection or held key.
    session.set_captured(true).unwrap();
    assert!(session.is_captured());
    now += tick;
    assert_eq!(sample(&mut session, now), Step::Pending);
    expected.extend(zipped(&[3, 1]));
    assert_eq!(&writes.lock().unwrap()[offset..], expected);
    session.keyboard_event(window, forward).unwrap();
    now += tick;
    assert_eq!(sample(&mut session, now), Step::Pending);
    let mut position = vec![4];
    for value in [8.5_f64, 3., 9.6] {
        position.extend(value.to_be_bytes());
    }
    position.push(1);
    expected.extend(zipped(&position));
    assert_eq!(&writes.lock().unwrap()[offset..], expected);
    phase.store(4, Ordering::Release);
    assert_eq!(next(&mut session, now), Event::Disconnect);
    assert_eq!(session.camera_target(), Err(Error::Closed));
    assert!(!session.is_captured());
}
