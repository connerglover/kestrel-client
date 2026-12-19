//! Vertical server corrections put the floor and ceiling on the center ray.
use super::*;
use item_use::{SWORD, right};
use winit::event::ElementState::{Pressed, Released};

const FEET: [f64; 3] = [8.5, 3., 8.5];
const FLOOR: [i32; 3] = [8, 2, 8];
const CEILING: [i32; 3] = [8, 7, 8];

fn transcript() -> Vec<Vec<u8>> {
    let mut stages = item_use::transcript();
    stages.push(zipped(&[&[0x23][..], &packed(CEILING), &[48]].concat()));
    for pitch in [90_f32, -90.] {
        let mut pose = correction(FEET, 0., 0);
        pose[29..33].copy_from_slice(&pitch.to_be_bytes());
        stages.push(zipped(&pose));
    }
    stages
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_block_use_at_pitch_limits_hits_floor_top_and_ceiling_bottom_at_center() {
    let mut gpu = Offscreen::new().unwrap();
    let window = WindowId::dummy();
    let base = tempfile::tempdir().unwrap();
    write_tile(base.path(), "blocks/stone", &[[255, 0, 0]]);
    write_tile(base.path(), "blocks/dirt", &[[0, 0, 255]]);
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
    block_use::equip(&mut session, now, &phase);
    session
        .window_event(window, &WindowEvent::Focused(true))
        .unwrap();
    let options = block_use::options();
    for (stage, pitch, block, face, cursor) in [
        (3, 90., FLOOR, 1, [8, 16, 8]),
        (4, -90., CEILING, 0, [8, 0, 8]),
    ] {
        phase.store(stage, Ordering::Release);
        assert_eq!(next(&mut session, now), Event::Correction);
        assert_eq!(sample(&mut session, now), Step::Pending);
        session.set_captured(true).unwrap();
        assert!(session.is_captured());
        let (pixels, frame) = settle(&mut gpu, &mut session, now, &options);
        assert_eq!((frame.pose.feet, frame.pose.pitch), (FEET, pitch));
        let center = rgb(&pixels, [WIDTH / 2, HEIGHT / 2, 1, 1]);
        if block == FLOOR {
            assert!(center[0] > 0 && center[1..] == [0, 0], "{center:?}");
        } else {
            assert!(center[2] > 0 && center[..2] == [0, 0], "{center:?}");
        }

        let offset = writes.lock().unwrap().len();
        let expected = zipped(&[&[0x08][..], &packed(block), &[face], SWORD, &cursor].concat());
        for state in [Pressed, Released] {
            session.window_event(window, &right(state)).unwrap();
            assert_eq!(sample(&mut session, now), Step::Pending);
            assert_eq!(&writes.lock().unwrap()[offset..], expected);
        }
    }
    session.close().unwrap();
}
