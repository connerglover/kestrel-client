//! Check offscreen camera feedback independently from protocol 47 look packets.
use super::*;

fn blue_marker(pixels: &[u8], x: usize, y: usize) -> bool {
    let start = 4 * (y * WIDTH + x);
    let pixel = &pixels[start..start + 4];
    pixel[0] == 0 && pixel[1] == 0 && pixel[2] > 100 && pixel[3] == 255
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_look_previews_before_sample_and_discards_unreported_turn_on_focus_loss() {
    let mut gpu = Offscreen::new().unwrap();
    let window = WindowId::dummy();
    let dir = tempfile::tempdir().unwrap();
    write_tile(dir.path(), "blocks/stone", &[[255, 0, 0]]);
    write_tile(dir.path(), "blocks/dirt", &[[0, 0, 255]]);
    let (mut account, _phase, writes) = walk_fixture();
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
    assert_eq!(next(&mut session, now), Event::Correction);
    for _ in 0..2 {
        assert_eq!(next(&mut session, now), Event::Terrain);
    }
    assert_eq!(sample(&mut session, now), Step::Pending);
    session
        .window_event(window, &WindowEvent::Focused(true))
        .unwrap();
    session.set_captured(true).unwrap();
    let opts = Options {
        observe: None,
        ..reconnect_options()
    };
    let (straight, _) = settle(&mut gpu, &mut session, now, &opts);
    assert!(blue_marker(&straight, 64, 48));
    assert!(!blue_marker(&straight, 40, 62));

    // At 1 radian vertical FOV on the 128x96 target, turning right 15
    // degrees and up 9 degrees puts the centered marker near (40, 62).
    let start = writes.lock().unwrap().len();
    session
        .device_event(&DeviceEvent::MouseMotion {
            delta: (100., -60.),
        })
        .unwrap();
    let (preview, _) = settle(&mut gpu, &mut session, at(1), &opts);
    assert!(
        !blue_marker(&preview, 64, 48),
        "old center still shows marker"
    );
    assert!(
        blue_marker(&preview, 40, 62),
        "marker missing from turned view"
    );
    assert_eq!(sample(&mut session, at(49)), Step::Pending);
    assert_eq!(settle(&mut gpu, &mut session, at(49), &opts).0, preview);
    assert_eq!(writes.lock().unwrap().len(), start);

    // Draw once with a queued look and once after its first seven wire
    // bytes. The same angle must survive the handoff to the flushed pose.
    let due = at(50);
    assert_eq!(session.poll(due).unwrap(), Step::Progress);
    assert_eq!(writes.lock().unwrap().len(), start);
    assert_eq!(settle(&mut gpu, &mut session, due, &opts).0, preview);
    assert_eq!(session.poll(due).unwrap(), Step::Progress);
    assert!(writes.lock().unwrap().len() > start);
    assert_eq!(settle(&mut gpu, &mut session, due, &opts).0, preview);
    assert_eq!(sample(&mut session, due), Step::Pending);
    let end = {
        let written = writes.lock().unwrap();
        let mut bytes = &written[start..];
        let packet = Framing::negotiated(&[0]).unwrap().read(&mut bytes).unwrap();
        assert_eq!(packet.id(), 5);
        let expected = [&15f32.to_be_bytes()[..], &(-9f32).to_be_bytes(), &[1]].concat();
        assert_eq!(packet.payload(), expected);
        assert!(bytes.is_empty());
        written.len()
    };
    assert_eq!(settle(&mut gpu, &mut session, due, &opts).0, preview);

    session
        .device_event(&DeviceEvent::MouseMotion {
            delta: (-100., 60.),
        })
        .unwrap();
    assert_eq!(settle(&mut gpu, &mut session, at(51), &opts).0, straight);
    session
        .window_event(window, &WindowEvent::Focused(false))
        .unwrap();
    assert!(!session.is_captured());
    assert_eq!(settle(&mut gpu, &mut session, at(52), &opts).0, preview);
    assert_eq!(sample(&mut session, at(100)), Step::Pending);
    assert_eq!(writes.lock().unwrap().len(), end);
    session
        .window_event(window, &WindowEvent::Focused(true))
        .unwrap();
    session.set_captured(true).unwrap();
    assert_eq!(sample(&mut session, at(150)), Step::Pending);
    assert_eq!(&writes.lock().unwrap()[end..], zipped(&[3, 1]));
    assert_eq!(settle(&mut gpu, &mut session, at(150), &opts).0, preview);
    session.close().unwrap();
}
