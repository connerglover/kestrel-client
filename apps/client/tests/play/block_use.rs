//! A block click requests the face under the displayed center. Only a peer
//! terrain update changes the wall in this encrypted offscreen fixture.
use super::*;
use winit::event::ElementState::{Pressed, Released};

pub(super) const STONE: [i32; 3] = [8, 4, 10];

pub(super) fn transcript() -> Vec<Vec<u8>> {
    let mut phases = item_use::transcript();
    for state in [16, 0] {
        phases.push(zipped(&[&[0x23][..], &packed(STONE), &[state]].concat()));
    }
    phases
}

pub(super) fn equip<T: Read + Write>(session: &mut Viewport<T>, now: Instant, phase: &AtomicUsize) {
    item_use::equip(session, now, phase);
    phase.store(2, Ordering::Release);
    assert_eq!(next(session, now), Event::Terrain);
    assert_eq!(sample(session, now), Step::Pending);
}

pub(super) fn options() -> Options {
    Options {
        eye_height: 1.5,
        observe: None,
        ..reconnect_options()
    }
}

pub(super) fn request_with(slot: &[u8]) -> Vec<u8> {
    // Looking along +Z from (8.5, 4.5, 8.5) hits the middle of the -Z face.
    zipped(&[&[0x08][..], &packed(STONE), &[2], slot, &[8, 8, 0]].concat())
}

pub(super) fn request() -> Vec<u8> {
    request_with(item_use::SWORD)
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_block_use_requests_one_visible_face_and_waits_for_the_peer_to_change_it() {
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
    equip(&mut session, now, &phase);
    let items = session.hotbar().unwrap();
    let offset = writes.lock().unwrap().len();
    session
        .window_event(window, &WindowEvent::Focused(true))
        .unwrap();
    session.set_captured(true).unwrap();
    assert!(session.is_captured());
    let options = options();
    let center = |pixels: &[u8]| rgb(pixels, [WIDTH / 2, HEIGHT / 2, 1, 1]);
    let (wall, frame) = settle(&mut gpu, &mut session, now, &options);
    assert_eq!(frame.pose.feet, [8.5, 3., 8.5]);
    assert_eq!((frame.pose.yaw, frame.pose.pitch), (0., 0.));
    let red = center(&wall);
    assert!(red[0] > 100 && red[1..] == [0, 0]);

    // One request across the entire hold. No swing, use-in-air fallback,
    // release packet, local inventory change or predicted block edit.
    let expected = request();
    for state in [Pressed, Pressed, Released, Released] {
        session
            .window_event(window, &item_use::right(state))
            .unwrap();
        assert_eq!(sample(&mut session, now), Step::Pending);
        assert_eq!(&writes.lock().unwrap()[offset..], expected);
        assert_eq!(session.selected_slot().unwrap(), Some(4));
        assert_eq!(session.hotbar().unwrap(), items);
        let (after, _) = settle(&mut gpu, &mut session, now, &options);
        assert!(after == wall, "the client changed the scene on {state:?}");
    }

    phase.store(3, Ordering::Release);
    assert_eq!(next(&mut session, now), Event::Terrain);
    let (removed, after) = settle(&mut gpu, &mut session, now, &options);
    assert_eq!(after.pose, frame.pose);
    assert_ne!(center(&removed), red);
    assert_eq!(sample(&mut session, now), Step::Pending);
    assert_eq!(&writes.lock().unwrap()[offset..], expected);
    session.close().unwrap();
}
