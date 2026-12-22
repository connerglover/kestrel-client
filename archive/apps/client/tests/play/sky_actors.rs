//! Frozen time readings over the encrypted in-memory viewport transcript.
use super::*;

fn frozen(day: i64) -> Vec<u8> {
    let mut packet = vec![0x03];
    packet.extend(42_i64.to_be_bytes());
    packet.extend(day.to_be_bytes());
    zipped(&packet)
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_actor_dims_at_midnight_and_recovers_at_noon_across_device_rebind() {
    let (mut account, phase, _) = staged_fixture(|| {
        vec![
            [transcript(false), frozen(-6_000)].concat(),
            frozen(-18_000),
            frozen(-6_000),
            zipped(&[0x1c, 9, 0, 32, 127]), // Hide the actor at noon.
            zipped(BYE),
        ]
    });
    let mut gpu = Offscreen::new().unwrap();
    let mut session = viewport::connect(
        WindowId::dummy(),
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
    for _ in 0..11 {
        assert_eq!(next(&mut session, now), Event::Terrain);
    }
    assert_eq!(next(&mut session, now), Event::Object);
    assert_eq!(next(&mut session, now), Event::Time);
    let options = reconnect_options();
    let (noon, first) = settle(&mut gpu, &mut session, now, &options);
    assert_eq!(first.observation.unwrap().state, 16);
    let unchanged = |frame: &Encoded| {
        assert_eq!(frame.pose, first.pose);
        assert_eq!(frame.observation, first.observation);
        assert_eq!(frame.resource_revision, first.resource_revision);
    };

    phase.store(1, Ordering::Release);
    assert_eq!(next(&mut session, now), Event::Time);
    let (night, dark) = settle(&mut gpu, &mut session, now, &options);
    unchanged(&dark);
    assert_eq!(dark.gpu.uploaded, 0);

    let mut replacement = Offscreen::new().unwrap();
    session
        .rebind(replacement.device(), replacement.queue(), capture::FORMAT)
        .unwrap();
    drop(gpu);
    let (rebound, recovered) = settle(&mut replacement, &mut session, now, &options);
    unchanged(&recovered);
    assert_eq!(rgb(&rebound, MARKER), rgb(&night, MARKER));

    phase.store(2, Ordering::Release);
    assert_eq!(next(&mut session, now), Event::Time);
    let (restored, last) = settle(&mut replacement, &mut session, now, &options);
    unchanged(&last);
    assert_eq!(last.gpu.uploaded, 0);
    assert_eq!(restored, noon);

    // Only compare pixels demonstrably covered by the actor. The sky behind
    // the marker also changes color on the two time updates.
    phase.store(3, Ordering::Release);
    assert_eq!(next(&mut session, now), Event::Object);
    let (hidden, frame) = settle(&mut replacement, &mut session, now, &options);
    assert!(frame.observation.is_none());
    let visible = rgb(&noon, MARKER);
    let background = rgb(&hidden, MARKER);
    let midnight = rgb(&night, MARKER);
    assert_ne!(visible, background);
    for ((day, sky), dark) in visible
        .as_chunks::<3>()
        .0
        .iter()
        .zip(background.as_chunks::<3>().0)
        .zip(midnight.as_chunks::<3>().0)
    {
        if day != sky {
            assert!(
                day.iter().zip(dark).all(|(a, b)| a > b),
                "{day:?} -> {dark:?}"
            );
        }
    }
    phase.store(4, Ordering::Release);
    assert_eq!(next(&mut session, now), Event::Disconnect);
}
