use kestrel_protocol::{Error, actor};

const PLAYER: &[u8] = &[
    0xac, 2, // Entity ID 300
    1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, // UUID
    0xff, 0xff, 0xff, 0xe0, // X = -32
    0, 0, 8, 0, // Y = 2048
    0, 0, 0, 32, // Z = 32
    205, 19, // Yaw and pitch
    1, 20, // Current item
    0, 32, 127, // Flags and terminator
];

const MOB: &[u8] = &[
    42, 54, // Entity ID and kind
    0, 0, 0, 64, // X = 64
    0, 0, 8, 0, // Y = 2048
    0xff, 0xff, 0xff, 0xf8, // Z = -8
    3, 129, 80, // Yaw, pitch and head yaw
    0xff, 0xfe, 0, 0, 1, 44,  // Velocity
    127, // Empty metadata
];

#[test]
fn spawn_decodes_fixed_point_coordinates_and_wire_angles() {
    let player = actor::spawn(0x0c, PLAYER).unwrap();
    assert_eq!(player.object.id, 300);
    assert_eq!(player.object.kind, 0);
    assert_eq!(player.object.position, [-32, 2048, 32]);
    assert_eq!((player.object.yaw, player.object.pitch), (205, 19));
    assert_eq!(player.object.velocity, None);
    assert_eq!(player.flags, 32);
    assert_eq!(player.head_yaw, 205);

    let mob = actor::spawn(0x0f, MOB).unwrap();
    assert_eq!(mob.object.id, 42);
    assert_eq!(mob.object.kind, 54);
    assert_eq!(mob.object.position, [64, 2048, -8]);
    assert_eq!((mob.object.yaw, mob.object.pitch), (3, 129));
    assert_eq!(mob.object.velocity, Some([-2, 0, 300]));
    assert_eq!(mob.flags, 0);
    assert_eq!(mob.head_yaw, 80);
}

#[test]
fn spawn_rejects_truncation_trailing_data_and_invalid_coordinates() {
    for (packet_id, payload) in [(0x0c, PLAYER), (0x0f, MOB)] {
        for end in 0..payload.len() {
            assert!(actor::spawn(packet_id, &payload[..end]).is_err());
        }
        let mut trailing = payload.to_vec();
        trailing.push(0);
        assert!(actor::spawn(packet_id, &trailing).is_err());
    }

    let mut outside = MOB.to_vec();
    outside[2..6].copy_from_slice(&i32::MAX.to_be_bytes());
    assert_eq!(actor::spawn(0x0f, &outside), Err(Error::Packet));
    assert_eq!(actor::spawn(0x0e, MOB), Err(Error::Packet));
}

#[test]
fn metadata_update_distinguishes_absent_flags_from_zero() {
    assert_eq!(
        actor::update(&[0xac, 2, 0, 0, 127]).unwrap(),
        (300, Some(0))
    );
    assert_eq!(actor::update(&[0xac, 2, 1, 5, 127]).unwrap(), (300, None));
    for malformed in [&[42][..], &[42, 0], &[42, 127, 0]] {
        assert!(actor::update(malformed).is_err());
    }
}

#[test]
fn head_look_requires_an_exact_payload() {
    assert_eq!(actor::head(&[0xac, 2, 255]).unwrap(), (300, 255));
    assert!(actor::head(&[0xac]).is_err());
    assert!(actor::head(&[42]).is_err());
    assert!(actor::head(&[42, 90, 1]).is_err());
}
