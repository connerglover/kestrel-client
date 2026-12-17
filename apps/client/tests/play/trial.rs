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

fn transcript(feet: [f64; 3]) -> Vec<Vec<u8>> {
    vec![
        [
            frame(&[3, 0]),
            zipped(SUCCESS),
            zipped(JOIN),
            zipped(&correction(feet, 0., 0)),
            walk::column(0, true),
            walk::column(1, true),
        ]
        .concat(),
        zipped(BYE),
    ]
}

fn record_session(gpu: &Offscreen, reconnect: bool) -> Value {
    let spawn = if reconnect { RECONNECT } else { SPAWN };
    let script: fn() -> Vec<Vec<u8>> = if reconnect {
        || transcript(RECONNECT)
    } else {
        || transcript(SPAWN)
    };
    let (mut account, phase, writes) = super::super::staged_fixture(script);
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
    session.begin_trial().unwrap();
    assert_eq!(session.begin_trial(), Err(Error::Phase));
    let mut now = Instant::now();
    assert!(matches!(next(&mut session, now), Event::Join(_)));
    assert_eq!(next(&mut session, now), Event::Correction);
    for _ in 0..2 {
        assert_eq!(next(&mut session, now), Event::Terrain);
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
    phase.store(1, Ordering::Release);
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

#[test]
#[ignore = "requires wgpu"]
fn gpu_trial_records_two_encrypted_walk_and_reconnect_pairs() {
    let gpu = Offscreen::new().unwrap();
    let mut runs = Vec::new();
    for _ in 0..2 {
        let initial = record_session(&gpu, false);
        let reconnect = record_session(&gpu, true);
        runs.push(json!({"initial": initial, "reconnect": reconnect}));
    }
    assert_eq!(runs[0], runs[1]);
    if std::env::var_os("KESTREL_KEEP_TRIAL").as_deref() == Some(std::ffi::OsStr::new("1")) {
        let out = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../out");
        std::fs::create_dir_all(&out).unwrap();
        let dir = tempfile::Builder::new()
            .prefix("trial-")
            .tempdir_in(out)
            .unwrap();
        std::fs::write(
            dir.path().join("trial.json"),
            json!({"evidence": "fixture", "runs": runs}).to_string(),
        )
        .unwrap();
        println!(
            "Kestrel trial: {}",
            dir.keep().file_name().unwrap().to_str().unwrap()
        );
    }
}
