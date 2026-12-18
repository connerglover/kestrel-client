//! Require a fresh walking origin after every ride or bed stay.
use super::*;

const RESTRICTED: [f64; 3] = [8.5, 3., 9.];
const RELEASED: [f64; 3] = [8.5, 3., 9.5];

fn attachment(vehicle: i32) -> Vec<u8> {
    let mut body = vec![0x1b];
    body.extend(0x42_i32.to_be_bytes()); // JOIN's local entity ID.
    body.extend(vehicle.to_be_bytes());
    body.push(0); // Not a leash.
    zipped(&body)
}

fn ride() -> Vec<Vec<u8>> {
    vec![
        flat_spawn(),
        attachment(300),
        zipped(&correction(RESTRICTED, 0., 0)),
        attachment(-1),
        zipped(&correction(RELEASED, 0., 0)),
        zipped(BYE),
    ]
}

fn bed() -> Vec<Vec<u8>> {
    let mut script = ride();
    script[1] = zipped(&[&[0x0a, 0x42][..], &packed([8, 3, 9])].concat());
    script[3] = zipped(&[0x0b, 0x42, 2]);
    script
}

fn acknowledgement(feet: [f64; 3]) -> Vec<u8> {
    let mut body = correction(feet, 0., 0);
    body[0] = 6; // Position and look with on_ground = false.
    zipped(&body)
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_encrypted_riding_requires_dismount_then_correction_and_fresh_capture() {
    exercise(ride, Event::Riding);
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_encrypted_sleep_requires_post_wake_correction_and_fresh_capture() {
    exercise(bed, Event::Sleeping);
}

fn exercise(transcript: fn() -> Vec<Vec<u8>>, change: Event) {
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
    let now = Instant::now();
    let at = |ms| now + Duration::from_millis(ms);
    assert!(matches!(next(&mut session, now), Event::Join(_)));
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
    let slot = physical_press(KeyCode::Digit8);
    let turn = DeviceEvent::MouseMotion {
        delta: (100., -60.),
    };
    session.keyboard_event(window, forward).unwrap();
    session.keyboard_event(window, slot).unwrap();
    session.device_event(&turn).unwrap();

    // The server transition wins over the queued slot, held key and unsampled turn.
    phase.store(1, Ordering::Release);
    assert_eq!(next(&mut session, now), change);
    assert_eq!(
        session.vehicle(),
        Ok((change == Event::Riding).then_some(300))
    );
    assert_eq!(session.sleeping(), Ok(change == Event::Sleeping));
    assert!(!session.is_captured());
    assert_eq!(session.readiness(), Ok(Readiness::Unsupported));
    assert_eq!(sample(&mut session, at(50)), Step::Pending);
    assert_eq!(writes.lock().unwrap().len(), offset);

    phase.store(2, Ordering::Release);
    assert_eq!(next(&mut session, at(50)), Event::Correction);
    assert_eq!(session.readiness(), Ok(Readiness::Unsupported));
    session.set_captured(true).unwrap();
    assert!(!session.is_captured());
    assert_eq!(sample(&mut session, at(100)), Step::Pending);
    let mut expected = acknowledgement(RESTRICTED);
    assert_eq!(&writes.lock().unwrap()[offset..], expected);

    phase.store(3, Ordering::Release);
    assert_eq!(next(&mut session, at(100)), change);
    assert_eq!(session.vehicle(), Ok(None));
    assert_eq!(session.sleeping(), Ok(false));
    assert_eq!(session.readiness(), Ok(Readiness::WaitingCorrection));
    session.set_captured(true).unwrap();
    assert!(!session.is_captured());
    assert_eq!(sample(&mut session, at(150)), Step::Pending);
    assert_eq!(&writes.lock().unwrap()[offset..], expected);

    phase.store(4, Ordering::Release);
    assert_eq!(next(&mut session, at(150)), Event::Correction);
    assert_eq!(session.readiness(), Ok(Readiness::Ready));
    assert!(!session.is_captured());
    session.keyboard_event(window, forward).unwrap();
    session.keyboard_event(window, slot).unwrap();
    session.device_event(&turn).unwrap();
    assert_eq!(sample(&mut session, at(200)), Step::Pending);
    expected.extend(acknowledgement(RELEASED));
    assert_eq!(&writes.lock().unwrap()[offset..], expected);

    // Recapture sends only an idle ground flag until a fresh press.
    session.set_captured(true).unwrap();
    assert!(session.is_captured());
    assert_eq!(sample(&mut session, at(250)), Step::Pending);
    expected.extend(zipped(&[3, 1]));
    assert_eq!(&writes.lock().unwrap()[offset..], expected);
    session.keyboard_event(window, forward).unwrap();
    assert_eq!(sample(&mut session, at(300)), Step::Pending);
    let mut position = vec![4];
    position.extend([8.5, 3., 9.6].into_iter().flat_map(f64::to_be_bytes));
    position.push(1);
    expected.extend(zipped(&position));
    assert_eq!(&writes.lock().unwrap()[offset..], expected);
    phase.store(5, Ordering::Release);
    assert_eq!(next(&mut session, at(300)), Event::Disconnect);
    assert!(!session.is_captured());
}
