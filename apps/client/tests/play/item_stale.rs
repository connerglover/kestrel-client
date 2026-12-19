//! Unsent item use belongs to the exact stack selected at the physical press.
use super::*;
use item_use::{SWORD, right};
use winit::event::ElementState::{Pressed, Released};

fn replacement() -> Vec<u8> {
    let mut stack = SWORD.to_vec();
    // Change just the TAG_Byte value, invisible to the hotbar summary.
    stack[SWORD.len() - 2] ^= 1;
    stack
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_item_use_cannot_transfer_to_a_new_tag_or_server_selected_slot() {
    let (mut account, phase, writes) = staged_fixture(|| {
        let mut stages = item_use::transcript();
        // A second sword with the original tag waits one slot to the right.
        stages.push(zipped(&[&[0x2f, 0, 0, 41][..], SWORD].concat()));
        for mut update in [
            zipped(&[&[0x2f, 0, 0, 40][..], &replacement()].concat()),
            zipped(&[0x09, 5]),
        ] {
            let tail = update.split_off(1);
            stages.push(update);
            stages.push(tail);
        }
        stages
    });
    let mut gpu = Offscreen::new().unwrap();
    let window = WindowId::dummy();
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
    item_use::equip(&mut session, now, &phase);
    phase.store(2, Ordering::Release);
    assert_eq!(next(&mut session, now), Event::Inventory);
    let summaries = session.hotbar().unwrap();
    assert!(summaries[4].is_some());
    assert_eq!(summaries[4], summaries[5]);
    session
        .window_event(window, &WindowEvent::Focused(true))
        .unwrap();
    session.set_captured(true).unwrap();
    let options = Options {
        observe: None,
        ..reconnect_options()
    };
    let changed = zipped(&[&[0x08][..], &[255; 9], &replacement(), &[0; 3]].concat());
    let offset = writes.lock().unwrap().len();
    let mut expected = Vec::<u8>::new();
    for (prefix, event, slot, start) in [
        (3, Event::Inventory, 4, changed),
        (5, Event::HeldItem, 5, item_use::start()),
    ] {
        settle(&mut gpu, &mut session, now, &options);
        session.window_event(window, &right(Pressed)).unwrap();
        // The server override begins before any outbound byte is accepted.
        phase.store(prefix, Ordering::Release);
        assert_eq!(sample(&mut session, now), Step::Pending);
        assert_eq!(&writes.lock().unwrap()[offset..], expected);
        phase.store(prefix + 1, Ordering::Release);
        assert_eq!(next(&mut session, now), event);
        assert_eq!(session.hotbar().unwrap(), summaries);
        assert_eq!(session.selected_slot().unwrap(), Some(slot));
        assert_eq!(sample(&mut session, now), Step::Pending);
        assert_eq!(&writes.lock().unwrap()[offset..], expected);

        // Repainting, holding and releasing cannot revive a cancelled press.
        settle(&mut gpu, &mut session, now, &options);
        for state in [Pressed, Released] {
            session.window_event(window, &right(state)).unwrap();
            assert_eq!(sample(&mut session, now), Step::Pending);
            assert_eq!(&writes.lock().unwrap()[offset..], expected);
        }
        for (state, bytes) in [(Pressed, start), (Released, item_use::release())] {
            session.window_event(window, &right(state)).unwrap();
            assert_eq!(sample(&mut session, now), Step::Pending);
            expected.extend(bytes);
            assert_eq!(&writes.lock().unwrap()[offset..], expected);
        }
    }
    session.close().unwrap();
}
