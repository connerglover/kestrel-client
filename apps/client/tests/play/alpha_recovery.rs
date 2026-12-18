//! Encrypted synthetic session. Rebinding preserves the world, changing
//! dimension retires it even with an outstanding translucent mesh rebuild.
use super::alpha_reload::{GLASS, glass_transcript, red_tile};
use super::*;

const CLEAR_GLASS: u16 = 20 << 4;

fn recovery_transcript() -> Vec<Vec<u8>> {
    let mut stages = glass_transcript(CLEAR_GLASS);
    // Retire the old scene while its backing material change is still pending.
    stages.insert(1, block_edit());
    stages.insert(2, zipped(b"\x07\xff\xff\xff\xff\x01\0\x04flat"));
    stages.insert(3, zipped(&correction([-8.5, 3., 20.], 180., 0)));
    stages
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_encrypted_glass_survives_rebind_and_retires_on_dimension_change() {
    let base = tempfile::tempdir().unwrap();
    write_tile(base.path(), "blocks/stone", &[[0, 0, 255]]);
    red_tile(
        &base
            .path()
            .join("assets/minecraft/textures/blocks/glass.png"),
        128,
    );
    let mut gpu = Offscreen::new().unwrap();
    let (mut account, phase, writes) = staged_fixture(recovery_transcript);
    let mut session = viewport::connect(
        WindowId::dummy(),
        gpu.device(),
        capture::FORMAT,
        Terrain::load(Some(base.path()), &[]).unwrap(),
        &mut account,
        Instant::now() + Duration::from_secs(15),
    )
    .unwrap();
    let now = Instant::now();
    assert!(matches!(next(&mut session, now), Event::Join(_)));
    for event in [
        Event::Correction,
        Event::Terrain,
        Event::Terrain,
        Event::Object,
    ] {
        assert_eq!(next(&mut session, now), event);
    }
    assert_eq!(sample(&mut session, now), Step::Pending);
    let written = writes.lock().unwrap().len();
    let mut options = Options {
        observe: Some((GLASS, 9)),
        ..reconnect_options()
    };
    let (before, original) = settle(&mut gpu, &mut session, now, &options);
    assert_eq!(original.observation.unwrap().state, CLEAR_GLASS);
    assert!(original.gpu.geometry.blended_draws > 0);
    for pixel in rgb(&before, UPDATE).as_chunks::<3>().0.iter() {
        assert!(pixel[0] > 0 && pixel[1] == 0 && pixel[2] > 0);
    }

    let mut replacement = Offscreen::new().unwrap();
    session
        .rebind(
            replacement.device(),
            replacement.queue(),
            wgpu::TextureFormat::Bgra8UnormSrgb,
        )
        .unwrap();
    drop(gpu);
    options.upload.bytes = 0;
    let pending = draw(&mut replacement, &mut session, now, &options)
        .1
        .unwrap()
        .unwrap();
    assert!(pending.gpu.pending > 0 && pending.observation.is_none());
    options.upload = Budget::default();
    let (after, restored) = settle(&mut replacement, &mut session, now, &options);
    assert_eq!(after, before, "rebind changed the glass or its backing");
    assert!(restored.gpu.geometry.blended_draws > 0);
    assert_eq!(restored.observation, original.observation);
    assert_eq!(restored.resource_revision, original.resource_revision);
    assert_eq!(restored.pose, original.pose);
    assert!(restored.number > original.number);
    assert_eq!(writes.lock().unwrap().len(), written);

    phase.store(1, Ordering::Release);
    assert_eq!(next(&mut session, now), Event::Terrain);
    // A changed wall can still be waiting on the client side even when
    // the GPU reports no pending work. Do not reveal the retained actor.
    let sections = options.sections;
    options.sections = 0;
    let (unpublished, held) = draw(&mut replacement, &mut session, now, &options);
    let held = held.unwrap().unwrap();
    assert!(held.sections.pending > 0);
    assert_eq!(held.gpu.pending, 0);
    assert_ne!(rgb(&unpublished, MARKER), rgb(&before, MARKER));
    options.sections = sections;
    options.upload.bytes = 0;
    let pending = draw(&mut replacement, &mut session, now, &options)
        .1
        .unwrap()
        .unwrap();
    assert!(pending.gpu.pending > 0 && pending.observation.is_none());
    phase.store(2, Ordering::Release);
    assert_eq!(next(&mut session, now), Event::Respawn);
    options.upload = Budget::default();
    assert!(
        draw(&mut replacement, &mut session, now, &options)
            .1
            .unwrap()
            .is_none()
    );
    phase.store(3, Ordering::Release);
    assert_eq!(next(&mut session, now), Event::Correction);
    let (empty, cleared) = settle(&mut replacement, &mut session, now, &options);
    assert!(cleared.observation.is_none());
    assert_eq!(cleared.gpu.geometry.draws, 0);
    assert_eq!(cleared.gpu.geometry.blended_draws, 0);
    assert_ne!(rgb(&empty, UPDATE), rgb(&before, UPDATE));
    assert_ne!(rgb(&empty, MARKER), rgb(&before, MARKER));
    assert_eq!(rgb(&unpublished, MARKER), rgb(&empty, MARKER));
    phase.store(4, Ordering::Release);
    assert_eq!(next(&mut session, now), Event::Disconnect);
}
