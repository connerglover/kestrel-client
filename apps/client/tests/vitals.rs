//! Authored protocol 47 frames exercising public play state. No live session.

use kestrel_client::{
    Error,
    play::{Event, Readiness, Session, Slot},
    transport::{Input, Pump, Step},
};
use kestrel_protocol::{
    Error as WireError, admission::ExpectedProfile, framing::Framing, inventory::Stack,
    vitals::Vitals,
};
use kestrel_scene::session::Scene;
use kestrel_studio::capture::{FORMAT, Offscreen};
use std::{
    cell::RefCell,
    collections::VecDeque,
    io::{self, Read, Write},
    time::{Duration, Instant},
};

const JOIN: &[u8] = b"\x0f\x01\0\0\0\x42\0\0\x01\x02\x04flat\0";
const HEALTH: &[u8] = &[10, 6, 0x41, 0xac, 0, 0, 17, 0x40, 0x90, 0, 0];
const DEATH: &[u8] = &[10, 6, 0, 0, 0, 0, 17, 0x40, 0x90, 0, 0];
const VELOCITY: &[u8] = &[8, 0x12, 0x42, 0xff, 0xff, 0, 0, 0, 0];
const ALIVE: Vitals = Vitals {
    health: 21.5,
    food: 17,
    saturation: 4.5,
};

fn joined(scene: &mut Scene) -> Session {
    let mut session = Session::new(scene, Framing::default());
    assert_eq!(session.vitals(), None);
    let mut input = JOIN;
    assert!(matches!(
        session.receive(scene, &mut input),
        Ok(Event::Join(_))
    ));
    assert!(input.is_empty());
    assert_eq!(session.vitals(), None);
    assert_eq!(session.take_reply(scene), Ok(None));
    session
}

fn receive(session: &mut Session, scene: &mut Scene, mut input: &[u8]) -> Event {
    let event = session.receive(scene, &mut input).unwrap();
    assert!(input.is_empty());
    event
}

fn update(session: &mut Session, scene: &mut Scene) {
    assert_eq!(receive(session, scene, HEALTH), Event::Vitals);
    assert_eq!(session.vitals(), Some(ALIVE));
}

fn correction(feet: [f64; 3], yaw: f32, flags: u8) -> Vec<u8> {
    let mut correction = vec![34, 8];
    for coordinate in feet {
        correction.extend(coordinate.to_be_bytes());
    }
    correction.extend(yaw.to_be_bytes());
    correction.extend([0, 0, 0, 0, flags]);
    correction
}

fn correct(session: &mut Session, scene: &mut Scene, feet: [f64; 3]) {
    assert_eq!(
        receive(session, scene, &correction(feet, 0., 0)),
        Event::Correction
    );
    assert_eq!(session.pose().unwrap().feet, feet);
    assert!(session.take_reply(scene).unwrap().is_some());
}

fn respawn(session: &mut Session, scene: &mut Scene, dimension: i32) {
    let mut frame = *b"\x0c\x07\0\0\0\0\x01\0\x04flat";
    frame[2..6].copy_from_slice(&dimension.to_be_bytes());
    assert_eq!(receive(session, scene, &frame), Event::Respawn);
    assert_eq!(session.dimension(), Some(dimension));
}

fn window_items() -> Vec<u8> {
    // Last main-inventory slot, first hotbar slot, last hotbar slot.
    let mut frame = vec![106, 0x30, 0, 0, 45];
    for slot in 0..45 {
        match slot {
            35 => frame.extend([0, 2, 13, 0, 0, 0]),
            36 => frame.extend([0, 1, 64, 0, 0, 0]),
            44 => frame.extend([1, 11, 1, 0, 78, 0]),
            _ => frame.extend([0xff, 0xff]),
        }
    }
    frame
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_hotbar_and_held_slot_are_server_updates_scoped_to_one_life() {
    let gpu = Offscreen::rgba8(true).unwrap();
    let mut scene = Scene::new(gpu.device(), FORMAT, 32, [[0; 4]; 256]);
    let mut session = joined(&mut scene);
    let window = window_items();
    let set = [10, 0x2f, 0, 0, 40, 0, 5, 12, 0, 3, 0];
    let clear = [6, 0x2f, 0, 0, 36, 0xff, 0xff];
    let mut full = [None; 9];
    full[0] = Some(Stack {
        id: 1,
        count: 64,
        damage: 0,
    });
    full[8] = Some(Stack {
        id: 267,
        count: 1,
        damage: 78,
    });
    for dimension in [0, -1] {
        assert_eq!(session.selected_slot(), None);
        assert_eq!(session.hotbar(), [None; 9]);
        assert_eq!(session.inventory(), &[Slot::Unknown; 45]);
        assert_eq!(receive(&mut session, &mut scene, &clear), Event::Inventory);
        assert_eq!(session.inventory()[36], Slot::Empty);
        assert_eq!(session.inventory()[37], Slot::Unknown);
        let (mut head, tail) = window.split_at(window.len() - 1);
        assert_eq!(session.ingest(&mut scene, &mut head), Ok(None));
        assert_eq!(session.hotbar(), [None; 9]);
        assert_eq!(session.inventory()[37], Slot::Unknown);
        assert_eq!(receive(&mut session, &mut scene, tail), Event::Inventory);
        assert_eq!(session.inventory()[37], Slot::Empty);
        assert_eq!(
            session.inventory()[35],
            Slot::Occupied(Stack {
                id: 2,
                count: 13,
                damage: 0
            })
        );
        assert_eq!(session.hotbar(), full);
        assert_eq!(session.selected_slot(), None);
        assert_eq!(
            receive(&mut session, &mut scene, &[2, 9, 8]),
            Event::HeldItem
        );
        assert_eq!(session.selected_slot(), Some(8));

        correct(&mut session, &mut scene, [1., 64., 1.]);
        assert_eq!(receive(&mut session, &mut scene, DEATH), Event::Vitals);
        assert_eq!(session.selected_slot(), Some(8));
        assert_eq!(session.hotbar(), full);
        assert_eq!(receive(&mut session, &mut scene, &set), Event::Inventory);
        assert_eq!(receive(&mut session, &mut scene, &clear), Event::Inventory);
        let mut changed = full;
        changed[0] = None;
        changed[4] = Some(Stack {
            id: 5,
            count: 12,
            damage: 3,
        });
        assert_eq!(session.hotbar(), changed);
        // A different container can have a slot 40 without owning this hotbar.
        let mut other = set;
        other[2] = 1;
        other[6] = 4;
        assert_eq!(
            receive(&mut session, &mut scene, &other),
            Event::Unsupported(0x2f)
        );
        assert_eq!(session.hotbar(), changed);
        assert_eq!(
            receive(&mut session, &mut scene, &[2, 9, 0]),
            Event::HeldItem
        );
        assert_eq!(session.selected_slot(), Some(0));
        assert_eq!(receive(&mut session, &mut scene, &window), Event::Inventory);
        assert_eq!(session.hotbar(), full);
        assert_eq!(session.readiness(), Readiness::Dead);
        assert_eq!(session.take_reply(&scene), Ok(None));
        respawn(&mut session, &mut scene, dimension);
        assert_eq!(session.selected_slot(), None);
        assert_eq!(session.hotbar(), [None; 9]);
        assert_eq!(session.inventory(), &[Slot::Unknown; 45]);
    }
}

#[derive(Default)]
struct Peer {
    incoming: RefCell<VecDeque<u8>>,
    sent: RefCell<Vec<u8>>,
}

impl Read for &Peer {
    fn read(&mut self, dst: &mut [u8]) -> io::Result<usize> {
        match self.incoming.borrow_mut().read(dst)? {
            0 => Err(io::ErrorKind::WouldBlock.into()),
            n => Ok(n),
        }
    }
}

impl Write for &Peer {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.sent.borrow_mut().write(bytes)
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn drain(pump: &mut Pump<&Peer>, scene: &mut Scene, now: Instant) -> Vec<Event> {
    let mut events = Vec::new();
    for _ in 0..32 {
        match pump.poll(scene, now).unwrap() {
            Step::Event(event) => events.push(event),
            Step::Progress => {}
            Step::Pending => return events,
            Step::Eof => panic!("unexpected end of scripted input"),
        }
    }
    panic!("slot queue did not settle");
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_only_the_server_selects_slots_before_during_and_after_death_or_displacement() {
    let gpu = Offscreen::rgba8(true).unwrap();
    let mut scene = Scene::new(gpu.device(), FORMAT, 32, [[0; 4]; 256]);
    let mut now = Instant::now();
    let peer = Peer::default();
    let send = |frame: &[u8]| peer.incoming.borrow_mut().extend(frame);
    send(b"\x30\x02\x2400112233-4455-4677-8899-aabbccddeeff\x09Pump_Test");
    let uuid = 0x00112233_4455_4677_8899_aabbccddeeff_u128.to_be_bytes();
    let profile = ExpectedProfile::new(uuid, "Pump_Test").unwrap();
    let mut pump = Pump::admit(&mut scene, &peer, profile, now).unwrap();
    send(JOIN);
    // Full skylit column with one solid block. The observer position is
    // intentionally fractional and above air within the received column.
    send(&[0x8d, 0x62, 0x26, 1, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 16]);
    send(&[0; 12_288 + 256 - 1]);
    let position = correction([2.5, 3.75, 1.5], 0., 0);
    let mut ack = position.clone();
    ack[1] = 6;
    send(&position);
    send(&window_items());
    send(&[2, 9, 0]);
    assert!(matches!(
        drain(&mut pump, &mut scene, now).as_slice(),
        [
            Event::Join(_),
            Event::Terrain,
            Event::Correction,
            Event::Inventory,
            Event::HeldItem
        ]
    ));
    let settings: &[u8] = b"\x0b\x15\x05en_US\x06\x02\x00\x00";
    assert_eq!(peer.sent.take(), [settings, &ack].concat());
    assert_eq!(pump.session(&scene).unwrap().readiness(), Readiness::Ready);
    pump.input(&scene, Input::Focus(true)).unwrap();
    pump.input(&scene, Input::SelectSlot(8)).unwrap();
    pump.input(&scene, Input::ScrollSlot(1)).unwrap();
    now += Duration::from_millis(50);
    assert!(drain(&mut pump, &mut scene, now).is_empty());
    assert!(peer.sent.take().is_empty());
    assert_eq!(pump.session(&scene).unwrap().selected_slot(), Some(0));

    for (frame, event, blocked) in [
        (VELOCITY, Event::Impulse, Readiness::WaitingCorrection),
        (DEATH, Event::Vitals, Readiness::Dead),
    ] {
        send(frame);
        send(&[2, 9, 4]);
        assert_eq!(drain(&mut pump, &mut scene, now), [event, Event::HeldItem]);
        assert_eq!(pump.session(&scene).unwrap().readiness(), blocked);
        pump.input(&scene, Input::SelectSlot(2)).unwrap();
        now += Duration::from_millis(50);
        assert!(drain(&mut pump, &mut scene, now).is_empty());
        assert!(peer.sent.take().is_empty());
        assert_eq!(pump.session(&scene).unwrap().selected_slot(), Some(4));
        if blocked == Readiness::Dead {
            send(b"\x0c\x07\0\0\0\0\x01\0\x04flat");
            assert_eq!(drain(&mut pump, &mut scene, now), [Event::Respawn]);
        }
        send(&position);
        assert_eq!(drain(&mut pump, &mut scene, now), [Event::Correction]);
        assert_eq!(peer.sent.take(), ack);
        assert_eq!(pump.session(&scene).unwrap().readiness(), Readiness::Ready);
        let selection = (blocked != Readiness::Dead).then_some(4);
        now += Duration::from_millis(50);
        assert!(drain(&mut pump, &mut scene, now).is_empty());
        assert!(peer.sent.take().is_empty());
        assert_eq!(pump.session(&scene).unwrap().selected_slot(), selection);
    }
}

fn explosion(z_motion: f32) -> Vec<u8> {
    let mut frame = vec![36, 0x27];
    for value in [1_f32, 64., -2., 3.] {
        frame.extend(value.to_be_bytes());
    }
    frame.extend([0, 0, 0, 1, 1, 0xff, 2]); // One affected block at [2, 63, 0], outside known terrain.
    frame.extend([0; 8]);
    frame.extend(z_motion.to_be_bytes());
    frame
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_only_local_nonzero_motion_requires_a_new_server_position() {
    let gpu = Offscreen::rgba8(true).unwrap();
    let mut scene = Scene::new(gpu.device(), FORMAT, 32, [[0; 4]; 256]);
    let mut session = joined(&mut scene);
    let check_neutral = |session: &mut Session, scene: &mut Scene, expected| {
        let mut remote = VELOCITY.to_vec();
        remote[2] = 0x43;
        for (frame, event) in [
            (remote, Event::Unsupported(0x12)),
            (vec![8, 0x12, 0x42, 0, 0, 0, 0, 0, 0], Event::Object),
            (explosion(-0.), Event::Terrain),
        ] {
            assert_eq!(receive(session, scene, &frame), event);
            assert_eq!(session.readiness(), expected);
        }
        assert_eq!(session.view().biome(2, 0), None);
        assert_eq!(session.view().state([2, 63, 0]), None);
    };
    correct(&mut session, &mut scene, [0.5, 64., -2.]);
    check_neutral(&mut session, &mut scene, Readiness::WaitingTerrain);
    for impulse in [VELOCITY.to_vec(), explosion(-0.125)] {
        let pose = session.pose();
        let (mut head, tail) = impulse.split_at(impulse.len() - 1);
        assert_eq!(session.ingest(&mut scene, &mut head), Ok(None));
        assert_eq!(session.readiness(), Readiness::WaitingTerrain);
        assert_eq!(receive(&mut session, &mut scene, tail), Event::Impulse);
        assert_eq!(session.readiness(), Readiness::WaitingCorrection);
        check_neutral(&mut session, &mut scene, Readiness::WaitingCorrection);
        update(&mut session, &mut scene);
        assert_eq!(session.readiness(), Readiness::WaitingCorrection);
        assert_eq!(session.pose(), pose);
        assert_eq!(session.take_reply(&scene), Ok(None));
        correct(&mut session, &mut scene, [1.5, 64., -2.]);
        assert_eq!(session.readiness(), Readiness::WaitingTerrain);
    }
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_impulse_invalidates_relative_coordinates_but_preserves_relative_yaw() {
    let gpu = Offscreen::rgba8(true).unwrap();
    let mut scene = Scene::new(gpu.device(), FORMAT, 32, [[0; 4]; 256]);
    for flags in [1, 2, 4, 7, 8] {
        let mut session = joined(&mut scene);
        let initial = correction([1., 64., 1.], 45., 0);
        assert_eq!(
            receive(&mut session, &mut scene, &initial),
            Event::Correction
        );
        assert!(session.take_reply(&scene).unwrap().is_some());
        assert_eq!(receive(&mut session, &mut scene, VELOCITY), Event::Impulse);
        let feet = [2., 64., -1.];
        let next = correction(feet, -15., flags);
        let result = session.receive(&mut scene, &mut next.as_slice());
        if flags == 8 {
            assert_eq!(result, Ok(Event::Correction));
            let pose = session.pose().unwrap();
            assert_eq!(pose.feet, feet);
            assert_eq!(pose.yaw, 30.);
            assert_eq!(session.readiness(), Readiness::WaitingTerrain);
            assert!(session.take_reply(&scene).unwrap().is_some());
        } else {
            assert_eq!(result, Err(Error::Phase));
            assert_eq!(session.pose(), None);
            assert_eq!(session.take_reply(&scene), Err(Error::Closed));
        }
    }
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_death_overrides_impulses_until_same_or_new_world_respawn() {
    let gpu = Offscreen::rgba8(true).unwrap();
    let mut scene = Scene::new(gpu.device(), FORMAT, 32, [[0; 4]; 256]);
    let mut session = joined(&mut scene);
    for dimension in [0, -1] {
        correct(&mut session, &mut scene, [1., 64.5, -2.]);
        assert_eq!(session.readiness(), Readiness::WaitingTerrain);
        assert_eq!(receive(&mut session, &mut scene, VELOCITY), Event::Impulse);
        assert_eq!(session.readiness(), Readiness::WaitingCorrection);
        assert_eq!(receive(&mut session, &mut scene, DEATH), Event::Vitals);
        assert_eq!(session.readiness(), Readiness::Dead);
        assert_eq!(
            receive(&mut session, &mut scene, &explosion(0.5)),
            Event::Impulse
        );
        assert_eq!(session.readiness(), Readiness::Dead);
        respawn(&mut session, &mut scene, dimension);
        assert_eq!(session.readiness(), Readiness::WaitingPosition);
        correct(&mut session, &mut scene, [1., 64., -2.]);
        assert_eq!(session.readiness(), Readiness::WaitingTerrain);
    }
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_dismount_and_correction_cannot_clear_death_before_respawn() {
    let gpu = Offscreen::rgba8(true).unwrap();
    let mut scene = Scene::new(gpu.device(), FORMAT, 32, [[0; 4]; 256]);
    let mut session = joined(&mut scene);
    correct(&mut session, &mut scene, [1., 64., 1.]);
    let mut attach = [10, 0x1b, 0, 0, 0, 0x42, 0, 0, 0, 7, 0];
    assert_eq!(receive(&mut session, &mut scene, &attach), Event::Riding);
    assert_eq!(receive(&mut session, &mut scene, DEATH), Event::Vitals);
    assert_eq!(session.readiness(), Readiness::Dead);

    attach[6..10].copy_from_slice(&(-1_i32).to_be_bytes());
    assert_eq!(receive(&mut session, &mut scene, &attach), Event::Riding);
    assert_eq!(session.readiness(), Readiness::Dead);
    correct(&mut session, &mut scene, [2., 64., 1.]);
    assert_eq!(session.readiness(), Readiness::Dead);

    respawn(&mut session, &mut scene, 0);
    assert_eq!(session.readiness(), Readiness::WaitingPosition);
    correct(&mut session, &mut scene, [3., 64., 1.]);
    assert_eq!(session.readiness(), Readiness::WaitingTerrain);
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_only_respawn_clears_death_despite_recovery_and_correction() {
    let gpu = Offscreen::rgba8(true).unwrap();
    let mut scene = Scene::new(gpu.device(), FORMAT, 32, [[0; 4]; 256]);
    let mut session = joined(&mut scene);
    assert_eq!(session.readiness(), Readiness::WaitingPosition);
    correct(&mut session, &mut scene, [0.5, 64., -2.]);
    for dimension in [0_i32, -1] {
        assert_eq!(session.readiness(), Readiness::WaitingTerrain);
        assert_eq!(receive(&mut session, &mut scene, DEATH), Event::Vitals);
        assert_eq!(session.readiness(), Readiness::Dead);
        update(&mut session, &mut scene);
        assert_eq!(session.readiness(), Readiness::Dead);
        // A fractional correction is authoritative but cannot reset death.
        correct(&mut session, &mut scene, [1., 64.5, -2.]);
        assert_eq!(session.readiness(), Readiness::Dead);

        respawn(&mut session, &mut scene, dimension);
        assert_eq!(session.readiness(), Readiness::WaitingPosition);
        update(&mut session, &mut scene);
        assert_eq!(session.readiness(), Readiness::WaitingPosition);
        correct(&mut session, &mut scene, [2., 64., -2.]);
        assert_eq!(session.readiness(), Readiness::WaitingTerrain);
    }
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_vitals_replace_atomically_and_death_keeps_the_server_pose() {
    let gpu = Offscreen::rgba8(true).unwrap();
    let mut scene = Scene::new(gpu.device(), FORMAT, 32, [[0; 4]; 256]);
    let mut session = joined(&mut scene);
    update(&mut session, &mut scene);
    correct(&mut session, &mut scene, [0.5, 64., -2.]);
    let pose = session.pose().unwrap();

    for health in [0_f32, -0.5] {
        let mut death = [10, 6, 0, 0, 0, 0, 3, 0x3e, 0x80, 0, 0];
        death[2..6].copy_from_slice(&health.to_be_bytes());
        let (mut head, mut tail) = death.split_at(10);
        assert_eq!(session.ingest(&mut scene, &mut head), Ok(None));
        assert_eq!(session.vitals(), Some(ALIVE));
        assert_eq!(session.receive(&mut scene, &mut tail), Ok(Event::Vitals));
        assert_eq!(
            session.vitals(),
            Some(Vitals {
                health,
                food: 3,
                saturation: 0.25
            })
        );
        assert_eq!(session.pose(), Some(pose));
        assert_eq!(session.readiness(), Readiness::Dead);
        assert_eq!(session.take_reply(&scene), Ok(None));
        update(&mut session, &mut scene);
    }
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_respawn_forgets_vitals_even_when_the_dimension_is_unchanged() {
    let gpu = Offscreen::rgba8(true).unwrap();
    let mut scene = Scene::new(gpu.device(), FORMAT, 32, [[0; 4]; 256]);
    let mut session = joined(&mut scene);
    for dimension in [0_i32, -1] {
        update(&mut session, &mut scene);
        respawn(&mut session, &mut scene, dimension);
        assert_eq!(session.vitals(), None);
    }
    update(&mut session, &mut scene);
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_disconnect_and_invalid_frames_retire_vitals_and_reject_later_updates() {
    let gpu = Offscreen::rgba8(true).unwrap();
    let mut scene = Scene::new(gpu.device(), FORMAT, 32, [[0; 4]; 256]);
    let mut bad_food = HEALTH.to_vec();
    bad_food[6] = 21;
    let bad_motion = explosion(f32::NAN);
    for (last, result) in [
        (b"\x04\x40\x02{}".as_slice(), Ok(Event::Disconnect)),
        (b"\x03\x40\x02{", Err(Error::Wire(WireError::Packet))),
        (bad_food.as_slice(), Err(Error::Wire(WireError::Packet))),
        (&[3, 0x12, 0x42, 1], Err(Error::Wire(WireError::FrameSize))),
        (bad_motion.as_slice(), Err(Error::Wire(WireError::Packet))),
        (&[2, 9, 9], Err(Error::Wire(WireError::Packet))),
        (
            &[6, 0x2f, 0, 0, 45, 255, 255],
            Err(Error::Wire(WireError::Packet)),
        ),
        (&[4, 0x30, 0, 0, 44], Err(Error::Wire(WireError::Packet))),
    ] {
        let mut session = joined(&mut scene);
        update(&mut session, &mut scene);
        receive(&mut session, &mut scene, &window_items());
        receive(&mut session, &mut scene, &[2, 9, 8]);
        let frames = [last, HEALTH].concat();
        let mut input = frames.as_slice();
        assert_eq!(session.receive(&mut scene, &mut input), result);
        assert_eq!(session.vitals(), None);
        assert_eq!(session.selected_slot(), None);
        assert_eq!(session.hotbar(), [None; 9]);
        assert_eq!(session.inventory(), &[Slot::Unknown; 45]);
        assert_eq!(session.receive(&mut scene, &mut input), Err(Error::Closed));
        assert_eq!(input, HEALTH);
    }
}
