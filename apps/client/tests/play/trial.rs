//! Retain observations only from two pairs of independently admitted in-memory sessions.
use super::*;
use kestrel_client::{desktop::KeyStroke, play::Readiness, resource_update};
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

fn w(state: ElementState) -> KeyStroke {
    KeyStroke {
        physical_key: PhysicalKey::Code(KeyCode::KeyW),
        state,
        repeat: false,
        synthetic: false,
    }
}

fn stationary_trial<A: Account>(
    gpu: &Offscreen,
    account: &mut A,
    walked: bool,
) -> (Viewport<impl Read + Write + use<A>>, Instant) {
    let window = WindowId::dummy();
    let mut session = viewport::connect(
        window,
        gpu.device(),
        capture::FORMAT,
        Terrain::load(None, &[]).unwrap(),
        account,
        Instant::now() + Duration::from_secs(15),
    )
    .unwrap();
    session.begin_trial().unwrap();
    let mut now = Instant::now();
    assert!(matches!(next(&mut session, now), Event::Join(_)));
    for event in [Event::Correction, Event::Terrain, Event::Terrain] {
        assert_eq!(next(&mut session, now), event);
    }
    assert_eq!(session.readiness(), Ok(Readiness::Ready));
    session
        .window_event(window, &WindowEvent::Focused(true))
        .unwrap();
    session.set_captured(true).unwrap();
    let tick = Duration::from_millis(50);
    if walked {
        session
            .keyboard_event(window, w(ElementState::Pressed))
            .unwrap();
        now += tick;
        assert_eq!(sample(&mut session, now), Step::Pending);
        session
            .keyboard_event(window, w(ElementState::Released))
            .unwrap();
    }
    now += tick;
    assert_eq!(sample(&mut session, now), Step::Pending);
    (session, now)
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_trial_distinguishes_server_inventory_sync_from_player_selection() {
    use winit::event::{DeviceId, MouseScrollDelta, TouchPhase};

    #[derive(Clone, Copy)]
    enum Selection {
        ServerOnly,
        Digit(KeyCode),
        Wheel,
    }

    fn sync() -> Vec<Vec<u8>> {
        vec![
            transcript(true).remove(0),
            [
                zipped(&[0x2f, 0, 0, 36, 0xff, 0xff]), // Clear the first hotbar slot.
                zipped(&[0x09, 1]),                    // Server selects the second.
            ]
            .concat(),
            zipped(BYE),
        ]
    }

    let gpu = Offscreen::new().unwrap();
    for (walked, action) in [false, true].into_iter().flat_map(|walked| {
        [
            Selection::ServerOnly,
            Selection::Digit(KeyCode::Digit2),
            Selection::Digit(KeyCode::Digit3),
            Selection::Wheel,
        ]
        .map(|action| (walked, action))
    }) {
        let (mut account, phase, writes) = super::super::staged_fixture(sync);
        let (mut session, now) = stationary_trial(&gpu, &mut account, walked);
        let offset = writes.lock().unwrap().len();
        phase.store(1, Ordering::Release);
        assert_eq!(next(&mut session, now), Event::Inventory);
        assert_eq!(next(&mut session, now), Event::HeldItem);
        assert_eq!(session.selected_slot(), Ok(Some(1)));
        match action {
            Selection::ServerOnly => {}
            Selection::Digit(key) => session
                .keyboard_event(WindowId::dummy(), physical_press(key))
                .unwrap(),
            Selection::Wheel => session
                .window_event(
                    WindowId::dummy(),
                    &WindowEvent::MouseWheel {
                        device_id: DeviceId::dummy(),
                        delta: MouseScrollDelta::LineDelta(0., -1.),
                        phase: TouchPhase::Moved,
                    },
                )
                .unwrap(),
        }
        assert_eq!(sample(&mut session, now), Step::Pending);
        // A later stationary sample cannot erase an extra player action.
        let due = now + Duration::from_millis(50);
        assert_eq!(sample(&mut session, due), Step::Pending);
        let changed = matches!(action, Selection::Digit(KeyCode::Digit3) | Selection::Wheel);
        assert_eq!(
            session.selected_slot(),
            Ok(Some(if changed { 2 } else { 1 }))
        );
        phase.store(2, Ordering::Release);
        assert_eq!(next(&mut session, due), Event::Disconnect);
        let written = writes.lock().unwrap();
        let mut bytes = &written[offset..];
        let framing = Framing::negotiated(&[0]).unwrap();
        if changed {
            let slot = framing.read(&mut bytes).unwrap();
            assert_eq!((slot.id(), slot.payload()), (9, [0, 2].as_slice()));
        }
        // Digit2 selects the current slot, so there is no outbound change.
        // It still adds a player action outside the frozen input manifest.
        if !matches!(action, Selection::ServerOnly) {
            assert!(session.take_trial().is_none());
        } else {
            let report = session
                .take_trial()
                .expect("server sync preserves the trial");
            assert_eq!(report.released, walked);
            assert_eq!(report.held_ticks, u32::from(walked));
            assert_eq!(report.steps, u32::from(walked));
        }
        let idle = framing.read(&mut bytes).unwrap();
        assert_eq!((idle.id(), idle.payload()), (3, [1].as_slice()));
        assert!(bytes.is_empty());
    }
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_trial_remembers_transient_server_changes_after_recovery() {
    // Release each pair together, with no sample tick between the events.
    // A mode change matters even if both modes allow walking.
    fn changes(flags: u8, speed: f32, mode: f32, camera: u8) -> Vec<Vec<u8>> {
        let abilities = |flags, speed: f32| {
            let mut body = vec![0x39, flags];
            body.extend(0.05_f32.to_be_bytes());
            body.extend(speed.to_be_bytes());
            zipped(&body)
        };
        let game_mode = |value: f32| {
            let mut body = vec![0x2b, 3];
            body.extend(value.to_be_bytes());
            zipped(&body)
        };
        vec![
            transcript(true).remove(0),
            [
                abilities(flags, speed),
                abilities(0, 0.1),
                game_mode(mode),
                game_mode(0.),
                zipped(&[0x43, camera]),
                zipped(&[0x43, 0x42]),
            ]
            .concat(),
            zipped(BYE),
        ]
    }

    let gpu = Offscreen::new().unwrap();
    type Script = fn() -> Vec<Vec<u8>>;
    let cases: [(&str, Script, bool); 5] = [
        ("sync", || changes(0, 0.1, 0., 0x42), true),
        ("flight", || changes(6, 0.1, 0., 0x42), false),
        ("stopped", || changes(0, 0., 0., 0x42), false),
        ("mode", || changes(0, 0.1, 1., 0x42), false),
        ("camera", || changes(0, 0.1, 0., 9), false),
    ];
    for (case, script, valid) in cases {
        let (mut account, phase, writes) = super::super::staged_fixture(script);
        let (mut session, now) = stationary_trial(&gpu, &mut account, true);
        let offset = writes.lock().unwrap().len();
        phase.store(1, Ordering::Release);
        for event in [Event::Abilities, Event::GameMode, Event::Camera] {
            assert_eq!(next(&mut session, now), event, "{case}");
            assert_eq!(next(&mut session, now), event, "{case}");
            assert_eq!(session.readiness(), Ok(Readiness::Ready), "{case}");
        }
        session.set_captured(true).unwrap();
        assert!(session.is_captured());
        let due = now + Duration::from_millis(50);
        assert_eq!(sample(&mut session, due), Step::Pending);
        assert_eq!(&writes.lock().unwrap()[offset..], zipped(&[3, 1]), "{case}");
        phase.store(2, Ordering::Release);
        assert_eq!(next(&mut session, due), Event::Disconnect);
        assert_eq!(session.take_trial().is_some(), valid, "{case}");
    }
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_trial_rejects_brief_riding_or_sleep_before_an_absolute_correction() {
    fn corrected(mut changes: Vec<u8>) -> Vec<Vec<u8>> {
        changes.extend(zipped(&correction(RECONNECT, 0., 0)));
        vec![transcript(true).remove(0), changes, zipped(BYE)]
    }

    fn ride() -> Vec<Vec<u8>> {
        let attach = |vehicle: i32| {
            let mut body = vec![0x1b];
            body.extend(0x42_i32.to_be_bytes());
            body.extend(vehicle.to_be_bytes());
            body.push(0); // Mount, not leash.
            zipped(&body)
        };
        corrected([attach(9), attach(-1)].concat())
    }

    fn sleep() -> Vec<Vec<u8>> {
        let bed = [&[0x0a, 0x42][..], &packed([8, 3, 16])].concat();
        corrected([zipped(&bed), zipped(&[0x0b, 0x42, 2])].concat())
    }

    let gpu = Offscreen::new().unwrap();
    type Script = fn() -> Vec<Vec<u8>>;
    let cases: [(Script, Option<Event>); 3] = [
        (|| corrected(Vec::new()), None),
        (ride, Some(Event::Riding)),
        (sleep, Some(Event::Sleeping)),
    ];
    for (script, interruption) in cases {
        let (mut account, phase, writes) = super::super::staged_fixture(script);
        let (mut session, now) = stationary_trial(&gpu, &mut account, true);
        phase.store(1, Ordering::Release);
        // Both transitions and the correction arrive before the next input sample.
        if let Some(event) = interruption {
            assert_eq!(next(&mut session, now), event);
            assert_eq!(next(&mut session, now), event);
        }
        assert_eq!(next(&mut session, now), Event::Correction);
        assert_eq!(session.readiness(), Ok(Readiness::Ready));
        assert_eq!(sample(&mut session, now), Step::Pending);
        session.set_captured(true).unwrap();
        assert!(session.is_captured());
        let offset = writes.lock().unwrap().len();
        let due = now + Duration::from_millis(50);
        assert_eq!(sample(&mut session, due), Step::Pending);
        assert_eq!(&writes.lock().unwrap()[offset..], zipped(&[3, 1]));
        phase.store(2, Ordering::Release);
        assert_eq!(next(&mut session, due), Event::Disconnect);
        // The correction alone permits a fresh settlement.
        assert_eq!(
            session.take_trial().map(|report| report.corrections),
            interruption.is_none().then_some(1),
            "{interruption:?}"
        );
    }
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_trial_lost_support_requires_another_stationary_flush() {
    // Both the idle and one-step positions stand on (8, 2, 16).
    fn support_change(walked: bool) -> Vec<Vec<u8>> {
        let start = transcript(true).remove(0);
        let loss = if walked {
            zipped(&[&[0x23][..], &packed([8, 2, 16]), &[0]].concat())
        } else {
            walk::column(1, None)
        };
        vec![start, loss, walk::column(1, Some(16)), zipped(BYE)]
    }

    let gpu = Offscreen::new().unwrap();
    let tick = Duration::from_millis(50);
    let idle = zipped(&[3, 1]);
    enum End {
        WhileMissing,
        Restored,
        Flushed,
    }
    for (walked, end) in [false, true].into_iter().flat_map(|walked| {
        [End::WhileMissing, End::Restored, End::Flushed].map(|end| (walked, end))
    }) {
        let script: fn() -> Vec<Vec<u8>> = if walked {
            || support_change(true)
        } else {
            || support_change(false)
        };
        let (mut account, phase, writes) = super::super::staged_fixture(script);
        let (mut session, mut now) = stationary_trial(&gpu, &mut account, walked);
        assert!(writes.lock().unwrap().ends_with(&idle));
        let offset = writes.lock().unwrap().len();

        phase.store(1, Ordering::Release);
        assert_eq!(next(&mut session, now), Event::Terrain);
        let missing = if walked {
            Readiness::Unsupported
        } else {
            Readiness::WaitingTerrain
        };
        assert_eq!(session.readiness(), Ok(missing));
        if matches!(end, End::WhileMissing) {
            // The server update must retire the report before the next tick.
            assert!(session.close_trial().unwrap().is_none());
            continue;
        }
        now += tick;
        assert_eq!(sample(&mut session, now), Step::Pending);
        assert_eq!(writes.lock().unwrap().len(), offset);

        // A restored column alone cannot revive the previous stationary flush.
        phase.store(2, Ordering::Release);
        assert_eq!(next(&mut session, now), Event::Terrain);
        assert_eq!(session.readiness(), Ok(Readiness::Ready));
        if matches!(end, End::Flushed) {
            now += tick;
            assert_eq!(sample(&mut session, now), Step::Pending);
            assert_eq!(&writes.lock().unwrap()[offset..], idle.as_slice());
        }
        phase.store(3, Ordering::Release);
        assert_eq!(next(&mut session, now), Event::Disconnect);
        if matches!(end, End::Flushed) {
            let report = session.take_trial().expect("fresh settlement");
            assert_eq!(report.released, walked);
            assert_eq!(report.held_ticks, u32::from(walked));
            assert_eq!(report.steps, u32::from(walked));
        }
        assert!(session.take_trial().is_none());
    }
}

fn impulse_transcript(packet: &[u8]) -> Vec<Vec<u8>> {
    vec![
        transcript(true).remove(0),
        zipped(packet),
        zipped(&correction(SPAWN, 0., 0)),
        zipped(BYE),
    ]
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_trial_local_velocity_invalidates_idle_completion() {
    // Join identifies the local player as 0x42. Nonzero signed Z velocity.
    check_impulse(false, || {
        impulse_transcript(&[0x12, 0x42, 0, 0, 0, 0, 0xff, 0x80])
    });
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_trial_explosion_without_edits_invalidates_walk_completion() {
    check_impulse(true, || {
        let mut explosion = vec![0x27];
        for value in [8.5_f32, 3., 16., 1.] {
            explosion.extend(value.to_be_bytes());
        }
        explosion.extend(0_i32.to_be_bytes()); // No affected blocks.
        for value in [0.25_f32, 0., 0.] {
            explosion.extend(value.to_be_bytes());
        }
        impulse_transcript(&explosion)
    });
}

fn check_impulse(walked: bool, script: fn() -> Vec<Vec<u8>>) {
    let mut gpu = Offscreen::new().unwrap();
    let tick = Duration::from_millis(50);
    for correct in [false, true] {
        let (mut account, phase, writes) = super::super::staged_fixture(script);
        let (mut session, mut now) = stationary_trial(&gpu, &mut account, walked);
        let idle = zipped(&[3, 1]);
        assert!(writes.lock().unwrap().ends_with(&idle));
        let offset = writes.lock().unwrap().len();
        let pose = |gpu: &mut Offscreen, session: &mut Viewport<_>, now| {
            draw(gpu, session, now, &reconnect_options())
                .1
                .unwrap()
                .unwrap()
                .pose
        };
        let previous = pose(&mut gpu, &mut session, now);
        phase.store(1, Ordering::Release);
        assert_eq!(next(&mut session, now), Event::Impulse);
        assert_eq!(session.readiness(), Ok(Readiness::WaitingCorrection));
        assert!(!session.is_captured());
        session.set_captured(true).unwrap();
        assert!(!session.is_captured());
        session
            .keyboard_event(WindowId::dummy(), w(ElementState::Pressed))
            .unwrap();
        now += tick;
        assert_eq!(sample(&mut session, now), Step::Pending);
        assert_eq!(writes.lock().unwrap().len(), offset);
        assert_eq!(pose(&mut gpu, &mut session, now), previous);
        if !correct {
            assert!(session.close_trial().unwrap().is_none());
            continue;
        }

        phase.store(2, Ordering::Release);
        assert_eq!(next(&mut session, now), Event::Correction);
        assert_eq!(session.readiness(), Ok(Readiness::Ready));
        assert!(!session.is_captured());
        assert_eq!(pose(&mut gpu, &mut session, now).feet, SPAWN);
        assert_eq!(sample(&mut session, now), Step::Pending);
        // Check the mandatory correction acknowledgement separately.
        let mut ack = correction(SPAWN, 0., 0);
        ack[0] = 6;
        assert_eq!(&writes.lock().unwrap()[offset..], zipped(&ack));
        // A fresh stationary flush resumes play but cannot restore attribution
        // of the interrupted trial to player input alone.
        session.set_captured(true).unwrap();
        assert!(session.is_captured());
        let offset = writes.lock().unwrap().len();
        now += tick;
        assert_eq!(sample(&mut session, now), Step::Pending);
        assert_eq!(&writes.lock().unwrap()[offset..], idle);
        phase.store(3, Ordering::Release);
        assert_eq!(next(&mut session, now), Event::Disconnect);
        assert!(session.take_trial().is_none());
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

fn swap_packs<T: Read + Write>(
    gpu: &mut Offscreen,
    session: &mut Viewport<T>,
    now: Instant,
    packs: &Path,
    loader: &mut resource_update::Loader,
    shots: &mut Vec<Shot>,
) {
    let base = packs.join("base");
    let layers = [packs.join("green"), packs.join("yellow")];
    let selected = Terrain::load(Some(&base), &layers).unwrap();
    assert_eq!(selected.layer("blocks/dirt"), Some(0));
    assert_eq!(selected.layer("blocks/stone"), Some(2));
    let mut apply = |layers| {
        let receipt = loader.select(Some(base.clone()), layers).unwrap();
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            if let Some(outcome) = receipt.try_result() {
                break outcome;
            }
            assert!(Instant::now() < deadline, "resource worker did not finish");
            std::thread::sleep(Duration::from_millis(1));
        }
    };
    apply(layers.into()).unwrap();
    let green = capture(gpu, session, now, "override");

    // A broken highest-priority dirt tile rejects its entire candidate.
    // The selected green pack must still be active at the next presentation.
    let invalid = [packs.join("broken"), packs.join("yellow")];
    let result = apply(invalid.into());
    assert_eq!(result, Err(resource_update::Rejected::Load));
    let unchanged = capture(gpu, session, now, "rejected reload");
    assert_eq!(unchanged.pixels, green.pixels);
    assert_eq!(unchanged.frame.observation, green.frame.observation);
    assert_eq!(
        unchanged.frame.resource_revision,
        green.frame.resource_revision
    );
    shots.push(green);

    apply(Vec::new()).unwrap();
    shots.push(capture(gpu, session, now, "fallback"));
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
    let (requests, receiver) = resource_update::channel();
    let mut loader = resource_update::Loader::new(requests).unwrap();
    let mut session = viewport::connect(
        window,
        gpu.device(),
        capture::FORMAT,
        Terrain::load(Some(&pack.join("base")), &[]).unwrap(),
        &mut account,
        Instant::now() + Duration::from_secs(15),
    )
    .unwrap();
    session = session.with_resource_updates(receiver);
    session.begin_trial().unwrap();
    assert_eq!(session.begin_trial(), Err(Error::Phase));
    let mut now = Instant::now();
    let play_start = writes.lock().unwrap().len();
    assert!(matches!(next(&mut session, now), Event::Join(_)));
    assert_eq!(writes.lock().unwrap().len(), play_start);
    if reconnect {
        assert!(
            draw(gpu, &mut session, now, &reconnect_options())
                .1
                .unwrap()
                .is_none()
        );
    }
    assert_eq!(next(&mut session, now), Event::Correction);
    // Each connection sends exactly one compressed Client Settings before the correction.
    assert_eq!(&writes.lock().unwrap()[play_start..], zipped(SETTINGS));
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
        swap_packs(gpu, &mut session, now, pack, &mut loader, shots);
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
    assert!(matches!(
        loader.select(None, vec![]),
        Err(resource_update::Rejected::Closed)
    ));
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
    let [
        before,
        selected,
        fallback,
        after,
        hidden,
        walked,
        empty,
        restored,
    ] = shots
    else {
        panic!("expected eight trial stages");
    };
    let initial = before.frame.observation.unwrap();
    for (shot, revision) in shots.iter().zip([1, 2, 3, 3, 3, 3, 1, 1]) {
        assert_eq!(shot.frame.resource_revision, revision, "{}", shot.stage);
    }
    assert_eq!(selected.frame.observation, Some(initial));
    assert_eq!(fallback.frame.observation, Some(initial));
    assert_eq!(fallback.pixels, before.pixels);
    let edited = after.frame.observation.unwrap();
    assert_eq!((initial.state, edited.state), (48, 16));
    assert_eq!(initial.entity_revision, edited.entity_revision);
    assert!(initial.section_revision < edited.section_revision);
    assert_eq!(restored.frame.observation.unwrap().state, 16);
    for shot in [hidden, walked, empty] {
        assert!(shot.frame.observation.is_none());
    }
    for shot in shots {
        let channel = match shot.stage {
            "before" | "fallback" => 2,
            "override" => 1,
            _ => 0,
        };
        for pixel in rgb(&shot.pixels, UPDATE).as_chunks::<3>().0 {
            assert!(pixel[channel] > 100);
            assert_eq!(pixel[(channel + 1) % 3], 0);
            assert_eq!(pixel[(channel + 2) % 3], 0);
        }
    }
    // Only the marker changes. Actor, red stone floor and sky are stable.
    for (blue, green) in before
        .pixels
        .as_chunks::<4>()
        .0
        .iter()
        .zip(selected.pixels.as_chunks::<4>().0)
    {
        if blue[0] == 0 && blue[1] == 0 && blue[2] > 100 {
            assert_eq!(*green, [0, blue[2], 0, blue[3]]);
        } else {
            assert_eq!(blue, green);
        }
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
    let base = pack.path().join("base");
    write_tile(&base, "blocks/stone", &[[255, 0, 0]]);
    write_tile(&base, "blocks/dirt", &[[0, 0, 255]]);
    for (name, dirt) in [
        ("green", [0, 255, 0]),
        ("yellow", [255, 255, 0]),
        ("broken", [255, 0, 255]),
    ] {
        let layer = pack.path().join(name);
        write_tile(&layer, "blocks/dirt", &[dirt]);
        std::fs::write(
            layer.join("pack.mcmeta"),
            br#"{"pack":{"pack_format":1,"description":"Trial colors"}}"#,
        )
        .unwrap();
    }
    std::fs::write(
        pack.path()
            .join("broken/assets/minecraft/textures/blocks/dirt.png"),
        b"invalid PNG",
    )
    .unwrap();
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
