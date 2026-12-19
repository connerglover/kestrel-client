//! Right-button use in a compressed, encrypted in-memory session.
use super::*;
use kestrel_protocol::inventory::Stack;
use winit::event::{DeviceId, ElementState, MouseButton};

// Iron sword with damage 7. The unnamed compound contains a byte named "x".
pub(super) const SWORD: &[u8] = &[1, 11, 1, 0, 7, 10, 0, 0, 1, 0, 1, b'x', 42, 0];

pub(super) fn transcript() -> Vec<Vec<u8>> {
    let mut items = vec![0x30, 0, 0, 45];
    for index in 0..45 {
        items.extend_from_slice(if index == 40 { SWORD } else { &[255, 255] });
    }
    vec![flat_spawn(), [zipped(&items), zipped(&[0x09, 4])].concat()]
}

pub(super) fn right(state: ElementState) -> WindowEvent {
    WindowEvent::MouseInput {
        device_id: DeviceId::dummy(),
        state,
        button: MouseButton::Right,
    }
}

pub(super) fn start() -> Vec<u8> {
    zipped(&[&[0x08][..], &[255; 9], SWORD, &[0; 3]].concat())
}

pub(super) fn release() -> Vec<u8> {
    zipped(&[&[0x07, 5][..], &[0; 9]].concat())
}

pub(super) fn equip<T: Read + Write>(session: &mut Viewport<T>, now: Instant, phase: &AtomicUsize) {
    assert!(matches!(next(session, now), Event::Join(_)));
    assert_eq!(next(session, now), Event::Correction);
    assert_eq!(next(session, now), Event::Terrain);
    assert_eq!(sample(session, now), Step::Pending);
    phase.store(1, Ordering::Release);
    assert_eq!(next(session, now), Event::Inventory);
    assert_eq!(next(session, now), Event::HeldItem);
    assert_eq!(sample(session, now), Step::Pending);
    assert_eq!(session.selected_slot().unwrap(), Some(4));
    assert_eq!(
        session.hotbar().unwrap()[4],
        Some(Stack {
            id: 267,
            count: 1,
            damage: 7,
        })
    );
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_item_use_sends_the_tagged_sword_once_per_hold_and_leaves_inventory_unchanged() {
    use ElementState::{Pressed, Released};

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
    let now = Instant::now();
    equip(&mut session, now, &phase);
    let items = session.hotbar().unwrap();
    let mut offset = writes.lock().unwrap().len();
    session
        .window_event(window, &WindowEvent::Focused(true))
        .unwrap();
    session.set_captured(true).unwrap();
    assert!(session.is_captured());
    let options = Options {
        observe: None,
        ..reconnect_options()
    };
    // Redrawing while held must neither repeat the use nor lose the release.
    // A new hold repeats the exact same tagged slot without a server refresh.
    for (ms, state, expected) in [
        (1, Pressed, start()),
        (2, Pressed, vec![]),
        (50, Pressed, zipped(&[3, 1])), // Only the normal idle sample.
        (51, Released, release()),
        (52, Released, vec![]),
        (53, Pressed, start()),
        (54, Released, release()),
    ] {
        let tick = now + Duration::from_millis(ms);
        settle(&mut gpu, &mut session, tick, &options);
        session.window_event(window, &right(state)).unwrap();
        assert_eq!(sample(&mut session, tick), Step::Pending);
        assert_eq!(session.hotbar().unwrap(), items);
        assert_eq!(session.selected_slot().unwrap(), Some(4));
        let bytes = writes.lock().unwrap();
        assert_eq!(
            &bytes[offset..],
            expected,
            "right button {state:?} at {ms} ms"
        );
        offset = bytes.len();
    }
    session.close().unwrap();
}
