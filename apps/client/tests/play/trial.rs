//! Retain observations only from two pairs of independently admitted in-memory sessions.
use super::*;
use kestrel_client::desktop::KeyStroke;
use std::sync::atomic::Ordering;
use winit::{
    event::ElementState,
    keyboard::{KeyCode, PhysicalKey},
};

const SPAWN: [f64; 3] = [8.5, 3., 15.4];
const RECONNECT: [f64; 3] = [8.5, 3., 16.6];

const BLOCK: [i32; 3] = [8, 4, 20];

fn transcript(reconnect: bool) -> Vec<Vec<u8>> {
    let feet = if reconnect { RECONNECT } else { SPAWN };
    let mut start = [
        frame(&[3, 0]),
        zipped(SUCCESS),
        zipped(JOIN),
        zipped(&correction(feet, 0., 0)),
        walk::column(0, Some(16)),
        walk::column(1, Some(if reconnect { 16 } else { 48 })),
    ]
    .concat();
    let mut sheep = animal(9, 91, 20);
    sheep[3..7].copy_from_slice(&224i32.to_be_bytes());
    if reconnect {
        vec![start, zipped(&sheep), zipped(BYE)]
    } else {
        start.extend(zipped(&sheep));
        let edit = [&[0x23][..], &packed(BLOCK), &[16]].concat();
        vec![
            start,
            zipped(&edit),
            zipped(&[0x1c, 9, 0, 32, 127]),
            zipped(BYE),
        ]
    }
}

struct Shot {
    stage: &'static str,
    pixels: Vec<u8>,
    frame: Encoded,
}

fn capture<T: Read + Write>(
    gpu: &mut Offscreen,
    session: &mut Viewport<T>,
    now: Instant,
    stage: &'static str,
) -> Shot {
    let options = Options {
        observe: Some((BLOCK, 9)),
        ..reconnect_options()
    };
    let (pixels, frame) = settle(gpu, session, now, &options);
    Shot {
        stage,
        pixels,
        frame,
    }
}

fn record_session(
    gpu: &mut Offscreen,
    pack: &Path,
    reconnect: bool,
    shots: &mut Vec<Shot>,
) -> Value {
    let spawn = if reconnect { RECONNECT } else { SPAWN };
    let script: fn() -> Vec<Vec<u8>> = if reconnect {
        || transcript(true)
    } else {
        || transcript(false)
    };
    let (mut account, phase, writes) = super::super::staged_fixture(script);
    let window = WindowId::dummy();
    let mut session = viewport::connect(
        window,
        gpu.device(),
        capture::FORMAT,
        Terrain::load(Some(pack), &[]).unwrap(),
        &mut account,
        Instant::now() + Duration::from_secs(15),
    )
    .unwrap();
    session.begin_trial().unwrap();
    assert_eq!(session.begin_trial(), Err(Error::Phase));
    let mut now = Instant::now();
    assert!(matches!(next(&mut session, now), Event::Join(_)));
    if reconnect {
        assert!(
            draw(gpu, &mut session, now, &reconnect_options())
                .1
                .unwrap()
                .is_none()
        );
    }
    assert_eq!(next(&mut session, now), Event::Correction);
    for _ in 0..2 {
        assert_eq!(next(&mut session, now), Event::Terrain);
    }
    if reconnect {
        shots.push(capture(gpu, &mut session, now, "empty"));
        phase.store(1, Ordering::Release);
        assert_eq!(next(&mut session, now), Event::Object);
        let mut stalled = Options {
            observe: Some((BLOCK, 9)),
            ..reconnect_options()
        };
        stalled.upload.bytes = 0;
        let (pixels, frame) = draw(gpu, &mut session, now, &stalled);
        let frame = frame.unwrap().unwrap();
        assert!(frame.gpu.deferred_bytes > 0 && frame.observation.is_none());
        assert_eq!(pixels, shots.last().unwrap().pixels);
        shots.push(capture(gpu, &mut session, now, "restored"));
    } else {
        assert_eq!(next(&mut session, now), Event::Object);
        shots.push(capture(gpu, &mut session, now, "before"));
        phase.store(1, Ordering::Release);
        assert_eq!(next(&mut session, now), Event::Terrain);
        shots.push(capture(gpu, &mut session, now, "after"));
        phase.store(2, Ordering::Release);
        assert_eq!(next(&mut session, now), Event::Object);
        shots.push(capture(gpu, &mut session, now, "hidden"));
    }
    assert_eq!(sample(&mut session, now), Step::Pending);
    assert!(session.take_trial().is_none());
    let offset = writes.lock().unwrap().len();
    let tick = Duration::from_millis(50);
    let ticks = if reconnect { 0 } else { 12 };
    session
        .window_event(window, &WindowEvent::Focused(true))
        .unwrap();
    session.set_captured(true).unwrap();
    assert!(session.is_captured());
    let w = |state| KeyStroke {
        physical_key: PhysicalKey::Code(KeyCode::KeyW),
        state,
        repeat: false,
        synthetic: false,
    };
    if !reconnect {
        session
            .keyboard_event(window, w(ElementState::Pressed))
            .unwrap();
        for _ in 0..ticks {
            now += tick;
            assert_eq!(sample(&mut session, now), Step::Pending);
        }
        session
            .keyboard_event(window, w(ElementState::Released))
            .unwrap();
    }
    now += tick;
    assert_eq!(sample(&mut session, now), Step::Pending);
    if !reconnect {
        shots.push(capture(gpu, &mut session, now, "walked"));
    }
    phase.store(if reconnect { 2 } else { 3 }, Ordering::Release);
    assert_eq!(next(&mut session, now), Event::Disconnect);
    let report = session.take_trial().expect("clean session report");
    assert!(session.take_trial().is_none());

    let mut final_feet = spawn;
    let written = writes.lock().unwrap();
    let mut bytes = &written[offset..];
    let framing = Framing::negotiated(&[0]).unwrap();
    for _ in 0..ticks {
        final_feet[2] += 0.1;
        let packet = framing.read(&mut bytes).unwrap();
        assert_eq!(packet.id(), 4);
        let expected: Vec<u8> = final_feet
            .into_iter()
            .flat_map(f64::to_be_bytes)
            .chain([1])
            .collect();
        assert_eq!(packet.payload(), expected);
    }
    let idle = framing.read(&mut bytes).unwrap();
    assert_eq!((idle.id(), idle.payload()), (3, [1].as_slice()));
    assert!(bytes.is_empty());
    assert_eq!((report.dimension, report.mode), (0, 0));
    assert_eq!(report.spawn.feet, spawn);
    assert_eq!((report.spawn.yaw, report.spawn.pitch), (0., 0.));
    assert_eq!((report.held_ticks, report.steps), (ticks, ticks));
    assert_eq!(report.released, !reconnect);
    assert_eq!(report.corrections, 0);
    assert_eq!(report.final_feet, final_feet);
    json!({
        "dimension": report.dimension,
        "mode": report.mode,
        "feet": report.spawn.feet,
        "facing": [report.spawn.yaw, report.spawn.pitch],
        "held_ticks": report.held_ticks,
        "steps": report.steps,
        "released": report.released,
        "corrections": report.corrections,
        "final_feet": report.final_feet,
    })
}

fn check_frames(shots: &[Shot]) {
    let [before, after, hidden, walked, empty, restored] = shots else {
        panic!("expected six trial stages");
    };
    let initial = before.frame.observation.unwrap();
    let edited = after.frame.observation.unwrap();
    assert_eq!((initial.state, edited.state), (48, 16));
    assert_eq!(initial.entity_revision, edited.entity_revision);
    assert!(initial.section_revision < edited.section_revision);
    assert_eq!(restored.frame.observation.unwrap().state, 16);
    for shot in [hidden, walked, empty] {
        assert!(shot.frame.observation.is_none());
    }
    for shot in shots {
        let channel = if shot.stage == "before" { 2 } else { 0 };
        assert!(
            rgb(&shot.pixels, UPDATE)
                .as_chunks::<3>()
                .0
                .iter()
                .all(|p| { p[channel] > 100 && p[1] == 0 && p[2 - channel] == 0 })
        );
    }
    let sheep_at_spawn = [92, 47, 2, 2];
    let sheep_at_reconnect = [102, 47, 2, 2];
    assert_eq!(
        rgb(&before.pixels, sheep_at_spawn),
        rgb(&after.pixels, sheep_at_spawn)
    );
    for (visible, absent, area) in [
        (after, hidden, sheep_at_spawn),
        (restored, empty, sheep_at_reconnect),
    ] {
        let present = rgb(&visible.pixels, area);
        let background = rgb(&absent.pixels, area);
        assert!(
            present
                .as_chunks::<3>()
                .0
                .iter()
                .zip(background.as_chunks::<3>().0)
                .all(|(a, b)| a != b)
        );
    }
    let edge = [75, 48, 1, 1];
    assert_ne!(rgb(&hidden.pixels, edge), rgb(&walked.pixels, edge));
    assert_eq!(
        rgb(&walked.pixels, edge),
        rgb(&walked.pixels, [64, 48, 1, 1])
    );
    assert_eq!(
        walked.pixels, empty.pixels,
        "new session differs at the same position"
    );
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_trial_records_two_encrypted_walk_and_reconnect_pairs() {
    let mut gpu = Offscreen::new().unwrap();
    let pack = tempfile::tempdir().unwrap();
    write_tile(pack.path(), "blocks/stone", &[[255, 0, 0]]);
    write_tile(pack.path(), "blocks/dirt", &[[0, 0, 255]]);
    let keep = std::env::var_os("KESTREL_KEEP_TRIAL").as_deref() == Some(std::ffi::OsStr::new("1"));
    let dir = if keep {
        let out = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../out");
        std::fs::create_dir_all(&out).unwrap();
        tempfile::Builder::new()
            .prefix("trial-")
            .tempdir_in(out)
            .unwrap()
    } else {
        tempfile::tempdir().unwrap()
    };
    let mut runs = Vec::new();
    let mut frames = Vec::new();
    for run in 1..=2 {
        let mut shots = Vec::new();
        let initial = record_session(&mut gpu, pack.path(), false, &mut shots);
        let reconnect = record_session(&mut gpu, pack.path(), true, &mut shots);
        runs.push(json!({"initial": initial, "reconnect": reconnect}));
        check_frames(&shots);
        let mut record = serde_json::Map::new();
        for Shot {
            stage,
            pixels,
            frame,
        } in shots
        {
            record.insert(
                stage.to_owned(),
                super::trial_frames::save(dir.path(), run, stage, &pixels, &frame),
            );
        }
        frames.push(record);
    }
    assert_eq!(runs[0], runs[1]);
    std::fs::write(
        dir.path().join("trial.json"),
        json!({"evidence": "fixture", "runs": runs, "frames": frames}).to_string(),
    )
    .unwrap();
    if keep {
        println!(
            "Kestrel trial: {}",
            dir.keep().file_name().unwrap().to_str().unwrap()
        );
    }
}
