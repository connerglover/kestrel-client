//! Synthetic plaintext at the protected-stream boundary. No network or account.

use kestrel_client::{
    Error,
    controls::Key,
    play::{Event, Readiness},
    transport::{Input, Pump, Step},
};
use kestrel_protocol::admission::ExpectedProfile;
use kestrel_scene::session::Scene;
use kestrel_studio::capture::{FORMAT, Offscreen};
use std::{
    cell::RefCell,
    collections::VecDeque,
    io::{self, ErrorKind, Read, Write},
    rc::Rc,
    time::{Duration, Instant},
};

const LOGIN: &[u8] = b"\x30\x02\x2400112233-4455-4677-8899-aabbccddeeff\x09Pump_Test";
const JOIN: &[u8] = b"\x0f\x01\0\0\0\x42\0\0\x01\x02\x04flat\0";
const SETTINGS: &[u8] = b"\x0b\x15\x05en_US\x06\x02\x00\x00";
const RESPAWN: &[u8] = b"\x0c\x07\0\0\0\0\x01\0\x04flat";
const KEEPALIVE: &[u8] = &[3, 0, 0xac, 2];
const TICK: Duration = Duration::from_millis(50);

#[derive(Default)]
struct Wire {
    incoming: VecDeque<u8>,
    sent: Vec<u8>,
    flushes: Vec<usize>,
    block_write: bool,
    block_flush: bool,
}

#[derive(Clone, Default)]
struct Peer(Rc<RefCell<Wire>>);

impl Peer {
    fn send(&self, bytes: &[u8]) {
        self.0.borrow_mut().incoming.extend(bytes);
    }

    fn vitals(&self, health: f32) {
        self.send(&[10, 6]);
        self.send(&health.to_be_bytes());
        self.send(&[17]);
        self.send(&2.5_f32.to_be_bytes());
    }

    fn expect(&self, bytes: &[u8], flushes: &[usize]) {
        let mut wire = self.0.borrow_mut();
        assert_eq!(wire.sent, bytes);
        assert_eq!(wire.flushes, flushes);
        wire.sent.clear();
        wire.flushes.clear();
    }
}

impl Read for Peer {
    fn read(&mut self, dst: &mut [u8]) -> io::Result<usize> {
        let mut wire = self.0.borrow_mut();
        if wire.incoming.is_empty() {
            return Err(ErrorKind::WouldBlock.into());
        }
        wire.incoming.read(dst)
    }
}

impl Write for Peer {
    fn write(&mut self, src: &[u8]) -> io::Result<usize> {
        // Expose each partial write so input can change between accepted bytes.
        let mut wire = self.0.borrow_mut();
        if std::mem::take(&mut wire.block_write) {
            return Err(ErrorKind::WouldBlock.into());
        }
        wire.sent.write(&src[..src.len().min(1)])
    }

    fn flush(&mut self) -> io::Result<()> {
        let mut wire = self.0.borrow_mut();
        if std::mem::take(&mut wire.block_flush) {
            return Err(ErrorKind::WouldBlock.into());
        }
        let end = wire.sent.len();
        wire.flushes.push(end);
        Ok(())
    }
}

fn admit(scene: &mut Scene, now: Instant) -> (Pump<Peer>, Peer) {
    let peer = Peer::default();
    peer.send(LOGIN);
    peer.send(JOIN);
    let uuid = 0x00112233_4455_4677_8899_aabbccddeeff_u128.to_be_bytes();
    let profile = ExpectedProfile::new(uuid, "Pump_Test").unwrap();
    let mut pump = Pump::admit(scene, peer.clone(), profile, now).unwrap();
    assert!(matches!(
        pump.poll(scene, now),
        Ok(Step::Event(Event::Join(_)))
    ));
    assert!(pump.session(scene).unwrap().vitals().is_none());
    peer.expect(&[], &[]);
    assert!(drain(&mut pump, scene, now).is_empty());
    peer.expect(SETTINGS, &[SETTINGS.len()]);
    (pump, peer)
}

fn drain(pump: &mut Pump<Peer>, scene: &mut Scene, now: Instant) -> Vec<Event> {
    let mut events = Vec::new();
    for _ in 0..96 {
        match pump.poll(scene, now).unwrap() {
            Step::Event(event) => events.push(event),
            Step::Progress => {}
            Step::Pending => return events,
            Step::Eof => panic!("unexpected EOF"),
        }
    }
    panic!("pump failed to settle");
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_only_the_server_can_respawn_or_move_the_observed_player() {
    let gpu = Offscreen::rgba8(true).unwrap();
    let mut scene = Scene::new(gpu.device(), FORMAT, 32, [[0; 4]; 256]);
    let mut now = Instant::now();
    let (mut pump, peer) = admit(&mut scene, now);
    // One full skylit section containing the authoritative position.
    peer.send(&[0x8d, 0x62, 0x26, 1, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1]);
    peer.send(&[16]);
    peer.send(&[0; 12_288 + 256 - 1]);
    let mut correction = vec![34, 8];
    for coordinate in [0.5_f64, 1.0, 0.5] {
        correction.extend(coordinate.to_be_bytes());
    }
    correction.extend([0; 9]);
    let mut ack = correction.clone();
    ack[1] = 6;
    peer.send(&correction);
    peer.vitals(12.5);
    assert_eq!(
        drain(&mut pump, &mut scene, now),
        [Event::Terrain, Event::Correction, Event::Vitals]
    );
    peer.expect(&ack, &[35]);
    let vitals = pump.session(&scene).unwrap().vitals().unwrap();
    assert_eq!(
        (vitals.health, vitals.food, vitals.saturation),
        (12.5, 17, 2.5)
    );
    pump.input(&scene, Input::Focus(true)).unwrap();
    pump.input(&scene, Input::RequestRespawn).unwrap();
    let pose = pump.session(&scene).unwrap().pose();
    assert_eq!(pump.session(&scene).unwrap().readiness(), Readiness::Ready);
    pump.input(&scene, Input::Key(Key::Forward, true)).unwrap();
    pump.input(&scene, Input::Look(12., 4.)).unwrap();
    now += TICK;
    assert!(drain(&mut pump, &mut scene, now).is_empty());
    assert_eq!(pump.display_pose(&scene), Ok(pose));
    peer.expect(&[], &[]);

    peer.vitals(0.);
    now += TICK;
    assert_eq!(drain(&mut pump, &mut scene, now), [Event::Vitals]);
    assert_eq!(pump.session(&scene).unwrap().vitals().unwrap().health, 0.);
    // A camera change during death does not replace the last player pose.
    peer.send(&[2, 0x43, 99]);
    assert_eq!(drain(&mut pump, &mut scene, now), [Event::Camera]);
    assert_eq!(pump.session(&scene).unwrap().camera_target(), Some(99));
    pump.input(&scene, Input::Look(12., 4.)).unwrap();
    now += Duration::from_secs(2);
    peer.send(KEEPALIVE);
    assert_eq!(drain(&mut pump, &mut scene, now), [Event::KeepAlive(300)]);
    peer.expect(KEEPALIVE, &[4]);

    pump.input(&scene, Input::RequestRespawn).unwrap();
    now += TICK;
    assert!(drain(&mut pump, &mut scene, now).is_empty());
    assert_eq!(pump.display_pose(&scene), Ok(pose));
    assert_eq!(pump.session(&scene).unwrap().readiness(), Readiness::Dead);
    peer.expect(&[], &[]);
    peer.send(RESPAWN);
    assert_eq!(drain(&mut pump, &mut scene, now), [Event::Respawn]);
    peer.expect(&[], &[]);
    assert!(pump.session(&scene).unwrap().vitals().is_none());
    assert_eq!(pump.session(&scene).unwrap().camera_target(), Some(0x42));
    assert_eq!(pump.display_pose(&scene), Ok(None));
    peer.send(&correction);
    peer.vitals(20.);
    assert_eq!(
        drain(&mut pump, &mut scene, now),
        [Event::Correction, Event::Vitals]
    );
    peer.expect(&ack, &[35]);
    now += TICK;
    assert!(drain(&mut pump, &mut scene, now).is_empty());
    assert_eq!(pump.session(&scene).unwrap().readiness(), Readiness::Ready);
    assert_eq!(pump.display_pose(&scene), Ok(pose));
    peer.expect(&[], &[]);

    peer.vitals(0.);
    assert_eq!(drain(&mut pump, &mut scene, now), [Event::Vitals]);
    pump.input(&scene, Input::RequestRespawn).unwrap();
    now += TICK;
    assert!(drain(&mut pump, &mut scene, now).is_empty());
    peer.expect(&[], &[]);
    pump.close(&mut scene).unwrap();
    assert!(matches!(pump.session(&scene), Err(Error::Closed)));
    assert_eq!(
        pump.input(&scene, Input::RequestRespawn),
        Err(Error::Closed)
    );
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_repeated_respawn_input_never_writes_or_interrupts_a_stalled_keepalive() {
    let gpu = Offscreen::rgba8(true).unwrap();
    let mut scene = Scene::new(gpu.device(), FORMAT, 32, [[0; 4]; 256]);
    let mut now = Instant::now();
    let (mut pump, peer) = admit(&mut scene, now);
    peer.vitals(0.);
    assert_eq!(drain(&mut pump, &mut scene, now), [Event::Vitals]);
    // A local request is inert regardless of focus.
    pump.input(&scene, Input::RequestRespawn).unwrap();
    pump.input(&scene, Input::Focus(true)).unwrap();
    now += TICK;
    assert!(drain(&mut pump, &mut scene, now).is_empty());
    pump.input(&scene, Input::RequestRespawn).unwrap();
    pump.input(&scene, Input::Focus(false)).unwrap();
    pump.input(&scene, Input::Focus(true)).unwrap();
    now += TICK;
    assert!(drain(&mut pump, &mut scene, now).is_empty());
    peer.expect(&[], &[]);

    // Prove that the first actual write attempt belongs to the keepalive.
    peer.0.borrow_mut().block_write = true;
    pump.input(&scene, Input::RequestRespawn).unwrap();
    now += TICK;
    assert!(drain(&mut pump, &mut scene, now).is_empty());
    assert!(peer.0.borrow().block_write);
    peer.expect(&[], &[]);

    peer.send(KEEPALIVE);
    assert_eq!(
        pump.poll(&mut scene, now),
        Ok(Step::Event(Event::KeepAlive(300)))
    );
    assert_eq!(pump.poll(&mut scene, now), Ok(Step::Pending));
    assert!(!peer.0.borrow().block_write);
    assert_eq!(pump.poll(&mut scene, now), Ok(Step::Progress));
    assert_eq!(peer.0.borrow().sent, KEEPALIVE[..1]);
    pump.input(&scene, Input::RequestRespawn).unwrap();
    pump.input(&scene, Input::RequestRespawn).unwrap();
    now += TICK;
    peer.0.borrow_mut().block_flush = true;
    assert!(drain(&mut pump, &mut scene, now).is_empty());
    assert_eq!(peer.0.borrow().sent, KEEPALIVE);
    assert!(peer.0.borrow().flushes.is_empty());
    pump.input(&scene, Input::Focus(false)).unwrap();
    assert!(drain(&mut pump, &mut scene, now).is_empty());
    peer.expect(KEEPALIVE, &[4]);
    pump.input(&scene, Input::Focus(true)).unwrap();
    peer.vitals(0.);
    now += TICK;
    assert_eq!(drain(&mut pump, &mut scene, now), [Event::Vitals]);
    pump.input(&scene, Input::RequestRespawn).unwrap();
    now += TICK;
    assert!(drain(&mut pump, &mut scene, now).is_empty());
    peer.expect(&[], &[]);
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_fragmented_death_triggers_no_respawn_and_preserves_negotiated_keepalive_framing() {
    let gpu = Offscreen::rgba8(true).unwrap();
    let mut scene = Scene::new(gpu.device(), FORMAT, 32, [[0; 4]; 256]);
    let now = Instant::now();
    let (mut pump, peer) = admit(&mut scene, now);
    pump.input(&scene, Input::Focus(true)).unwrap();
    // Threshold 64. Hold back one saturation byte from a negative health update.
    peer.send(&[2, 0x46, 64, 11, 0, 6]);
    peer.send(&(-0.5_f32).to_be_bytes());
    peer.send(&[17, 0x40, 0x20, 0]);
    assert_eq!(drain(&mut pump, &mut scene, now), [Event::Compression]);
    assert!(pump.session(&scene).unwrap().vitals().is_none());
    pump.input(&scene, Input::RequestRespawn).unwrap();
    peer.send(&[0]);
    assert_eq!(drain(&mut pump, &mut scene, now + TICK), [Event::Vitals]);
    peer.expect(&[], &[]);
    pump.input(&scene, Input::RequestRespawn).unwrap();
    let echo = &[4, 0, 0, 0xac, 2];
    peer.send(echo);
    assert_eq!(
        drain(&mut pump, &mut scene, now + TICK * 2),
        [Event::KeepAlive(300)]
    );
    peer.expect(echo, &[5]);
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_observer_never_starts_a_local_respawn_deadline() {
    let gpu = Offscreen::rgba8(true).unwrap();
    let mut scene = Scene::new(gpu.device(), FORMAT, 32, [[0; 4]; 256]);
    let now = Instant::now();
    let (mut pump, peer) = admit(&mut scene, now);
    // Supply the initial position so its independent deadline is satisfied.
    let mut position = [0; 35];
    position[..2].copy_from_slice(&[34, 8]);
    peer.send(&position);
    assert_eq!(drain(&mut pump, &mut scene, now), [Event::Correction]);
    position[1] = 6;
    peer.expect(&position, &[35]);
    peer.vitals(0.);
    assert_eq!(drain(&mut pump, &mut scene, now), [Event::Vitals]);
    pump.input(&scene, Input::Focus(true)).unwrap();
    pump.input(&scene, Input::RequestRespawn).unwrap();
    assert!(drain(&mut pump, &mut scene, now).is_empty());
    peer.expect(&[], &[]);

    // A positive health update cannot substitute for an inbound Respawn.
    peer.vitals(20.);
    assert_eq!(drain(&mut pump, &mut scene, now + TICK), [Event::Vitals]);
    for seconds in [15, 30, 45] {
        let at = now + Duration::from_secs(seconds);
        pump.input(&scene, Input::RequestRespawn).unwrap();
        peer.send(KEEPALIVE);
        assert_eq!(drain(&mut pump, &mut scene, at), [Event::KeepAlive(300)]);
        assert_eq!(pump.session(&scene).unwrap().readiness(), Readiness::Dead);
        peer.expect(KEEPALIVE, &[4]);
    }
    peer.send(RESPAWN);
    assert_eq!(
        drain(&mut pump, &mut scene, now + Duration::from_secs(46)),
        [Event::Respawn]
    );
    assert_eq!(
        pump.session(&scene).unwrap().readiness(),
        Readiness::WaitingPosition
    );
    peer.expect(&[], &[]);
}
