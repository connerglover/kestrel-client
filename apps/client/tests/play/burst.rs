use super::*;
use std::sync::atomic::Ordering;

const EAST: [f64; 3] = [7.5, 3., 20.];
const EAST_MARKER: [i32; 3] = [7, 4, 15];

// Each column has one section, full skylight, and flat support at feet y=3.
// Facing -Z from either correction, the center pixel hits its own marker.
fn columns(coords: &[(i32, i32)], east_marker: u8) -> Vec<u8> {
    let mut bytes = Vec::new();
    for group in coords.chunks(5) {
        let mut body = vec![0x26, 1, group.len() as u8];
        for (x, z) in group {
            body.extend(x.to_be_bytes());
            body.extend(z.to_be_bytes());
            body.extend(1u16.to_be_bytes());
        }
        for &(x, z) in group {
            let mut section = vec![0; 12288 + 256];
            for cell in section[2 * 512..2 * 768].as_chunks_mut::<2>().0 {
                cell[0] = 16;
            }
            if z == 0 && matches!(x, -1 | 0) {
                section[2 * (7 + 16 * 15 + 256 * 4)] = if x == -1 { 16 } else { east_marker };
            }
            section[10240..12288].fill(255);
            body.extend(section);
        }
        bytes.extend(zipped(&body));
    }
    bytes
}

fn unload(x: i32, z: i32) -> Vec<u8> {
    let mut body = vec![0x21];
    body.extend(x.to_be_bytes());
    body.extend(z.to_be_bytes());
    body.extend([1, 0, 0, 0]);
    zipped(&body)
}

pub(super) fn transcript() -> Vec<Vec<u8>> {
    let spawn: Vec<_> = (-7..=5)
        .flat_map(|x| (-5..=7).map(move |z| (x, z)))
        .collect();
    let mut actor = animal(9, 91, 15);
    actor[3..7].copy_from_slice(&(-224i32).to_be_bytes());
    let start = [
        frame(&[3, 0]),
        zipped(SUCCESS),
        zipped(JOIN),
        zipped(&correction([-8.5, 3., 20.], 180., 0)),
        columns(&spawn, 48),
        zipped(&actor),
    ]
    .concat();

    let mut shift = Vec::new();
    for z in -5i32..=7 {
        shift.extend(unload(-7, z));
    }
    shift.extend(columns(&(-5..=7).map(|z| (6, z)).collect::<Vec<_>>(), 48));
    vec![
        start,
        zipped(&[0, 11]),
        zipped(&correction(EAST, 180., 0)),
        shift,
        zipped(&[0, 12]),
        unload(0, 0),
        columns(&[(0, 0)], 16),
        zipped(BYE),
    ]
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_burst_spawn_traversal_and_replacement() {
    let mut gpu = Offscreen::new().unwrap();
    let window = WindowId::dummy();
    let base = tempfile::tempdir().unwrap();
    write_tile(base.path(), "blocks/stone", &[[255, 0, 0]]);
    write_tile(base.path(), "blocks/dirt", &[[0, 0, 255]]);
    let (mut account, gate, writes) = burst_fixture();
    let mut session = viewport::connect(
        window,
        gpu.device(),
        capture::FORMAT,
        Terrain::load(Some(base.path()), &[]).unwrap(),
        &mut account,
        Instant::now() + Duration::from_secs(15),
    )
    .unwrap();
    let written = || writes.lock().unwrap().len();
    let assert_reply = |offset, expected: &[u8]| {
        assert_eq!(&writes.lock().unwrap()[offset..], zipped(expected));
    };
    let before = written();
    let now = Instant::now();
    assert!(matches!(next(&mut session, now), Event::Join(_)));
    assert_eq!(written(), before);
    assert_eq!(next(&mut session, now), Event::Correction);
    assert_reply(before, SETTINGS);
    let before = written();
    for _ in 0..34 {
        assert_eq!(next(&mut session, now), Event::Terrain);
    }
    assert_eq!(next(&mut session, now), Event::Object);
    assert_eq!(sample(&mut session, now), Step::Pending);
    let mut ack = correction([-8.5, 3., 20.], 180., 0);
    ack[0] = 6;
    assert_reply(before, &ack);
    session
        .window_event(window, &WindowEvent::Focused(true))
        .unwrap();
    session.set_captured(true).unwrap();
    let mut opts = reconnect_options();
    opts.upload.bytes = 0;
    let (_, frame) = draw(&mut gpu, &mut session, now, &opts);
    let frame = frame.unwrap().unwrap();
    assert_eq!((frame.sections.sent, frame.sections.pending), (8, 161));
    assert!(frame.gpu.pending > 0 && frame.observation.is_none());

    let before = written();
    gate.store(1, Ordering::Release);
    assert_eq!(next(&mut session, now), Event::KeepAlive(11));
    assert_eq!(sample(&mut session, now), Step::Pending);
    assert_reply(before, &[0, 11]);

    // Drain only the first eight published sections. Near-camera terrain
    // should be visible while 161 distant sections still await publication.
    opts.sections = 0;
    opts.upload = Budget::default();
    let mut visible = false;
    for _ in 0..150 {
        let (pixels, frame) = draw(&mut gpu, &mut session, now, &opts);
        let frame = frame.unwrap().unwrap();
        assert_eq!(frame.sections.pending, 161);
        assert!(frame.observation.is_none());
        if frame.gpu.pending == 0 && frame.gpu.deferred_bytes == 0 {
            visible = rgb(&pixels, UPDATE)
                .as_chunks::<3>()
                .0
                .iter()
                .all(|p| p[0] > 100 && p[1..] == [0, 0]);
            break;
        }
    }
    assert!(visible, "nearby marker missing from first eight sections");
    opts.sections = 8;
    opts.upload.bytes = 0;
    let mut stalled = false;
    for _ in 0..4 {
        let frame = draw(&mut gpu, &mut session, now, &opts).1.unwrap().unwrap();
        assert!(frame.sections.pending > 0 && frame.gpu.pending > 0);
        assert_eq!(frame.gpu.uploaded, 0);
        if frame.sections.sent == 0 {
            stalled = true;
            break;
        }
    }
    assert!(stalled, "blocked uploads kept admitting distant sections");
    session
        .device_event(&DeviceEvent::MouseMotion { delta: (20., 0.) })
        .unwrap();
    let due = now + Duration::from_millis(50);
    let before = written();
    assert_eq!(sample(&mut session, due), Step::Pending);
    let look = [
        [5].as_slice(),
        &183f32.to_be_bytes(),
        &0f32.to_be_bytes(),
        &[1],
    ]
    .concat();
    assert_reply(before, &look);

    gate.store(2, Ordering::Release);
    let before = written();
    assert_eq!(next(&mut session, due), Event::Correction);
    assert_eq!(sample(&mut session, due), Step::Pending);
    let mut ack = correction(EAST, 180., 0);
    ack[0] = 6;
    assert_reply(before, &ack);

    gate.store(3, Ordering::Release);
    for _ in 0..16 {
        assert_eq!(next(&mut session, due), Event::Terrain);
    }
    let frame = draw(&mut gpu, &mut session, due, &opts).1.unwrap().unwrap();
    assert!(frame.sections.pending > 0 && frame.gpu.pending > 0);
    let before = written();
    gate.store(4, Ordering::Release);
    assert_eq!(next(&mut session, due), Event::KeepAlive(12));
    assert_eq!(sample(&mut session, due), Step::Pending);
    assert_reply(before, &[0, 12]);

    opts.upload = Budget::default();
    opts.observe = Some((EAST_MARKER, 9));
    let (east, frame) = settle(&mut gpu, &mut session, due, &opts);
    assert_eq!(frame.observation.unwrap().state, 48);
    assert!(
        rgb(&east, UPDATE)
            .as_chunks::<3>()
            .0
            .iter()
            .all(|p| p[..2] == [0, 0] && p[2] > 100)
    );
    let (stable, again) = settle(&mut gpu, &mut session, due, &opts);
    assert_eq!(again.observation, frame.observation);
    assert_eq!(stable, east);
    // Check all 13 newly submitted sections and every retired coordinate.
    for z in -5..=7 {
        for (column, expected) in [(-7, None), (6, Some(16))] {
            opts.observe = Some(([column * 16, 2, z * 16], 9));
            let frame = draw(&mut gpu, &mut session, due, &opts).1.unwrap().unwrap();
            assert_eq!(frame.observation.map(|obs| obs.state), expected);
        }
    }
    opts.observe = Some((EAST_MARKER, 9));
    opts.sections = 0;
    let blue = rgb(&east, UPDATE);
    for phase in [5, 6] {
        gate.store(phase, Ordering::Release);
        assert_eq!(next(&mut session, due), Event::Terrain);
        let (pixels, result) = draw(&mut gpu, &mut session, due, &opts);
        let frame = result.unwrap().unwrap();
        assert_eq!(frame.sections.sent, 0);
        assert!(frame.observation.is_none());
        assert!(
            rgb(&pixels, UPDATE)
                .as_chunks::<3>()
                .0
                .iter()
                .zip(blue.as_chunks::<3>().0)
                .all(|(current, stale)| current != stale)
        );
    }
    opts.sections = 8;
    let (replaced, frame) = settle(&mut gpu, &mut session, due, &opts);
    assert_eq!(frame.observation.unwrap().state, 16);
    assert!(
        rgb(&replaced, UPDATE)
            .as_chunks::<3>()
            .0
            .iter()
            .all(|p| p[0] > 100 && p[1..] == [0, 0])
    );
    gate.store(7, Ordering::Release);
    assert_eq!(next(&mut session, due), Event::Disconnect);
    assert!(!session.is_captured());
    assert!(matches!(
        draw(&mut gpu, &mut session, due, &opts).1,
        Err(Error::Closed)
    ));
}
