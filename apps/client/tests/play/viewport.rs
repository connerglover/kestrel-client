//! Capture only an authored loopback-free transcript. This never creates
//! vanilla records. Observe the actor separately from the changing block.
use super::*;
use kestrel_client::play::Readiness;
use kestrel_client::terrain::Terrain;
use kestrel_client::viewport::{self, Encoded, Options, Viewport};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::path::Path;
use winit::{
    event::{DeviceEvent, WindowEvent},
    keyboard::{KeyCode, PhysicalKey},
    window::WindowId,
};

const WIDTH: usize = 128;
const HEIGHT: usize = 96;
// Camera at (-8.5,4.5,20), looking down -Z. Actor 1.5 to the right, 5 away.
const MARKER: [usize; 4] = [89, 46, 3, 3];
const UPDATE: [usize; 4] = [62, 46, 4, 4];

// Complete a 7x7 spawn area around the two marker columns in bulk().
// These residents exceed the 32 slots used in the small renderer tests.
fn surroundings() -> Vec<u8> {
    let columns: Vec<_> = (-4i32..=2)
        .flat_map(|x| (-3i32..=3).map(move |z| (x, z)))
        .filter(|&(x, z)| x != -1 || !matches!(z, 0 | 1))
        .collect();
    let mut section = vec![0u8; 12288 + 256];
    for i in 0..256 {
        section[i * 2] = 16;
    }
    section[10240..12288].fill(255);
    let mut payload = Vec::new();
    for group in columns.chunks(5) {
        let mut body = vec![0x26, 1, group.len() as u8];
        for (x, z) in group {
            body.extend(x.to_be_bytes());
            body.extend(z.to_be_bytes());
            body.extend(1u16.to_be_bytes());
        }
        for _ in group {
            body.extend_from_slice(&section);
        }
        payload.extend(zipped(&body));
    }
    payload
}

fn start_transcript(success: &[u8], actor_x: i32, terrain: &[u8]) -> Vec<u8> {
    let mut actor = animal(9, 91, 15);
    actor[3..7].copy_from_slice(&actor_x.to_be_bytes());
    [
        frame(&[3, 0]),
        zipped(success),
        zipped(JOIN),
        zipped(&correction([-8.5, 3., 20.], 180., 0)),
        zipped(terrain),
        surroundings(),
        zipped(&actor),
    ]
    .concat()
}

fn block_edit() -> Vec<u8> {
    zipped(&[&[0x23][..], &packed(POS), &[48]].concat())
}

pub(super) fn transcript(include_edit: bool) -> Vec<u8> {
    let mut start = start_transcript(SUCCESS, -224, &bulk());
    if include_edit {
        start.extend(block_edit());
        start.extend(zipped(&[0x1c, 9, 0, 32, 127]));
        start.extend(zipped(BYE));
    }
    start
}

pub(super) fn reconnect_transcript(second: bool, success: &[u8]) -> Vec<u8> {
    // Move the marker to the opposite side of the optical axis on reconnect.
    let mut terrain = bulk();
    // Solid footing at y=2 below the correction's footprint in column (-1, 1).
    let support = 23 + 12288 + 256 + 2 * (7 + 16 * 4 + 256 * 2);
    terrain[support - 32] = 16;
    terrain[support] = 16;
    let mut start = start_transcript(success, if second { -320 } else { -224 }, &terrain);
    if second {
        start.extend(block_edit());
    }
    start.extend(zipped(BYE));
    start
}

fn draw<T: Read + Write>(
    gpu: &mut Offscreen,
    session: &mut Viewport<T>,
    now: Instant,
    options: &Options,
) -> (Vec<u8>, Result<Option<Encoded>, Error>) {
    match session.capture(gpu.queue(), [WIDTH as u32, HEIGHT as u32], now, options) {
        Ok(Some(frame)) => (frame.rgba, Ok(Some(frame.encoded))),
        Ok(None) => (Vec::new(), Ok(None)),
        Err(error) => (Vec::new(), Err(error)),
    }
}

fn settle<T: Read + Write>(
    gpu: &mut Offscreen,
    session: &mut Viewport<T>,
    now: Instant,
    options: &Options,
) -> (Vec<u8>, Encoded) {
    for _ in 0..150 {
        let (pixels, result) = draw(gpu, session, now, options);
        let frame = result.unwrap().unwrap();
        if frame.settled() {
            return (pixels, frame);
        }
        assert!(frame.observation.is_none());
    }
    panic!("GPU did not settle")
}

fn rgb(pixels: &[u8], [x, y, w, h]: [usize; 4]) -> Vec<u8> {
    let mut rgb = Vec::new();
    for row in y..y + h {
        let start = 4 * (row * WIDTH + x);
        for px in pixels[start..start + w * 4].as_chunks::<4>().0 {
            assert_eq!(px[3], 255);
            rgb.extend_from_slice(&px[..3]);
        }
    }
    rgb
}

fn sha(bytes: &[u8]) -> String {
    use std::fmt::Write;
    let mut hex = String::with_capacity(64);
    for byte in Sha256::digest(bytes) {
        write!(hex, "{byte:02x}").unwrap();
    }
    hex
}

fn save_png(path: &Path, pixels: &[u8]) -> String {
    assert_eq!(pixels.len(), WIDTH * HEIGHT * 4);
    let mut bytes = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut bytes, WIDTH as u32, HEIGHT as u32);
        encoder.set_color(png::ColorType::Rgba);
        let mut writer = encoder.write_header().unwrap();
        writer.write_image_data(pixels).unwrap();
        writer.finish().unwrap();
    }
    std::fs::write(path, &bytes).unwrap();
    sha(&bytes)
}

fn record(path: &Path, pixels: &[u8], frame: Encoded) -> Value {
    let obs = frame.observation.expect("missing submitted target");
    json!({
        "frame_sha256":save_png(path, pixels),"marker":sha(&rgb(pixels,MARKER)),
        "block":sha(&rgb(pixels,UPDATE)),"state":obs.state,"number":frame.number,
        "section_revision":obs.section_revision,"entity_revision":obs.entity_revision
    })
}

fn next<T: Read + Write>(session: &mut Viewport<T>, now: Instant) -> Event {
    for _ in 0..128 {
        match session.poll(now).unwrap() {
            Step::Event(event) => return event,
            Step::Progress => continue,
            other => panic!("unexpected step {other:?}"),
        }
    }
    panic!("no event")
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_small_scene_cannot_absorb_the_viewport_burst() {
    use kestrel_scene::stream::SubmitError;
    let mut h = Harness::new(true);
    let mut play = Session::new(&mut h.scene, Framing::negotiated(&[0]).unwrap());
    one(&mut play, &mut h, JOIN);
    one(&mut play, &mut h, &bulk());
    let bytes = surroundings();
    let mut input = bytes.as_slice();
    for _ in 0..10 {
        assert_eq!(
            play.receive(&mut h.scene, &mut input).unwrap(),
            Event::Terrain
        );
    }
    assert!(input.is_empty());
    let progress = play
        .publish(&mut h.scene, 32, material, &h.palette)
        .unwrap();
    assert_eq!((progress.sent, progress.pending), (32, 17));
    h.center(); // Drain all worker output. The regions are still resident.
    assert_eq!(
        play.publish(&mut h.scene, 1, material, &h.palette),
        Err(Error::Presentation(session::Error::Worker(
            SubmitError::Full
        )))
    );
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_host_login_turns_and_rebind_preserve_world_without_reauthorizing() {
    use kestrel_client::host;
    let window = WindowId::dummy();
    let mut gpu = Offscreen::new().unwrap();
    let service = Service {
        key: Arc::new(PrivateKey::new(&mut getrandom::SysRng, 1024).unwrap()),
        mode: Mode::Host,
        writes: Default::default(),
        joins: 0,
        hash: String::new(),
        opens: 0,
        aborts: 0,
    };
    let base = tempfile::tempdir().unwrap();
    write_tile(base.path(), "blocks/stone", &[[255, 0, 0]]);
    let pack = Terrain::load(Some(base.path()), &[]).unwrap();
    let deadline = Instant::now() + Duration::from_secs(15);
    let mut task = host::begin(
        window,
        gpu.device(),
        capture::FORMAT,
        pack,
        account::wrap(service),
        deadline,
    )
    .unwrap();
    let mut session = loop {
        if let Some(viewport) = task.take_ready().unwrap() {
            break viewport;
        }
        std::thread::sleep(Duration::from_millis(1));
    };
    assert!(matches!(task.take_ready(), Err(host::Error::Worker)));
    drop(task);
    let mut steps = 0;
    let mut ready = false;
    for _ in 0..1024 {
        let turn = host::poll_turn(&mut session).unwrap();
        assert!(turn.steps <= 64 && !turn.disconnected);
        steps += turn.steps;
        ready |= turn.ready;
        if !turn.exhausted {
            break;
        }
    }
    assert!(ready && steps > 64);
    assert_eq!(host::poll_turn(&mut session).unwrap().steps, 0);
    let (sender, resources) = kestrel_client::resource_update::channel();
    let mut session = session.with_resource_updates(resources);
    let now = Instant::now();
    let mut options = Options {
        eye_height: 1.5,
        fov_y: 1.,
        far: 128.,
        sections: 8,
        upload: Budget::default(),
        observe: Some((POS, 9)),
    };
    let (before, frame) = settle(&mut gpu, &mut session, now, &options);
    let observation = frame.observation.unwrap();
    assert_eq!(observation.state, 16);
    assert_eq!(frame.resource_revision, 1);
    let superseded = sender.begin().unwrap();
    let replacement_pack = tempfile::tempdir().unwrap();
    write_tile(replacement_pack.path(), "blocks/stone", &[[0, 255, 0]]);
    sender
        .begin()
        .unwrap()
        .complete(Terrain::load(Some(replacement_pack.path()), &[]))
        .unwrap();
    assert_eq!(
        superseded.complete(Terrain::load(None, &[])),
        Err(kestrel_client::resource_update::Rejected::Superseded)
    );
    assert!(matches!(
        session.capture(gpu.queue(), [0, 97], now, &options),
        Err(Error::Readback(kestrel_scene::readback::Error::Dimensions))
    ));
    let odd = session
        .capture(gpu.queue(), [129, 97], now, &options)
        .unwrap()
        .unwrap();
    assert_eq!(odd.size, [129, 97]);
    assert_eq!(odd.encoded.resource_revision, 2);
    assert_eq!(odd.encoded.number, frame.number + 1);
    assert_eq!(odd.rgba.len(), 129 * 97 * 4);
    assert!(odd.encoded.settled());
    assert_eq!(odd.encoded.observation, Some(observation));
    let (selected, current) = settle(&mut gpu, &mut session, now, &options);
    assert_eq!(current.resource_revision, 2);
    assert_ne!(selected, before);
    session
        .window_event(window, &WindowEvent::Focused(true))
        .unwrap();
    session.set_captured(true).unwrap();
    assert!(session.is_captured());

    let mut replacement = Offscreen::new().unwrap();
    session
        .rebind(
            replacement.device(),
            replacement.queue(),
            wgpu::TextureFormat::Bgra8UnormSrgb,
        )
        .unwrap();
    drop(gpu);
    assert!(!session.is_captured());
    options.upload.bytes = 0;
    let pending = draw(&mut replacement, &mut session, now, &options)
        .1
        .unwrap()
        .unwrap();
    assert!(pending.gpu.pending > 0 && pending.observation.is_none());
    options.upload = Budget::default();
    let (after, restored) = settle(&mut replacement, &mut session, now, &options);
    assert_eq!(selected, after);
    assert_eq!(restored.resource_revision, 2);
    assert_eq!(restored.observation, Some(observation));
    assert!(restored.number > frame.number);
    let odd_bgra = session
        .capture(replacement.queue(), odd.size, now, &options)
        .unwrap()
        .unwrap();
    assert_eq!(
        odd_bgra.rgba, odd.rgba,
        "device switch changed RGBA readback"
    );
    assert_eq!(odd_bgra.encoded.pose, odd.encoded.pose);
    assert_eq!(host::poll_turn(&mut session).unwrap().steps, 0);
    let late = sender.begin().unwrap();
    session.close().unwrap();
    assert_eq!(
        late.complete(Terrain::load(None, &[])),
        Err(kestrel_client::resource_update::Rejected::Closed)
    );
}

fn reconnect_options() -> Options {
    Options {
        eye_height: 1.5,
        fov_y: 1.,
        far: 128.,
        sections: 8,
        upload: Budget::default(),
        observe: Some((POS, 9)),
    }
}

fn begin_reconnect<A: Account + Send + 'static>(
    window: WindowId,
    gpu: &mut Offscreen,
    base: &Path,
    account: A,
    deadline: Instant,
    options: &Options,
) -> Viewport<impl Read + Write + Send + use<A>>
where
    A::Channel: Send + 'static,
{
    use kestrel_client::host;

    let pack = Terrain::load(Some(base), &[]).unwrap();
    let mut pending = host::begin(
        window,
        gpu.device(),
        capture::FORMAT,
        pack,
        account,
        deadline,
    )
    .unwrap();
    let mut session = loop {
        if let Some(viewport) = pending.take_ready().unwrap() {
            break viewport;
        }
        std::thread::sleep(Duration::from_millis(1));
    };

    session
        .window_event(window, &WindowEvent::Focused(true))
        .unwrap();
    assert!(!session.is_captured());
    session.set_captured(true).unwrap();
    assert!(!session.is_captured());
    assert!(
        draw(gpu, &mut session, Instant::now(), options)
            .1
            .unwrap()
            .is_none()
    );

    let mut ready = false;
    loop {
        assert!(Instant::now() < deadline);
        let turn = host::poll_turn(&mut session).unwrap();
        assert!(!turn.disconnected);
        ready |= turn.ready;
        if !turn.exhausted {
            break;
        }
    }
    assert!(ready);
    session.set_captured(true).unwrap();
    assert!(session.is_captured());
    session
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_host_terminal_stream_retires_resource_workers_before_viewport_drop() {
    use kestrel_client::{
        host,
        resource_update::{self, Rejected},
    };
    let window = WindowId::dummy();
    let mut gpu = Offscreen::new().unwrap();
    let base = tempfile::tempdir().unwrap();
    let options = reconnect_options();
    for kind in [
        Reconnect::Truncated,
        Reconnect::First,
        Reconnect::SameProfile,
    ] {
        let (account, disconnect, _) = fixture(kind);
        let deadline = Instant::now() + Duration::from_secs(15);
        let (sender, updates) = resource_update::channel();
        let mut play = begin_reconnect(window, &mut gpu, base.path(), account, deadline, &options)
            .with_resource_updates(updates);
        let loading = sender.begin().unwrap();
        play.device_event(&DeviceEvent::MouseMotion { delta: (22., -3.) })
            .unwrap();
        disconnect.store(true, Ordering::Release);
        loop {
            assert!(Instant::now() < deadline);
            match host::poll_turn(&mut play) {
                Ok(turn) if !turn.disconnected => continue,
                Ok(_) => assert!(kind != Reconnect::Truncated),
                Err(error) => {
                    assert!(kind == Reconnect::Truncated);
                    assert_eq!(
                        error,
                        Error::Wire(kestrel_protocol::Error::Io(io::ErrorKind::UnexpectedEof))
                    );
                }
            }
            break;
        }
        assert!(!play.is_captured());
        assert!(play.take_trial().is_none());
        assert_eq!(
            loading.complete(Terrain::load(None, &[])),
            Err(Rejected::Closed)
        );
        assert!(matches!(sender.begin(), Err(Rejected::Closed)));
        // Keeping an ended viewport for diagnostics must not revive it.
        let (fresh, updates) = resource_update::channel();
        let mut play = play.with_resource_updates(updates);
        assert!(matches!(fresh.begin(), Err(Rejected::Closed)));
        assert!(matches!(
            draw(&mut gpu, &mut play, Instant::now(), &options).1,
            Err(Error::Closed)
        ));
    }
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_host_reconnect_starts_with_fresh_viewport() {
    use kestrel_client::host;
    use std::sync::atomic::Ordering;

    let window = WindowId::dummy();
    let mut gpu = Offscreen::new().unwrap();
    let base = tempfile::tempdir().unwrap();
    write_tile(base.path(), "blocks/stone", &[[255, 0, 0]]);
    write_tile(base.path(), "blocks/dirt", &[[0, 0, 255]]);
    let mut options = reconnect_options();
    let mut frames = Vec::new();
    for second in [false, true] {
        let (account, disconnect, _) = reconnect_fixture(second);
        let deadline = Instant::now() + Duration::from_secs(15);
        let mut session =
            begin_reconnect(window, &mut gpu, base.path(), account, deadline, &options);
        let now = Instant::now();
        options.sections = 0;
        let first = draw(&mut gpu, &mut session, now, &options)
            .1
            .unwrap()
            .unwrap();
        assert_eq!(first.number, 1);
        assert_eq!(first.sections.pending, 49);
        assert!(first.observation.is_none());
        options.sections = 8;
        let (pixels, frame) = settle(&mut gpu, &mut session, now, &options);
        assert_eq!(
            frame.observation.unwrap().state,
            if second { 48 } else { 16 }
        );
        let block = rgb(&pixels, UPDATE);
        let color = if second { 2 } else { 0 };
        assert!(
            block
                .as_chunks::<3>()
                .0
                .iter()
                .all(|px| { px[color] > 100 && px[1] == 0 && px[2 - color] == 0 })
        );
        frames.push(pixels);

        disconnect.store(true, Ordering::Release);
        loop {
            assert!(Instant::now() < deadline);
            if host::poll_turn(&mut session).unwrap().disconnected {
                break;
            }
        }
        assert!(!session.is_captured());
        session.set_captured(false).unwrap();
        assert!(matches!(
            draw(&mut gpu, &mut session, Instant::now(), &options).1,
            Err(Error::Closed)
        ));
    }
    let mirror = [
        WIDTH - MARKER[0] - MARKER[2],
        MARKER[1],
        MARKER[2],
        MARKER[3],
    ];
    assert_ne!(rgb(&frames[0], MARKER), rgb(&frames[1], MARKER));
    assert_ne!(rgb(&frames[0], mirror), rgb(&frames[1], mirror));
}

fn sample<T: Read + Write>(session: &mut Viewport<T>, now: Instant) -> Step {
    for _ in 0..128 {
        let step = session.poll(now).unwrap();
        if step != Step::Progress {
            return step;
        }
    }
    panic!("sample did not finish");
}

fn physical_press(key: KeyCode) -> kestrel_client::desktop::KeyStroke {
    kestrel_client::desktop::KeyStroke {
        physical_key: PhysicalKey::Code(key),
        state: winit::event::ElementState::Pressed,
        repeat: false,
        synthetic: false,
    }
}

fn flat_spawn() -> Vec<u8> {
    [
        frame(&[3, 0]),
        zipped(SUCCESS),
        zipped(JOIN),
        zipped(&correction([8.5, 3., 8.5], 0., 0)),
        walk::column(0, Some(16)),
    ]
    .concat()
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_encrypted_hotbar_requires_fresh_focus_capture_and_server_state_on_reconnect() {
    use kestrel_protocol::inventory::Stack;

    fn transcript() -> Vec<Vec<u8>> {
        // Player window: ordinary slot 35 sits just outside the hotbar.
        // Each nonempty stack ends with an absent NBT tag.
        let mut items = vec![0x30, 0, 0, 45];
        for slot in 0..45 {
            match slot {
                35 => items.extend([0, 3, 12, 0, 0, 0]),
                36 => items.extend([0, 1, 32, 0, 0, 0]),
                44 => items.extend([1, 11, 1, 0, 7, 0]),
                _ => items.extend([0xff, 0xff]),
            }
        }
        vec![
            flat_spawn(),
            [zipped(&items), zipped(&[0x09, 0])].concat(),
            [zipped(&[0x2f, 0, 0, 44, 0xff, 0xff]), zipped(&[0x09, 3])].concat(),
            zipped(BYE),
        ]
    }

    let gpu = Offscreen::new().unwrap();
    let window = WindowId::dummy();
    let other = WindowId::from(u64::from(window) ^ 1);
    let ninth = physical_press(KeyCode::Digit9);
    let held = zipped(&[0x09, 0, 8]);
    let settings = zipped(SETTINGS);
    let mut ack = correction([8.5, 3., 8.5], 0., 0);
    ack[0] = 6;
    for _ in 0..2 {
        let (mut account, phase, writes) = staged_fixture(transcript);
        let mut session = viewport::connect(
            window,
            gpu.device(),
            capture::FORMAT,
            Terrain::load(None, &[]).unwrap(),
            &mut account,
            Instant::now() + Duration::from_secs(15),
        )
        .unwrap();
        // Each connection retains its RSA response before decrypted play bytes.
        let play_start = writes.lock().unwrap().len();
        let now = Instant::now();
        assert!(matches!(next(&mut session, now), Event::Join(_)));
        assert_eq!(writes.lock().unwrap().len(), play_start);
        assert_eq!(next(&mut session, now), Event::Correction);
        assert_eq!(&writes.lock().unwrap()[play_start..], settings);
        assert_eq!(next(&mut session, now), Event::Terrain);
        assert_eq!(sample(&mut session, now), Step::Pending);
        assert_eq!(
            &writes.lock().unwrap()[play_start + settings.len()..],
            zipped(&ack)
        );
        let offset = writes.lock().unwrap().len();
        assert!(!session.is_captured());
        assert_eq!(session.hotbar().unwrap(), [None; 9]);
        assert_eq!(session.selected_slot().unwrap(), None);

        phase.store(1, Ordering::Release);
        assert_eq!(next(&mut session, now), Event::Inventory);
        let mut items = [None; 9];
        items[0] = Some(Stack {
            id: 1,
            count: 32,
            damage: 0,
        });
        items[8] = Some(Stack {
            id: 267,
            count: 1,
            damage: 7,
        });
        assert_eq!(session.hotbar().unwrap(), items);
        assert_eq!(next(&mut session, now), Event::HeldItem);
        assert_eq!(session.selected_slot().unwrap(), Some(0));

        // Neither a focused window alone nor a different window can select.
        session
            .window_event(window, &WindowEvent::Focused(true))
            .unwrap();
        session.keyboard_event(window, ninth).unwrap();
        session.set_captured(true).unwrap();
        assert!(session.is_captured());
        session.keyboard_event(other, ninth).unwrap();
        assert_eq!(sample(&mut session, now), Step::Pending);
        assert_eq!(writes.lock().unwrap().len(), offset);

        // Lose focus after a genuine press, before any outbound bytes.
        session.keyboard_event(window, ninth).unwrap();
        session
            .window_event(window, &WindowEvent::Focused(false))
            .unwrap();
        session.keyboard_event(window, ninth).unwrap();
        session
            .window_event(window, &WindowEvent::Focused(true))
            .unwrap();
        assert!(!session.is_captured());
        session.set_captured(true).unwrap();
        assert_eq!(sample(&mut session, now), Step::Pending);
        assert_eq!(writes.lock().unwrap().len(), offset);
        assert_eq!(session.selected_slot().unwrap(), Some(0));

        // The peer accepts at most seven bytes per write. A prefix cannot
        // publish the slot, and the completed frame carries a big-endian short.
        session.keyboard_event(window, ninth).unwrap();
        assert_eq!(session.poll(now).unwrap(), Step::Progress);
        assert_eq!(session.poll(now).unwrap(), Step::Progress);
        assert_eq!(&writes.lock().unwrap()[offset..], &held[..7]);
        assert_eq!(session.selected_slot().unwrap(), Some(0));
        assert_eq!(sample(&mut session, now), Step::Pending);
        assert_eq!(&writes.lock().unwrap()[offset..], held);
        assert_eq!(session.selected_slot().unwrap(), Some(8));
        assert_eq!(session.hotbar().unwrap(), items);

        phase.store(2, Ordering::Release);
        assert_eq!(next(&mut session, now), Event::Inventory);
        items[8] = None;
        assert_eq!(session.hotbar().unwrap(), items);
        assert_eq!(next(&mut session, now), Event::HeldItem);
        assert_eq!(session.selected_slot().unwrap(), Some(3));
        // Disconnect already queued at the peer outranks a new unsent key.
        phase.store(3, Ordering::Release);
        session
            .keyboard_event(window, physical_press(KeyCode::Digit2))
            .unwrap();
        assert_eq!(next(&mut session, now), Event::Disconnect);
        assert!(!session.is_captured());
        assert_eq!(session.selected_slot(), Err(Error::Closed));
        assert_eq!(session.hotbar(), Err(Error::Closed));
        assert_eq!(&writes.lock().unwrap()[offset..], held);
    }
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_encrypted_wheel_tracks_server_slot_and_drops_uncaptured_or_stale_input() {
    use winit::event::{DeviceId, MouseScrollDelta, TouchPhase};

    const CORRECTED: [f64; 3] = [8.5, 3., 8.75];
    fn transcript() -> Vec<Vec<u8>> {
        vec![
            flat_spawn(),
            zipped(&[0x09, 0]),
            zipped(&[0x09, 3]),
            zipped(&correction(CORRECTED, 0., 0)),
            zipped(BYE),
        ]
    }

    let wheel = |y| WindowEvent::MouseWheel {
        device_id: DeviceId::dummy(),
        delta: MouseScrollDelta::LineDelta(0., y),
        phase: TouchPhase::Moved,
    };
    let gpu = Offscreen::new().unwrap();
    let window = WindowId::dummy();
    for _ in 0..2 {
        let (mut account, phase, writes) = staged_fixture(transcript);
        let mut session = viewport::connect(
            window,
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
        assert_eq!(next(&mut session, now), Event::Terrain);
        assert_eq!(sample(&mut session, now), Step::Pending);
        let offset = writes.lock().unwrap().len();
        session
            .window_event(window, &WindowEvent::Focused(true))
            .unwrap();
        session.set_captured(true).unwrap();
        assert!(session.is_captured());

        // A fresh connection has no base for relative input, even after
        // the previous session finished with a known slot and queued tick.
        session.window_event(window, &wheel(1.)).unwrap();
        assert_eq!(sample(&mut session, now), Step::Pending);
        assert_eq!(session.selected_slot().unwrap(), None);
        assert_eq!(writes.lock().unwrap().len(), offset);
        phase.store(1, Ordering::Release);
        assert_eq!(next(&mut session, now), Event::HeldItem);
        assert_eq!(session.selected_slot().unwrap(), Some(0));

        // A partial notch cannot cross a release or combine with events
        // received while capture is off.
        session.window_event(window, &wheel(0.5)).unwrap();
        session.set_captured(false).unwrap();
        session.window_event(window, &wheel(0.5)).unwrap();
        session.set_captured(true).unwrap();
        session.window_event(window, &wheel(0.5)).unwrap();
        assert_eq!(sample(&mut session, now), Step::Pending);
        assert_eq!(writes.lock().unwrap().len(), offset);

        // Complete the notch, wrap back in the other direction, then
        // advance relative to the server's correction instead of slot zero.
        let scroll = |session: &mut Viewport<_>, delta, target| {
            let start = writes.lock().unwrap().len();
            session.window_event(window, &wheel(delta)).unwrap();
            assert_eq!(sample(session, now), Step::Pending);
            assert_eq!(&writes.lock().unwrap()[start..], zipped(&[0x09, 0, target]));
            assert_eq!(session.selected_slot().unwrap(), Some(target));
        };
        scroll(&mut session, 0.5, 8);
        scroll(&mut session, -1., 0);

        // The peer overrides both the unsent whole notch and the remainder.
        // A stale half-notch would absorb part of the next downward tick.
        let before_override = writes.lock().unwrap().len();
        session.window_event(window, &wheel(1.5)).unwrap();
        phase.store(2, Ordering::Release);
        assert_eq!(next(&mut session, now), Event::HeldItem);
        assert_eq!(sample(&mut session, now), Step::Pending);
        assert_eq!(session.selected_slot().unwrap(), Some(3));
        assert_eq!(writes.lock().unwrap().len(), before_override);
        scroll(&mut session, -1., 4);

        // A position correction clears pending input without changing slots.
        // Its acknowledgement is mandatory even when the wheel is dropped.
        let before_correction = writes.lock().unwrap().len();
        session.window_event(window, &wheel(1.5)).unwrap();
        phase.store(3, Ordering::Release);
        assert_eq!(next(&mut session, now), Event::Correction);
        assert_eq!(sample(&mut session, now), Step::Pending);
        assert_eq!(session.selected_slot().unwrap(), Some(4));
        let mut ack = correction(CORRECTED, 0., 0);
        ack[0] = 6;
        assert_eq!(&writes.lock().unwrap()[before_correction..], zipped(&ack));
        scroll(&mut session, -1., 5);

        let before_disconnect = writes.lock().unwrap().len();
        phase.store(4, Ordering::Release);
        session.window_event(window, &wheel(1.)).unwrap();
        assert_eq!(next(&mut session, now), Event::Disconnect);
        assert!(!session.is_captured());
        assert_eq!(writes.lock().unwrap().len(), before_disconnect);
    }
}

// All edits currently released by the fixture, including any budget yields.
fn drain_edits<T: Read + Write>(session: &mut Viewport<T>, expect_invalidation: bool) -> usize {
    let mut invalidated = false;
    for turns in 1..=64 {
        let turn = kestrel_client::host::poll_turn(session).unwrap();
        assert!(!turn.disconnected);
        invalidated |= turn.capture_invalidated;
        if !turn.exhausted {
            assert_eq!(invalidated, expect_invalidation);
            return turns;
        }
    }
    panic!("host did not drain the released terrain edits");
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_host_releases_capture_when_floor_is_removed_and_restored_in_one_turn() {
    fn transcript() -> Vec<Vec<u8>> {
        let edit = |state| zipped(&[&[0x23][..], &packed([8, 2, 8]), &[state]].concat());
        let pair = [edit(0), edit(16)].concat();
        vec![flat_spawn(), pair.clone(), pair.clone(), pair]
    }

    let gpu = Offscreen::new().unwrap();
    let window = WindowId::dummy();
    let (mut account, phase, writes) = staged_fixture(transcript);
    let mut session = viewport::connect(
        window,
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
    assert_eq!(session.readiness(), Ok(Readiness::WaitingTerrain));
    assert_eq!(next(&mut session, now), Event::Terrain);
    assert_eq!(sample(&mut session, now), Step::Pending);
    assert_eq!(session.readiness(), Ok(Readiness::Ready));
    session
        .window_event(window, &WindowEvent::Focused(true))
        .unwrap();
    let forward = physical_press(KeyCode::KeyW);
    let offset = writes.lock().unwrap().len();
    // The host can yield after 2 ms. If preempted, check the split case too,
    // but require at least one complete edit pair in a single scheduler turn.
    for index in 1..=3 {
        session.set_captured(true).unwrap();
        assert!(session.is_captured());
        session.keyboard_event(window, forward).unwrap();
        phase.store(index, Ordering::Release);
        let turns = drain_edits(&mut session, true);
        assert_eq!(session.readiness(), Ok(Readiness::Ready));
        assert!(!session.is_captured());
        if turns == 1 {
            break;
        }
        assert!(index < 3, "every edit pair exceeded the host turn budget");
    }

    let tick = Duration::from_millis(50);
    let due = Instant::now() + tick;
    session.keyboard_event(window, forward).unwrap();
    assert_eq!(sample(&mut session, due), Step::Pending);
    assert_eq!(writes.lock().unwrap().len(), offset);
    session.set_captured(true).unwrap();
    assert_eq!(sample(&mut session, due + tick), Step::Pending);
    assert_eq!(&writes.lock().unwrap()[offset..], zipped(&[3, 1]));
    let offset = writes.lock().unwrap().len();
    session.keyboard_event(window, forward).unwrap();
    assert_eq!(sample(&mut session, due + tick * 2), Step::Pending);
    let mut position = vec![4];
    position.extend([8.5_f64, 3., 8.6].into_iter().flat_map(f64::to_be_bytes));
    position.push(1);
    assert_eq!(&writes.lock().unwrap()[offset..], zipped(&position));
    session.close().unwrap();
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_explosion_removes_floor_pixels_and_releases_held_input_until_recapture() {
    const FLOOR: [i32; 3] = [8, 2, 8];
    fn transcript() -> Vec<Vec<u8>> {
        let mut pose = correction([8.5, 3., 8.5], 0., 0);
        pose[29..33].copy_from_slice(&80_f32.to_be_bytes()); // Look at the floor.
        let mut actor = animal(9, 91, 12);
        actor[3..7].copy_from_slice(&(10_i32 * 32).to_be_bytes());
        let initial = [
            frame(&[3, 0]),
            zipped(SUCCESS),
            zipped(JOIN),
            zipped(&pose),
            walk::column(0, Some(16)),
            zipped(&actor),
        ]
        .concat();
        // A repeated hit on the floor and a removal beyond the supplied
        // column. The unknown neighbor must not swallow the local edits.
        let mut blast = vec![0x27];
        blast.extend(
            [9.5_f32, 3.5, 9.5, 4.0]
                .into_iter()
                .flat_map(f32::to_be_bytes),
        );
        blast.extend(3_i32.to_be_bytes());
        blast.extend([7, 0xff, 0xff]);
        blast.extend([0xff; 6]);
        blast.extend([0; 12]);
        let mut force = blast.clone();
        let offset = force.len() - 12;
        force[offset..offset + 4].copy_from_slice(&0.25_f32.to_be_bytes());
        let restore = zipped(&[&[0x23][..], &packed(FLOOR), &[16]].concat());
        vec![
            initial,
            zipped(&blast),
            restore.clone(),
            zipped(&blast),
            restore,
            zipped(&force),
            zipped(&pose),
        ]
    }

    let mut gpu = Offscreen::new().unwrap();
    let window = WindowId::dummy();
    let (mut account, phase, writes) = staged_fixture(transcript);
    let mut session = viewport::connect(
        window,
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
    assert_eq!(next(&mut session, now), Event::Terrain);
    assert_eq!(next(&mut session, now), Event::Object);
    assert_eq!(sample(&mut session, now), Step::Pending);
    let options = Options {
        observe: Some((FLOOR, 9)),
        ..reconnect_options()
    };
    let (before, original) = settle(&mut gpu, &mut session, now, &options);
    let stone = original.observation.unwrap();
    assert_eq!(stone.state, 16);
    assert_eq!(session.readiness(), Ok(Readiness::Ready));
    let offset = writes.lock().unwrap().len();
    phase.store(1, Ordering::Release);
    assert_eq!(next(&mut session, now), Event::Terrain);
    assert_eq!(session.readiness(), Ok(Readiness::Unsupported));
    let (hole, removed) = settle(&mut gpu, &mut session, now, &options);
    assert_eq!(removed.pose, original.pose);
    assert!(removed.observation.is_none()); // Air has no block observation.
    assert_ne!(rgb(&before, UPDATE), rgb(&hole, UPDATE));
    phase.store(2, Ordering::Release);
    assert_eq!(next(&mut session, now), Event::Terrain);
    let (after, restored) = settle(&mut gpu, &mut session, now, &options);
    assert_eq!(after, before);
    assert_eq!(restored.pose, original.pose);
    let replacement = restored.observation.unwrap();
    assert_eq!(replacement.state, stone.state);
    assert!(replacement.section_revision > stone.section_revision);
    assert_eq!(replacement.entity_revision, stone.entity_revision);
    assert_eq!(session.readiness(), Ok(Readiness::Ready));

    // Repeat the same server edits through the host's capture policy.
    session
        .window_event(window, &WindowEvent::Focused(true))
        .unwrap();
    session.set_captured(true).unwrap();
    assert!(session.is_captured());
    let forward = physical_press(KeyCode::KeyW);
    session.keyboard_event(window, forward).unwrap();
    for (index, readiness) in [(3, Readiness::Unsupported), (4, Readiness::Ready)] {
        phase.store(index, Ordering::Release);
        drain_edits(&mut session, readiness == Readiness::Unsupported);
        assert_eq!(session.readiness(), Ok(readiness));
        assert!(!session.is_captured());
        session.keyboard_event(window, forward).unwrap();
    }
    let tick = Duration::from_millis(50);
    let due = Instant::now() + tick;
    assert_eq!(sample(&mut session, due), Step::Pending);
    assert_eq!(writes.lock().unwrap().len(), offset);
    session.set_captured(true).unwrap();
    assert!(session.is_captured());
    assert_eq!(sample(&mut session, due + tick), Step::Pending);
    assert_eq!(
        settle(&mut gpu, &mut session, due + tick, &options).1.pose,
        original.pose
    );
    session.keyboard_event(window, forward).unwrap();
    let moved = due + tick * 2;
    assert_eq!(sample(&mut session, moved), Step::Pending);
    assert_eq!(
        settle(&mut gpu, &mut session, moved, &options).1.pose.feet,
        [8.5, 3., 8.6]
    );
    // A single frame can also displace the player while removing terrain.
    // Correction alone cannot re-enable walking over the destroyed block.
    phase.store(5, Ordering::Release);
    assert_eq!(next(&mut session, moved), Event::Impulse);
    assert_eq!(session.readiness(), Ok(Readiness::WaitingCorrection));
    assert!(!session.is_captured());
    phase.store(6, Ordering::Release);
    assert_eq!(next(&mut session, moved), Event::Correction);
    assert_eq!(session.readiness(), Ok(Readiness::Unsupported));
    let (again, corrected) = settle(&mut gpu, &mut session, moved, &options);
    assert_eq!(corrected.pose, original.pose);
    assert!(corrected.observation.is_none());
    assert_eq!(again, hole);
    session.close().unwrap();
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_host_reconnect_same_world_discards_queued_motion() {
    use std::sync::atomic::Ordering;

    let window = WindowId::dummy();
    let mut gpu = Offscreen::new().unwrap();
    let base = tempfile::tempdir().unwrap();
    write_tile(base.path(), "blocks/stone", &[[255, 0, 0]]);
    let options = reconnect_options();
    let motion = DeviceEvent::MouseMotion {
        delta: (200.0, 0.0),
    };

    let (account, disconnect, writes) = reconnect_fixture(false);
    let deadline = Instant::now() + Duration::from_secs(15);
    let mut session = begin_reconnect(window, &mut gpu, base.path(), account, deadline, &options);
    assert_eq!(session.begin_trial(), Err(kestrel_client::Error::Phase));
    let (before, frame) = settle(&mut gpu, &mut session, Instant::now(), &options);
    assert_eq!(frame.observation.unwrap().state, 16);
    let written = writes.lock().unwrap().len();
    session.device_event(&motion).unwrap();
    let (preview, _) = settle(&mut gpu, &mut session, Instant::now(), &options);
    assert_ne!(rgb(&preview, MARKER), rgb(&before, MARKER));
    assert_eq!(writes.lock().unwrap().len(), written);
    disconnect.store(true, Ordering::Release);
    let due = Instant::now() + Duration::from_millis(50);
    assert_eq!(sample(&mut session, due), Step::Event(Event::Disconnect));
    assert!(session.take_trial().is_none());
    assert_eq!(writes.lock().unwrap().len(), written);
    assert!(!session.is_captured());
    drop(session);

    let (account, disconnect, writes) = same_profile_fixture();
    let deadline = Instant::now() + Duration::from_secs(15);
    let mut session = begin_reconnect(window, &mut gpu, base.path(), account, deadline, &options);
    let written = writes.lock().unwrap().len();
    let due = Instant::now() + Duration::from_millis(50);
    assert_eq!(sample(&mut session, due), Step::Pending);
    // Idle sends just the ground flag. A retained look would choose a different packet.
    assert_eq!(
        writes.lock().unwrap().len() - written,
        zipped(&[3, 1]).len()
    );
    let (after, frame) = settle(&mut gpu, &mut session, due, &options);
    assert_eq!(frame.observation.unwrap().state, 16);
    assert_eq!(before, after);

    // Fresh motion still works when a sample is due.
    session.device_event(&motion).unwrap();
    let due = due + Duration::from_millis(50);
    assert_eq!(sample(&mut session, due), Step::Pending);
    let (turned, _) = settle(&mut gpu, &mut session, due, &options);
    assert_ne!(rgb(&turned, MARKER), rgb(&after, MARKER));
    assert_eq!(preview, turned);

    disconnect.store(true, Ordering::Release);
    assert_eq!(sample(&mut session, due), Step::Eof);
    session.set_captured(false).unwrap();
    assert!(!session.is_captured());
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_idle_trial_requires_sample_and_clean_end() {
    use std::sync::atomic::Ordering;

    enum End {
        EarlyClose,
        Close,
        Eof,
        Failed,
    }

    let gpu = Offscreen::new().unwrap();
    for end in [End::EarlyClose, End::Close, End::Eof, End::Failed] {
        let (mut account, disconnect, writes) = same_profile_fixture();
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
        let now = Instant::now();
        assert!(matches!(next(&mut session, now), Event::Join(_)));
        assert_eq!(next(&mut session, now), Event::Correction);
        for _ in 0..11 {
            assert_eq!(next(&mut session, now), Event::Terrain);
        }
        assert_eq!(next(&mut session, now), Event::Object);
        assert_eq!(sample(&mut session, now), Step::Pending);
        assert!(session.take_trial().is_none());

        if matches!(end, End::EarlyClose) {
            assert!(session.close_trial().unwrap().is_none());
            continue;
        }

        session
            .window_event(window, &WindowEvent::Focused(true))
            .unwrap();
        session.set_captured(true).unwrap();
        assert!(session.is_captured());
        let before = writes.lock().unwrap().len();
        let due = now + Duration::from_millis(50);
        assert_eq!(sample(&mut session, due), Step::Pending);
        assert_eq!(writes.lock().unwrap().len() - before, zipped(&[3, 1]).len());

        let report = match end {
            End::Close => session
                .close_trial()
                .unwrap()
                .expect("idle report on close"),
            End::Eof => {
                disconnect.store(true, Ordering::Release);
                assert_eq!(sample(&mut session, due), Step::Eof);
                let report = session.take_trial().expect("idle report on EOF");
                assert!(session.take_trial().is_none());
                report
            }
            End::Failed => {
                assert_eq!(session.poll(now), Err(kestrel_client::Error::Order));
                assert!(session.take_trial().is_none());
                continue;
            }
            End::EarlyClose => unreachable!("handled before idle sample"),
        };
        assert_eq!(report.final_feet, report.spawn.feet);
        assert_eq!(
            (report.held_ticks, report.steps, report.corrections),
            (0, 0, 0)
        );
        assert!(!report.released);
    }
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_encrypted_viewport_captures() {
    let window = WindowId::dummy();
    let mut gpu = Offscreen::new().unwrap();
    let mut service = Service {
        key: Arc::new(PrivateKey::new(&mut getrandom::SysRng, 1024).unwrap()),
        mode: Mode::Capture,
        writes: Default::default(),
        joins: 0,
        hash: String::new(),
        opens: 0,
        aborts: 0,
    };
    let base = tempfile::tempdir().unwrap();
    write_tile(base.path(), "blocks/stone", &[[255, 0, 0]]);
    write_tile(base.path(), "blocks/dirt", &[[0, 0, 255]]);
    let keep =
        std::env::var_os("KESTREL_RETAIN_FIXTURE").as_deref() == Some(std::ffi::OsStr::new("1"));
    let captures = if keep {
        let out = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../out");
        std::fs::create_dir_all(&out).unwrap();
        tempfile::Builder::new()
            .prefix("viewport-")
            .tempdir_in(out)
            .unwrap()
    } else {
        tempfile::tempdir().unwrap()
    };
    let dir = captures.path();
    let plan = json!({"schema":1,"width":WIDTH,"height":HEIGHT,"marker":MARKER,"update":UPDATE});
    std::fs::write(dir.join("markers.json"), plan.to_string()).unwrap();
    let mut runs = Vec::new();
    for run in 1..=2 {
        service.writes.lock().unwrap().clear();
        let pack = Terrain::load(Some(base.path()), &[]).unwrap();
        let mut session = viewport::connect(
            window,
            gpu.device(),
            capture::FORMAT,
            pack,
            &mut service,
            Instant::now() + Duration::from_secs(10),
        )
        .unwrap();
        let now = Instant::now();
        let mut opts = Options {
            eye_height: 1.5,
            fov_y: 1.,
            far: 128.,
            sections: 0,
            upload: Budget {
                regions: 8,
                bytes: 0,
            },
            observe: Some((POS, 9)),
        };
        assert!(!session.is_captured());
        session
            .window_event(window, &WindowEvent::Focused(true))
            .unwrap();
        session.set_captured(true).unwrap();
        assert!(!session.is_captured());
        assert!(matches!(next(&mut session, now), Event::Join(_)));
        assert!(
            draw(&mut gpu, &mut session, now, &opts)
                .1
                .unwrap()
                .is_none()
        );
        assert_eq!(next(&mut session, now), Event::Correction);
        assert_eq!(session.readiness(), Ok(Readiness::WaitingTerrain));
        session.set_captured(true).unwrap();
        assert!(session.is_captured());
        for _ in 0..11 {
            assert_eq!(next(&mut session, now), Event::Terrain);
        }
        assert_eq!(session.readiness(), Ok(Readiness::Unsupported));
        assert_eq!(next(&mut session, now), Event::Object);
        let deferred = draw(&mut gpu, &mut session, now, &opts).1.unwrap().unwrap();
        assert_eq!(deferred.sections.pending, 49);
        assert!(deferred.observation.is_none());
        opts.sections = 8;
        let deferred = draw(&mut gpu, &mut session, now, &opts).1.unwrap().unwrap();
        assert!(deferred.gpu.pending > 0 && deferred.observation.is_none());
        assert_eq!(deferred.sections.sent, 8);
        assert_eq!(deferred.sections.pending, 41);
        opts.upload.bytes = 4 << 20;
        let (a, frame) = settle(&mut gpu, &mut session, now, &opts);
        let before = record(&dir.join(format!("{run}-before.png")), &a, frame);
        assert_eq!(before["state"], 16);
        assert!(
            rgb(&a, UPDATE)
                .as_chunks::<3>()
                .0
                .iter()
                .all(|px| px[0] > 100 && px[1..] == [0, 0])
        );
        assert_eq!(next(&mut session, now), Event::Terrain);
        let (b, frame) = settle(&mut gpu, &mut session, now, &opts);
        let after = record(&dir.join(format!("{run}-after.png")), &b, frame);
        assert_eq!(after["state"], 48);
        assert!(
            rgb(&b, UPDATE)
                .as_chunks::<3>()
                .0
                .iter()
                .all(|px| px[..2] == [0, 0] && px[2] > 100)
        );
        assert_eq!(before["marker"], after["marker"]);
        assert_ne!(before["block"], after["block"]);
        assert_eq!(before["entity_revision"], after["entity_revision"]);
        assert!(
            before["section_revision"].as_u64().unwrap()
                < after["section_revision"].as_u64().unwrap()
        );
        // A fresh hidden-actor update must remove the marker pixels and
        // invalidate the observation even though the updated block is stable.
        assert_eq!(next(&mut session, now), Event::Object);
        let (hidden, frame) = settle(&mut gpu, &mut session, now, &opts);
        assert!(frame.observation.is_none());
        assert_ne!(rgb(&hidden, MARKER), rgb(&b, MARKER));
        assert_eq!(rgb(&hidden, UPDATE), rgb(&b, UPDATE));
        assert_eq!(next(&mut session, now), Event::Disconnect);
        assert!(!session.is_captured());
        assert!(matches!(
            draw(&mut gpu, &mut session, now, &opts).1,
            Err(Error::Closed)
        ));
        runs.push(json!({"before":before,"after":after}));
    }
    assert_eq!((service.opens, service.joins), (2, 2));
    for stage in ["before", "after"] {
        assert_eq!(
            runs[0][stage]["frame_sha256"],
            runs[1][stage]["frame_sha256"]
        );
    }
    std::fs::write(
        dir.join("fixture.json"),
        json!({"evidence":"fixture","runs":runs}).to_string(),
    )
    .unwrap();
    if keep {
        println!(
            "Kestrel fixture: {}",
            captures.keep().file_name().unwrap().to_str().unwrap()
        );
    }
}

#[path = "burst.rs"]
mod burst;

pub(super) fn burst_transcript() -> Vec<Vec<u8>> {
    burst::transcript()
}

#[path = "sky.rs"]
mod sky;
#[path = "sky_actors.rs"]
mod sky_actors;
#[path = "walk.rs"]
mod walk;

#[path = "alpha_recovery.rs"]
mod alpha_recovery;
#[path = "alpha_reload.rs"]
mod alpha_reload;

#[path = "abilities.rs"]
mod abilities;

#[path = "camera_target.rs"]
mod camera_target;
#[path = "suspension_viewport.rs"]
mod suspension_viewport;

#[path = "mode.rs"]
mod mode;

#[path = "block_faces.rs"]
mod block_faces;
#[path = "block_hand.rs"]
mod block_hand;
#[path = "block_io.rs"]
mod block_io;
#[path = "block_occlusion.rs"]
mod block_occlusion;
#[path = "block_order.rs"]
mod block_order;
#[path = "block_stale.rs"]
mod block_stale;
#[path = "block_trial.rs"]
mod block_trial;
#[path = "block_turn.rs"]
mod block_turn;
#[path = "block_use.rs"]
mod block_use;
#[path = "item_focus.rs"]
mod item_focus;
#[path = "item_io.rs"]
mod item_io;
#[path = "item_stale.rs"]
mod item_stale;
#[path = "item_use.rs"]
mod item_use;
#[path = "look.rs"]
mod look;
#[path = "primary.rs"]
mod primary;
#[path = "primary_focus.rs"]
mod primary_focus;
#[path = "primary_io.rs"]
mod primary_io;
#[path = "primary_stale.rs"]
mod primary_stale;
#[path = "primary_turn.rs"]
mod primary_turn;
#[path = "sneak.rs"]
mod sneak;

#[path = "trial.rs"]
mod trial;

mod trial_frames {
    use super::*;

    pub(super) fn save(
        dir: &Path,
        run: usize,
        stage: &str,
        pixels: &[u8],
        frame: &Encoded,
    ) -> Value {
        assert_eq!(frame.sections.pending, 0);
        assert_eq!(frame.gpu.pending, 0);
        assert_eq!(frame.gpu.deferred_bytes, 0);
        let expected_z = if matches!(stage, "walked" | "empty" | "restored") {
            16.6
        } else {
            15.4
        };
        assert_eq!(frame.pose.feet[..2], [8.5, 3.0]);
        assert!((frame.pose.feet[2] - expected_z).abs() < 1e-10);
        assert_eq!((frame.pose.yaw, frame.pose.pitch), (0., 0.));
        let observation = frame.observation.map(|obs| {
            json!({
                "state":obs.state, "section_revision":obs.section_revision,
                "entity_revision":obs.entity_revision
            })
        });
        let hash = save_png(&dir.join(format!("{run}-{stage}.png")), pixels);
        json!({
            "number":frame.number, "resource_revision":frame.resource_revision,
            "frame_sha256":hash, "observation":observation
        })
    }
}

pub(super) fn walk_transcript() -> Vec<Vec<u8>> {
    walk::transcript()
}
