//! Held physical W, camera readback and peer-visible movement on authored flat terrain.
use super::*;
use kestrel_client::desktop::KeyStroke;
use std::sync::atomic::Ordering;
use winit::{
    event::ElementState,
    keyboard::{KeyCode, PhysicalKey},
};

const START: [f64; 3] = [8.5, 3.0, 15.4];
const ADJUST_Z: f64 = -0.96;

// Two adjacent columns have stone at y=2, known air above and full skylight.
// A colored marker at (8, 4, 20) faces the player walking along +Z.
pub(super) fn column(z: i32, marker: Option<u8>) -> Vec<u8> {
    let mut body = vec![0x21];
    body.extend(0i32.to_be_bytes());
    body.extend(z.to_be_bytes());
    body.extend([1, 0, u8::from(marker.is_some())]);
    if let Some(state) = marker {
        let mut section = vec![0; 12_288 + 256];
        for word in section[2 * 512..2 * 768].as_chunks_mut::<2>().0 {
            word[0] = 16;
        }
        if z == 1 {
            section[2 * (8 + 16 * 4 + 256 * 4)] = state;
        }
        section[10_240..12_288].fill(255);
        body.extend(sized(section.len()));
        body.extend(section);
    } else {
        body.push(0);
    }
    zipped(&body)
}

pub(super) fn transcript() -> Vec<Vec<u8>> {
    vec![
        [
            frame(&[3, 0]),
            zipped(SUCCESS),
            zipped(JOIN),
            zipped(&correction(START, 0., 0)),
            column(0, Some(48)),
            column(1, Some(48)),
        ]
        .concat(),
        zipped(&correction([0., 0., ADJUST_Z], 0., 31)),
        column(1, None),
        column(1, Some(48)),
        zipped(BYE),
    ]
}

fn w(state: ElementState, repeat: bool, synthetic: bool) -> KeyStroke {
    KeyStroke {
        physical_key: PhysicalKey::Code(KeyCode::KeyW),
        state,
        repeat,
        synthetic,
    }
}

fn position(z: f64) -> Vec<u8> {
    let mut body = vec![4];
    for coordinate in [START[0], START[1], z] {
        body.extend(coordinate.to_be_bytes());
    }
    body.push(1);
    body
}

fn acknowledgement(z: f64) -> Vec<u8> {
    let mut body = correction([START[0], START[1], z], 0., 0);
    body[0] = 6;
    body
}

fn blue_at_center_row(pixels: &[u8], x: usize) -> bool {
    let offset = 4 * ((HEIGHT / 2) * WIDTH + x);
    let rgba = &pixels[offset..offset + 4];
    rgba[0] == 0 && rgba[1] == 0 && rgba[2] > 100 && rgba[3] == 255
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_walk_across_column_then_stop_at_unloaded_support() {
    let mut gpu = Offscreen::new().unwrap();
    let window = WindowId::dummy();
    let base = tempfile::tempdir().unwrap();
    write_tile(base.path(), "blocks/stone", &[[255, 0, 0]]);
    write_tile(base.path(), "blocks/dirt", &[[0, 0, 255]]);
    let (mut account, gate, writes) = walk_fixture();
    let mut session = viewport::connect(
        window,
        gpu.device(),
        capture::FORMAT,
        Terrain::load(Some(base.path()), &[]).unwrap(),
        &mut account,
        Instant::now() + Duration::from_secs(15),
    )
    .unwrap();
    // The peer retains the initial RSA reply ahead of its decrypted play frames.
    let mut offset = writes.lock().unwrap().len();
    let framing = Framing::negotiated(&[0]).unwrap();
    let mut reply = |body: &[u8]| {
        let written = writes.lock().unwrap();
        let mut bytes = &written[offset..];
        if let Some((&id, payload)) = body.split_first() {
            let packet = framing.read(&mut bytes).unwrap();
            assert_eq!(packet.id(), id);
            assert_eq!(packet.payload(), payload);
        }
        assert!(bytes.is_empty(), "unexpected additional peer output");
        offset = written.len();
    };
    let mut now = Instant::now();
    let tick = Duration::from_millis(50);
    let mut z = START[2];
    assert!(matches!(next(&mut session, now), Event::Join(_)));
    reply(&[]);
    assert_eq!(next(&mut session, now), Event::Correction);
    reply(SETTINGS);
    for _ in 0..2 {
        assert_eq!(next(&mut session, now), Event::Terrain);
    }
    assert_eq!(sample(&mut session, now), Step::Pending);
    reply(&acknowledgement(z));
    let opts = Options {
        observe: None,
        ..reconnect_options()
    };
    let (before, _) = settle(&mut gpu, &mut session, now, &opts);
    // At fov_y=1, the 1-block marker's projected half-width grows
    // from about 9.6 to 12.9 px. Pixel 75 lies between those edges.
    assert!(blue_at_center_row(&before, WIDTH / 2));
    assert!(!blue_at_center_row(&before, 75));
    session
        .window_event(window, &WindowEvent::Focused(true))
        .unwrap();
    session.set_captured(true).unwrap();
    assert!(session.is_captured());
    let press = w(ElementState::Pressed, false, false);
    session.keyboard_event(window, press).unwrap();
    for _ in 0..12 {
        now += tick;
        z += 0.1;
        assert_eq!(sample(&mut session, now), Step::Pending);
        reply(&position(z));
    }
    let (walked, _) = settle(&mut gpu, &mut session, now, &opts);
    assert!(blue_at_center_row(&walked, WIDTH / 2));
    assert!(blue_at_center_row(&walked, 75));

    session
        .window_event(window, &WindowEvent::Focused(false))
        .unwrap();
    session
        .window_event(window, &WindowEvent::Focused(true))
        .unwrap();
    assert!(!session.is_captured());
    now += tick;
    assert_eq!(sample(&mut session, now), Step::Pending);
    reply(&[]);
    session.set_captured(true).unwrap();
    for stroke in [
        w(ElementState::Pressed, true, false),
        w(ElementState::Pressed, false, true),
    ] {
        session.keyboard_event(window, stroke).unwrap();
        now += tick;
        assert_eq!(sample(&mut session, now), Step::Pending);
        reply(&[3, 1]);
    }
    assert_eq!(settle(&mut gpu, &mut session, now, &opts).0, walked);

    // The relative correction uses the last flushed local position as its base.
    gate.store(1, Ordering::Release);
    assert_eq!(next(&mut session, now), Event::Correction);
    assert_eq!(sample(&mut session, now), Step::Pending);
    z += ADJUST_Z;
    reply(&acknowledgement(z));
    let (corrected, _) = settle(&mut gpu, &mut session, now, &opts);
    assert!(blue_at_center_row(&corrected, WIDTH / 2));
    assert!(!blue_at_center_row(&corrected, 75));

    // z ~= 15.64 leaves the current footprint supported, but the next
    // footprint extends past 16 into the column that just disappeared.
    gate.store(2, Ordering::Release);
    assert_eq!(next(&mut session, now), Event::Terrain);
    let (unloaded, _) = settle(&mut gpu, &mut session, now, &opts);
    assert!(!blue_at_center_row(&unloaded, WIDTH / 2));
    session.keyboard_event(window, press).unwrap();
    now += tick;
    assert_eq!(sample(&mut session, now), Step::Pending);
    reply(&[3, 1]);
    assert_eq!(settle(&mut gpu, &mut session, now, &opts).0, unloaded);

    gate.store(3, Ordering::Release);
    assert_eq!(next(&mut session, now), Event::Terrain);
    now += tick;
    assert_eq!(sample(&mut session, now), Step::Pending);
    reply(&position(z + 0.1));
    session
        .keyboard_event(window, w(ElementState::Released, false, false))
        .unwrap();
    now += tick;
    assert_eq!(sample(&mut session, now), Step::Pending);
    reply(&[3, 1]);
    let (restored, _) = settle(&mut gpu, &mut session, now, &opts);
    assert!(blue_at_center_row(&restored, WIDTH / 2));
    gate.store(4, Ordering::Release);
    assert_eq!(next(&mut session, now), Event::Disconnect);
    assert!(!session.is_captured());
    assert!(matches!(
        draw(&mut gpu, &mut session, now, &opts).1,
        Err(Error::Closed)
    ));
    reply(&[]);
}
