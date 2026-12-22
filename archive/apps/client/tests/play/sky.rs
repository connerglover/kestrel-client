//! Fixed-camera captures from a scripted encrypted connection.
use super::*;

fn time(day: i64) -> Vec<u8> {
    let mut body = vec![3];
    body.extend(41_i64.to_be_bytes());
    body.extend(day.to_be_bytes());
    zipped(&body)
}

fn transcript() -> Vec<Vec<u8>> {
    let level = |reason, value: f32| {
        let mut body = vec![0x2b, reason];
        body.extend(value.to_be_bytes());
        zipped(&body)
    };
    vec![
        [
            frame(&[3, 0]),
            zipped(SUCCESS),
            zipped(JOIN),
            zipped(&correction([8.5, 3., 15.4], 0., 0)),
            flat_column(0),
            flat_column(1),
        ]
        .concat(),
        time(-6000),
        level(7, 1.),
        level(8, 1.),
        [level(8, 0.), level(7, 0.), time(-18000)].concat(),
        time(-6000),
        time(0),
        time(0),
        zipped(BYE),
    ]
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_encrypted_daylight() {
    let mut gpu = Offscreen::new().unwrap();
    let pack = tempfile::tempdir().unwrap();
    write_tile(pack.path(), "blocks/stone", &[[255, 0, 0]]);
    write_tile(pack.path(), "blocks/dirt", &[[0, 0, 255]]);
    let (mut account, phase, _) = staged_fixture(transcript);
    let mut session = viewport::connect(
        WindowId::dummy(),
        gpu.device(),
        capture::FORMAT,
        Terrain::load(Some(pack.path()), &[]).unwrap(),
        &mut account,
        Instant::now() + Duration::from_secs(15),
    )
    .unwrap();
    let now = Instant::now();
    assert!(matches!(next(&mut session, now), Event::Join(_)));
    for expected in [Event::Correction, Event::Terrain, Event::Terrain] {
        assert_eq!(next(&mut session, now), expected);
    }
    let options = Options {
        observe: None,
        ..reconnect_options()
    };
    let (_, baseline) = settle(&mut gpu, &mut session, now, &options);
    let mut captures = Vec::new();
    for (index, (name, event)) in [
        ("noon", Event::Time),
        ("rain", Event::Weather),
        ("storm", Event::Weather),
        ("night", Event::Time),
        ("restored", Event::Time),
    ]
    .into_iter()
    .enumerate()
    {
        phase.store(index + 1, Ordering::Release);
        if name == "night" {
            for _ in 0..2 {
                assert_eq!(next(&mut session, now), Event::Weather);
            }
        }
        assert_eq!(next(&mut session, now), event);
        let (pixels, frame) = settle(&mut gpu, &mut session, now, &options);
        assert_eq!(frame.pose, baseline.pose);
        assert_eq!(frame.gpu.uploaded, 0);
        assert_eq!(
            frame.gpu.geometry.uniform_bytes,
            if index == 0 { 0 } else { 48 }
        );
        let (repeat, unchanged) = settle(&mut gpu, &mut session, now, &options);
        assert_eq!(unchanged.gpu.geometry.uniform_bytes, 0);
        assert_eq!(repeat, pixels);
        captures.push((name, pixels));
    }
    assert_eq!(captures[0].1, captures[4].1);
    for rect in [[4, 4, 4, 4], UPDATE] {
        let blue = |i: usize| rgb(&captures[i].1, rect)[2];
        assert!(blue(0) > blue(1) && blue(1) > blue(2) && blue(2) > blue(3));
    }
    // Complete a moving time packet, then sample without new I/O. Receiving
    // the identical pair again must restart interpolation at the new instant.
    phase.store(6, Ordering::Release);
    assert_eq!(next(&mut session, now), Event::Time);
    let (dawn, _) = settle(&mut gpu, &mut session, now, &options);
    let later = now + Duration::from_secs(15);
    let (brighter, _) = settle(&mut gpu, &mut session, later, &options);
    assert!(rgb(&brighter, UPDATE)[2] > rgb(&dawn, UPDATE)[2]);
    phase.store(7, Ordering::Release);
    assert_eq!(next(&mut session, later), Event::Time);
    assert_eq!(settle(&mut gpu, &mut session, later, &options).0, dawn);
    phase.store(8, Ordering::Release);
    assert_eq!(next(&mut session, later), Event::Disconnect);

    if std::env::var_os("KESTREL_KEEP_SKY").as_deref() == Some(std::ffi::OsStr::new("1")) {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../out");
        std::fs::create_dir_all(&root).unwrap();
        let dir = tempfile::Builder::new()
            .prefix("sky-")
            .tempdir_in(root)
            .unwrap();
        let mut frames = json!({});
        for (stage, pixels) in captures {
            frames[stage] = json!(save_png(&dir.path().join(format!("{stage}.png")), &pixels));
        }
        let report = json!({"schema":1, "evidence":"fixture", "frames":frames});
        std::fs::write(dir.path().join("sky.json"), report.to_string()).unwrap();
        println!(
            "Kestrel sky: {}",
            dir.keep().file_name().unwrap().to_str().unwrap()
        );
    }
}
