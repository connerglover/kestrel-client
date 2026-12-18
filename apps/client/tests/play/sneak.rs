//! Encrypted play fixture with trusted physical key events and offscreen readback.
use super::*;
use winit::event::ElementState;

fn marker_top(pixels: &[u8]) -> usize {
    pixels
        .as_chunks::<{ 4 * WIDTH }>()
        .0
        .iter()
        .position(|row| {
            let center = &row[4 * (WIDTH / 2)..];
            center[0] == 0 && center[1] == 0 && center[2] > 100
        })
        .expect("blue marker missing")
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_sneak_lowers_the_eye_and_slows_held_forward_until_shift_release() {
    let mut gpu = Offscreen::new().unwrap();
    let window = WindowId::dummy();
    let dir = tempfile::tempdir().unwrap();
    write_tile(dir.path(), "blocks/stone", &[[255, 0, 0]]);
    write_tile(dir.path(), "blocks/dirt", &[[0, 0, 255]]);
    let (mut account, _gate, writes) = walk_fixture();
    let mut session = viewport::connect(
        window,
        gpu.device(),
        capture::FORMAT,
        Terrain::load(Some(dir.path()), &[]).unwrap(),
        &mut account,
        Instant::now() + Duration::from_secs(15),
    )
    .unwrap();
    let now = Instant::now();
    let at = |ms| now + Duration::from_millis(ms);
    assert!(matches!(next(&mut session, now), Event::Join(_)));
    for event in [Event::Correction, Event::Terrain, Event::Terrain] {
        assert_eq!(next(&mut session, now), event);
    }
    assert_eq!(sample(&mut session, now), Step::Pending);
    session
        .window_event(window, &WindowEvent::Focused(true))
        .unwrap();
    session.set_captured(true).unwrap();
    assert!(session.is_captured());
    let options = Options {
        observe: None,
        ..reconnect_options()
    };
    let (standing, start) = settle(&mut gpu, &mut session, now, &options);
    let mut offset = writes.lock().unwrap().len();
    let mut expect = |body: &[u8]| {
        let written = writes.lock().unwrap();
        assert_eq!(&written[offset..], zipped(body));
        offset = written.len();
    };
    let press = physical_press(KeyCode::ShiftLeft);
    let mut release = press;
    release.state = ElementState::Released;
    session
        .keyboard_event(window, physical_press(KeyCode::KeyW))
        .unwrap();

    // Before the first movement sample, the marker rises and returns while
    // the feet and angles stay fixed. Join assigned local entity 0x42.
    session.keyboard_event(window, press).unwrap();
    assert_eq!(sample(&mut session, at(1)), Step::Pending);
    expect(&[0x0b, 0x42, 0, 0]);
    let (lowered, crouched) = settle(&mut gpu, &mut session, at(1), &options);
    assert_eq!(crouched.pose, start.pose);
    assert!(marker_top(&lowered) < marker_top(&standing));
    session.keyboard_event(window, release).unwrap();
    assert_eq!(sample(&mut session, at(2)), Step::Pending);
    expect(&[0x0b, 0x42, 1, 0]);
    let (restored, upright) = settle(&mut gpu, &mut session, at(2), &options);
    assert_eq!(upright.pose, start.pose);
    assert_eq!(restored, standing);

    // Keep W down through both movement samples. Only Shift changes.
    let mut feet = start.pose.feet;
    for (ms, shift, action, stride) in [(50, press, 0, 0.03), (100, release, 1, 0.10)] {
        session.keyboard_event(window, shift).unwrap();
        assert_eq!(sample(&mut session, at(ms - 1)), Step::Pending);
        expect(&[0x0b, 0x42, action, 0]);
        assert_eq!(sample(&mut session, at(ms)), Step::Pending);
        feet[2] += stride;
        let mut position = vec![0x04];
        for coordinate in feet {
            position.extend(coordinate.to_be_bytes());
        }
        position.push(1);
        expect(&position);
        assert_eq!(
            settle(&mut gpu, &mut session, at(ms), &options).1.pose.feet,
            feet
        );
    }
    session.close().unwrap();
}
