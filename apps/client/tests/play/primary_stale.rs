//! A freshly spawned actor can reuse an ID before a click reaches the wire.
use super::*;
use winit::event::ElementState::{Pressed, Released};

#[test]
#[ignore = "requires wgpu"]
fn gpu_primary_click_cannot_transfer_to_an_identical_replacement() {
    let (mut account, phase, writes) = staged_fixture(|| {
        let mut stages = primary::transcript();
        stages.truncate(2); // Flat spawn, then sheep 300.
        let mut destroy = zipped(&[0x13, 1, 0xac, 0x02]);
        let tail = destroy.split_off(1);
        stages.push(destroy);
        stages.push([tail, stages[1].clone()].concat());
        stages
    });
    let mut gpu = Offscreen::new().unwrap();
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
    let now = Instant::now();
    assert!(matches!(next(&mut session, now), Event::Join(_)));
    for event in [Event::Correction, Event::Terrain] {
        assert_eq!(next(&mut session, now), event);
    }
    assert_eq!(sample(&mut session, now), Step::Pending);
    session
        .window_event(window, &WindowEvent::Focused(true))
        .unwrap();
    session.set_captured(true).unwrap();
    let options = Options {
        eye_height: 1.25,
        observe: Some(([8, 2, 8], 300)),
        ..reconnect_options()
    };
    phase.store(1, Ordering::Release);
    assert_eq!(next(&mut session, now), Event::Object);
    let (_, first) = settle(&mut gpu, &mut session, now, &options);
    let before = first.observation.unwrap().entity_revision;
    let start = writes.lock().unwrap().len();
    session
        .window_event(window, &primary::left(Pressed))
        .unwrap();
    session
        .window_event(window, &primary::left(Released))
        .unwrap();

    // A fragmented inbound update must hold even the first outgoing byte.
    phase.store(2, Ordering::Release);
    assert_eq!(sample(&mut session, now), Step::Pending);
    assert_eq!(writes.lock().unwrap().len(), start);
    phase.store(3, Ordering::Release);
    assert_eq!(next(&mut session, now), Event::Object);
    assert_eq!(next(&mut session, now), Event::Object);
    // Present the identical pose and ID before draining the pending click.
    let (_, replacement) = settle(&mut gpu, &mut session, now, &options);
    assert!(replacement.observation.unwrap().entity_revision > before);
    assert_eq!(sample(&mut session, now), Step::Pending);
    let swing = zipped(&[0x0a]);
    assert_eq!(&writes.lock().unwrap()[start..], swing);

    // The replacement is a valid target only for a fresh press.
    primary::click(&mut session, now);
    assert_eq!(
        &writes.lock().unwrap()[start..],
        [swing.clone(), swing, zipped(&[0x02, 0xac, 0x02, 1])].concat()
    );
    session.close().unwrap();
}
