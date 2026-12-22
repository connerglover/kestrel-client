//! Local pack changes over one encrypted in-memory play session.
use super::*;
use kestrel_client::resource_update::{Rejected, channel};

pub(super) const GLASS: [i32; 3] = [POS[0], POS[1], POS[2] + 1];
const LIME: u16 = (95 << 4) | 5;

pub(super) fn glass_transcript(state: u16) -> Vec<Vec<u8>> {
    // Place glass across the column boundary in front of the stone at POS.
    let mut edit = vec![0x23];
    edit.extend(packed(GLASS));
    edit.extend(sized(usize::from(state)));
    let mut actor = animal(9, 91, 15);
    actor[3..7].copy_from_slice(&(-224i32).to_be_bytes());
    vec![
        [
            frame(&[3, 0]),
            zipped(SUCCESS),
            zipped(JOIN),
            zipped(&correction([-8.5, 3., 20.], 180., 0)),
            zipped(&bulk()),
            zipped(&edit),
            zipped(&actor),
        ]
        .concat(),
        zipped(BYE),
    ]
}

pub(super) fn red_tile(path: &Path, alpha: u8) {
    let mut encoder = png::Encoder::new(std::fs::File::create(path).unwrap(), 2, 2);
    encoder.set_color(png::ColorType::Rgba);
    let mut writer = encoder.write_header().unwrap();
    writer
        .write_image_data(&[255, 0, 0, alpha].repeat(4))
        .unwrap();
    writer.finish().unwrap();
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_encrypted_glass_reload_preserves_geometry_and_restores_fallback() {
    let packs = tempfile::tempdir().unwrap();
    let base = packs.path().join("base");
    write_tile(&base, "blocks/stone", &[[0, 0, 255]]);
    let layer = packs.path().join("override");
    let tile = layer.join("assets/minecraft/textures/blocks/glass_lime.png");
    std::fs::create_dir_all(tile.parent().unwrap()).unwrap();
    std::fs::write(
        layer.join("pack.mcmeta"),
        br#"{"pack":{"pack_format":1,"description":"Alpha test"}}"#,
    )
    .unwrap();

    let mut gpu = Offscreen::new().unwrap();
    let (mut account, phase, writes) = staged_fixture(|| glass_transcript(LIME));
    let (sender, receiver) = channel();
    let mut session = viewport::connect(
        WindowId::dummy(),
        gpu.device(),
        capture::FORMAT,
        Terrain::load(Some(&base), &[]).unwrap(),
        &mut account,
        Instant::now() + Duration::from_secs(15),
    )
    .unwrap()
    .with_resource_updates(receiver);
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
    let sent = writes.lock().unwrap().len();
    let mut options = Options {
        observe: Some((GLASS, 9)),
        ..reconnect_options()
    };
    let (original, first) = settle(&mut gpu, &mut session, now, &options);
    let observation = first.observation.unwrap();
    assert_eq!(observation.state, LIME);
    assert_eq!(first.resource_revision, 1);
    assert!(first.gpu.geometry.blended_draws > 0);

    // No section uploads allowed during reload. Only the single actor may
    // refresh. A coverage change would queue a remesh and fail settlement.
    options.upload.regions = 0;
    options.upload.bytes = size_of::<kestrel_scene::gpu::Actor>() as u64;
    let mut reload = |layers: &[std::path::PathBuf], result, revision| {
        assert_eq!(
            sender.begin().unwrap().load_terrain(Some(&base), layers),
            result
        );
        let (pixels, frame) = draw(&mut gpu, &mut session, now, &options);
        let frame = frame.unwrap().unwrap();
        assert!(frame.settled());
        assert_eq!(frame.sections.sent, 0);
        assert_eq!(frame.gpu.completed, 0);
        assert!(frame.gpu.uploaded <= options.upload.bytes);
        assert!(frame.gpu.geometry.blended_draws > 0);
        assert_eq!(frame.observation, Some(observation));
        assert_eq!(frame.resource_revision, revision);
        assert_eq!(rgb(&pixels, MARKER), rgb(&original, MARKER));
        pixels
    };
    let selected = std::slice::from_ref(&layer);
    red_tile(&tile, 128);
    let mixed = reload(selected, Ok(()), 2);
    assert_ne!(rgb(&mixed, UPDATE), rgb(&original, UPDATE));
    std::fs::write(&tile, b"bad PNG").unwrap();
    assert_eq!(reload(selected, Err(Rejected::Load), 2), mixed);

    red_tile(&tile, 0);
    let clear = reload(selected, Ok(()), 3);
    for (mix, backing) in rgb(&mixed, UPDATE)
        .as_chunks::<3>()
        .0
        .iter()
        .zip(rgb(&clear, UPDATE).as_chunks::<3>().0.iter())
    {
        assert_eq!(&backing[..2], &[0, 0]);
        assert!(mix[0] > 0 && mix[1] == 0 && mix[2] > 0 && mix[2] < backing[2]);
    }
    assert_eq!(reload(&[], Ok(()), 4), original);
    phase.store(1, Ordering::Release);
    assert_eq!(next(&mut session, now), Event::Disconnect);
    assert_eq!(writes.lock().unwrap().len(), sent);
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_encrypted_server_pack_decline_preserves_local_override() {
    const HASH: &[u8] = b"0123456789abcdef0123456789abcdef01234567";
    let (mut account, phase, writes) = staged_fixture(|| {
        let mut stages = glass_transcript(LIME);
        let mut offer = vec![0x48];
        offer.extend(frame(b"https://example.invalid/pack.zip"));
        offer.extend(frame(HASH));
        stages.insert(1, zipped(&offer));
        stages
    });
    let pack = tempfile::tempdir().unwrap();
    std::fs::write(
        pack.path().join("pack.mcmeta"),
        br#"{"pack":{"pack_format":1,"description":"Local override"}}"#,
    )
    .unwrap();
    write_tile(pack.path(), "blocks/stone", &[[0, 0, 255]]);
    red_tile(
        &pack
            .path()
            .join("assets/minecraft/textures/blocks/glass_lime.png"),
        128,
    );
    let mut gpu = Offscreen::new().unwrap();
    let mut session = viewport::connect(
        WindowId::dummy(),
        gpu.device(),
        capture::FORMAT,
        Terrain::load(None, &[pack.path().to_owned()]).unwrap(),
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
    let options = Options {
        observe: Some((GLASS, 9)),
        ..reconnect_options()
    };
    let (before, original) = settle(&mut gpu, &mut session, now, &options);
    assert_eq!(original.observation.unwrap().state, LIME);
    // Red glass over blue stone distinguishes the local pack from fallback.
    for pixel in rgb(&before, UPDATE).as_chunks::<3>().0 {
        assert!(pixel[0] > 0 && pixel[1] == 0 && pixel[2] > 0);
    }

    let offset = writes.lock().unwrap().len();
    phase.store(1, Ordering::Release);
    assert_eq!(next(&mut session, now), Event::PackDeclined);
    assert_eq!(sample(&mut session, now), Step::Pending);
    let mut decline = vec![0x19];
    decline.extend(frame(HASH));
    decline.push(1);
    assert_eq!(&writes.lock().unwrap()[offset..], zipped(&decline));

    let (after, retained) = settle(&mut gpu, &mut session, now, &options);
    assert_eq!(retained.resource_revision, original.resource_revision);
    assert_eq!(retained.observation, original.observation);
    assert_eq!(after, before);
    phase.store(2, Ordering::Release);
    assert_eq!(next(&mut session, now), Event::Disconnect);
}
