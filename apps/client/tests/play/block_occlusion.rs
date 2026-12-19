//! An actor in front of the clicked wall precludes both block and air use.
use super::*;
use block_use::{STONE, equip, options, request};
use item_use::right;
use winit::event::ElementState::{Pressed, Released};

fn transcript() -> Vec<Vec<u8>> {
    let mut phases = block_use::transcript();
    phases.truncate(3);
    // Place sheep 9 broadside at (8.5, 3.6875, 9.25), halfway from
    // the eye at z=8.5 to the north face of the stone at z=10.
    let mut sheep = animal(9, 91, 9);
    sheep[3..7].copy_from_slice(&272_i32.to_be_bytes());
    sheep[11..15].copy_from_slice(&296_i32.to_be_bytes());
    sheep[15..18].copy_from_slice(&[64, 0, 64]);
    phases.push(zipped(&sheep));
    phases.push(zipped(&[0x13, 1, 9]));
    phases
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_block_use_requires_a_fresh_press_after_an_occluding_actor_leaves() {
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
    session
        .window_event(window, &WindowEvent::Focused(true))
        .unwrap();
    session.set_captured(true).unwrap();
    assert!(session.is_captured());
    let options = Options {
        observe: Some((STONE, 9)),
        ..options()
    };
    let center = |pixels: &[u8]| rgb(pixels, [WIDTH / 2, HEIGHT / 2, 1, 1]);
    let (wall, _) = settle(&mut gpu, &mut session, now, &options);
    let red = center(&wall);
    assert!(red[0] > 100 && red[1..] == [0, 0]);
    let offset = writes.lock().unwrap().len();

    phase.store(3, Ordering::Release);
    assert_eq!(next(&mut session, now), Event::Object);
    let (blocked, frame) = settle(&mut gpu, &mut session, now, &options);
    assert_eq!(frame.observation.unwrap().state, 16);
    assert!(center(&blocked)[1] > 100);
    session.window_event(window, &right(Pressed)).unwrap();
    assert_eq!(sample(&mut session, now), Step::Pending);
    assert_eq!(writes.lock().unwrap().len(), offset);

    phase.store(4, Ordering::Release);
    assert_eq!(next(&mut session, now), Event::Object);
    let (clear, frame) = settle(&mut gpu, &mut session, now, &options);
    assert!(frame.observation.is_none());
    assert_eq!(center(&clear), red);
    for state in [Pressed, Released] {
        session.window_event(window, &right(state)).unwrap();
        assert_eq!(sample(&mut session, now), Step::Pending);
        assert_eq!(writes.lock().unwrap().len(), offset);
    }
    for state in [Pressed, Released] {
        session.window_event(window, &right(state)).unwrap();
        assert_eq!(sample(&mut session, now), Step::Pending);
        assert_eq!(writes.lock().unwrap()[offset..], request());
    }
    session.close().unwrap();
}
