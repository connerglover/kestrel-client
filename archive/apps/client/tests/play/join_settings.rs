//! Each encrypted connection announces settings once, even across respawns.
use super::*;

fn connect<const THRESHOLD: u8>(scene: &mut Scene, expected: &[u8]) {
    let (mut account, phase, writes) = staged_fixture(|| {
        vec![
            [
                frame(&[3, THRESHOLD]),
                zipped(SUCCESS),
                zipped(JOIN),
                zipped(b"\x07\0\0\0\0\x01\0\x04flat"),
                zipped(b"\x07\xff\xff\xff\xff\x01\0\x04flat"),
            ]
            .concat(),
            frame(&[&[0][..], BYE].concat()),
        ]
    });
    let deadline = Instant::now() + Duration::from_secs(15);
    let mut pump = login_local(scene, &mut account, deadline).unwrap();
    let offset = writes.lock().unwrap().len();
    let now = Instant::now();
    let mut next = |dimension| {
        for _ in 0..64 {
            let step = pump.poll(scene, now).unwrap();
            if step == Step::Progress {
                continue;
            }
            if let Some(dimension) = dimension {
                assert_eq!(pump.session(scene).unwrap().dimension(), Some(dimension));
            }
            return step;
        }
        panic!("encrypted join transcript did not advance")
    };
    assert!(matches!(next(Some(0)), Step::Event(Event::Join(_))));
    assert_eq!(writes.lock().unwrap().len(), offset);
    // Both respawns are already readable. The first must wait for all
    // partial writes of the settings frame, and neither may queue a copy.
    for dimension in [0, -1] {
        assert_eq!(next(Some(dimension)), Step::Event(Event::Respawn));
        assert_eq!(&writes.lock().unwrap()[offset..], expected);
    }
    assert_eq!(next(Some(-1)), Step::Pending);
    assert_eq!(&writes.lock().unwrap()[offset..], expected);
    phase.store(1, Ordering::Release);
    assert_eq!(next(None), Step::Event(Event::Disconnect));
    assert_eq!(&writes.lock().unwrap()[offset..], expected);
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_encrypted_settings_once_per_join_across_respawns_and_reconnect() {
    let mut h = Harness::new(true);
    // The 11-byte settings body crosses the negotiated threshold on reconnect.
    connect::<11>(&mut h.scene, &zipped(SETTINGS));
    connect::<12>(&mut h.scene, &frame(&[&[0][..], SETTINGS].concat()));
}
