//! A block tap must distinguish an empty hand from a missing slot update.
use super::*;
use block_use::{options, request_with};
use item_use::right;
use kestrel_protocol::inventory::Stack;
use winit::event::ElementState::{Pressed, Released};

const EMPTY: &[u8] = &[0xff, 0xff];
const STONE_STACK: &[u8] = &[0, 1, 23, 0, 0, 0];

fn transcript() -> Vec<Vec<u8>> {
    let mut stages = block_use::transcript();
    stages.truncate(3); // Keep the spawn and wall. Replace the initial inventory.
    let set = |slot, item: &[u8]| zipped(&[&[0x2f, 0, 0, slot][..], item].concat());
    // Select hotbar index 4 (slot 40), only populating the adjacent slot.
    stages[1] = [zipped(&[0x09, 4]), set(41, item_use::SWORD)].concat();
    stages.extend([
        set(40, EMPTY),
        set(40, STONE_STACK),
        set(40, EMPTY),
        // An untracked cursor update invalidates the previous empty hand.
        zipped(&[0x2f, 0xff, 0xff, 0xff, 0xff, 0xff]),
        set(40, EMPTY),
    ]);
    stages
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_block_use_tap_sends_exactly_one_known_hand_and_never_guesses_empty() {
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
    assert!(matches!(next(&mut session, now), Event::Join(_)));
    assert_eq!(next(&mut session, now), Event::Correction);
    assert_eq!(next(&mut session, now), Event::Terrain);
    assert_eq!(sample(&mut session, now), Step::Pending);
    phase.store(1, Ordering::Release);
    assert_eq!(next(&mut session, now), Event::HeldItem);
    assert_eq!(next(&mut session, now), Event::Inventory);
    assert_eq!(sample(&mut session, now), Step::Pending);
    session
        .window_event(window, &WindowEvent::Focused(true))
        .unwrap();
    session.set_captured(true).unwrap();
    assert!(session.is_captured());

    let options = options();
    let mut offset = writes.lock().unwrap().len();
    let sword = Some(Stack {
        id: 267,
        count: 1,
        damage: 7,
    });
    let stone = Some(Stack {
        id: 1,
        count: 23,
        damage: 0,
    });
    for (stage, event, hand) in [
        (2, Event::Terrain, None),
        (3, Event::Inventory, Some(EMPTY)),
        (4, Event::Inventory, Some(STONE_STACK)),
        (5, Event::Inventory, Some(EMPTY)),
        (6, Event::Unsupported(0x2f), None),
        (7, Event::Inventory, Some(EMPTY)),
    ] {
        phase.store(stage, Ordering::Release);
        assert_eq!(next(&mut session, now), event);
        assert_eq!(sample(&mut session, now), Step::Pending);
        assert_eq!(writes.lock().unwrap().len(), offset);
        assert_eq!(session.selected_slot().unwrap(), Some(4));
        let items = session.hotbar().unwrap();
        assert_eq!(
            items[4],
            if hand == Some(STONE_STACK) {
                stone
            } else {
                None
            }
        );
        assert_eq!(items[5], sword);
        // The previous frame predates this hand, even when its public
        // summary is the same. A new tap must wait for presentation.
        for state in [Pressed, Released] {
            session.window_event(window, &right(state)).unwrap();
        }
        assert_eq!(sample(&mut session, now), Step::Pending);
        assert_eq!(
            writes.lock().unwrap().len(),
            offset,
            "stale hand at {stage}"
        );
        let (before, _) = settle(&mut gpu, &mut session, now, &options);

        // Even a complete tap between polls is a one-shot block action.
        // No start-in-air fallback, extra swing, or release frame.
        for state in [Pressed, Released] {
            session.window_event(window, &right(state)).unwrap();
        }
        assert_eq!(sample(&mut session, now), Step::Pending);
        let expected = hand.map(request_with).unwrap_or_default();
        assert_eq!(&writes.lock().unwrap()[offset..], expected, "stage {stage}");
        offset += expected.len();
        assert_eq!(session.selected_slot().unwrap(), Some(4));
        assert_eq!(session.hotbar().unwrap(), items);
        let (after, _) = settle(&mut gpu, &mut session, now, &options);
        assert!(after == before, "scene changed before a server update");
        assert_eq!(sample(&mut session, now), Step::Pending);
        assert_eq!(writes.lock().unwrap().len(), offset);
    }
    session.close().unwrap();
}
