//! A stalled block click belongs to the stack and face shown at that press.
use super::*;
use block_use::{equip, options, request, transcript};
use item_use::{SWORD, right};
use primary_io::Limited;
use std::{cell::Cell, rc::Rc};
use winit::event::ElementState::{Pressed, Released};

#[test]
#[ignore = "requires wgpu"]
fn gpu_block_use_zero_byte_stall_cannot_follow_a_stack_refresh_or_slot_change_into_air() {
    let (inner, phase, writes) = staged_fixture(|| {
        let mut stages = transcript();
        let remove_wall = stages.pop().unwrap();
        // Both slots contain byte-identical swords. A revision or slot change
        // still invalidates the click even when the hotbar looks unchanged.
        stages.push(zipped(&[&[0x2f, 0, 0, 41][..], SWORD].concat()));
        for mut update in [
            zipped(&[&[0x2f, 0, 0, 40][..], SWORD].concat()),
            zipped(&[0x09, 5]),
        ] {
            let tail = update.split_off(1);
            stages.push(update);
            stages.push(tail);
        }
        stages.push(remove_wall);
        stages
    });
    let mut account = Limited {
        inner,
        remaining: Rc::new(Cell::new(Some(usize::MAX))),
    };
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
    equip(&mut session, now, &phase);
    phase.store(3, Ordering::Release);
    assert_eq!(next(&mut session, now), Event::Inventory);
    let items = session.hotbar().unwrap();
    assert!(items[4].is_some());
    assert_eq!(items[4], items[5]);
    session
        .window_event(window, &WindowEvent::Focused(true))
        .unwrap();
    session.set_captured(true).unwrap();
    assert!(session.is_captured());
    let options = options();
    let mut offset = writes.lock().unwrap().len();
    for (prefix, event, slot) in [(4, Event::Inventory, 4), (6, Event::HeldItem, 5)] {
        settle(&mut gpu, &mut session, now, &options);
        account.remaining.set(Some(0));
        session.window_event(window, &right(Pressed)).unwrap();
        assert_eq!(sample(&mut session, now), Step::Pending);
        assert_eq!(account.remaining.get(), None, "write did not stall");
        assert_eq!(writes.lock().unwrap().len(), offset);

        // The stream becomes writable with only the length byte of the
        // override available. The retry must wait for the complete packet.
        phase.store(prefix, Ordering::Release);
        account.remaining.set(Some(usize::MAX));
        assert_eq!(sample(&mut session, now), Step::Pending);
        assert_eq!(writes.lock().unwrap().len(), offset);
        phase.store(prefix + 1, Ordering::Release);
        assert_eq!(next(&mut session, now), event);
        assert_eq!(session.selected_slot().unwrap(), Some(slot));
        assert_eq!(session.hotbar().unwrap(), items);
        assert_eq!(sample(&mut session, now), Step::Pending);
        assert_eq!(writes.lock().unwrap().len(), offset);

        if event == Event::HeldItem {
            // Keep the button down as the wall disappears. A cancelled
            // block click cannot turn into a sword hold on the next frame.
            phase.store(8, Ordering::Release);
            assert_eq!(next(&mut session, now), Event::Terrain);
        }
        settle(&mut gpu, &mut session, now, &options);
        for state in [Pressed, Released] {
            session.window_event(window, &right(state)).unwrap();
            assert_eq!(sample(&mut session, now), Step::Pending);
            assert_eq!(writes.lock().unwrap().len(), offset);
        }

        // Only a fresh edge can use the refreshed sword or the new slot.
        let (start, stop) = if event == Event::HeldItem {
            (item_use::start(), item_use::release())
        } else {
            (request(), vec![])
        };
        for (state, expected) in [(Pressed, start), (Released, stop)] {
            session.window_event(window, &right(state)).unwrap();
            assert_eq!(sample(&mut session, now), Step::Pending);
            assert_eq!(writes.lock().unwrap()[offset..], expected);
            offset += expected.len();
        }
    }
    session.close().unwrap();
}
