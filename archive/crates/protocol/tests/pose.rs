//! Synthetic clientbound protocol 47 fixtures. No login, server or world access.
use kestrel_protocol::pose::{Join, Pose, correct, join, respawn, spawn};

const JOIN: &[u8] = b"\xff\xff\xff\xfe\x0b\xff\x02\xfa\x04flat\x01";
const RESPAWN: &[u8] = b"\0\0\0\x01\x03\x02\x07default";

fn correction(feet: [f64; 3], yaw: f32, pitch: f32, flags: u8) -> Vec<u8> {
    let mut packet = Vec::new();
    for value in feet {
        packet.extend(value.to_be_bytes());
    }
    packet.extend(yaw.to_be_bytes());
    packet.extend(pitch.to_be_bytes());
    packet.push(flags);
    packet
}

#[test]
fn stock_join_and_respawn_have_distinct_field_widths_and_flags() {
    assert_eq!(
        join(JOIN).unwrap(),
        Join {
            entity_id: -2,
            dimension: -1,
            game_mode: 3,
            hardcore: true,
            difficulty: 2,
            max_players: 250,
            reduced_debug: true,
        }
    );
    assert_eq!(respawn(RESPAWN).unwrap(), 1);
    for dimension in [-1i32, 0, 1] {
        for mode in 0..=3 {
            let mut first = JOIN.to_vec();
            first[4] = mode;
            first[5] = dimension as u8;
            *first.last_mut().unwrap() = 0;
            let meta = join(&first).unwrap();
            assert_eq!((meta.dimension, meta.game_mode), (dimension, mode));
            assert!(!meta.hardcore && !meta.reduced_debug);
            let mut next = RESPAWN.to_vec();
            next[..4].copy_from_slice(&dimension.to_be_bytes());
            next[5] = mode;
            assert_eq!(respawn(&next).unwrap(), dimension);
        }
    }
}

#[test]
fn control_fields_and_level_label_are_bounded() {
    for (index, value) in [
        (4, 4),
        (4, 12),
        (4, 0x80),
        (5, 254),
        (5, 2),
        (6, 4),
        (8, 0),
        (8, 5),
        (9, 0xff),
        (13, 2),
    ] {
        let mut packet = JOIN.to_vec();
        packet[index] = value;
        assert!(join(&packet).is_err(), "{index} = {value}");
    }
    for (index, value) in [(0, 1), (3, 2), (4, 4), (5, 8), (6, 0), (7, 0xff)] {
        let mut packet = RESPAWN.to_vec();
        packet[index] = value;
        assert!(respawn(&packet).is_err(), "{index} = {value}");
    }
    for n in [8, 9] {
        let text = "🔸".repeat(n);
        let packet = [&RESPAWN[..6], &[text.len() as u8], text.as_bytes()].concat();
        assert_eq!(respawn(&packet).is_ok(), n == 8);
    }
    for length in [
        &[65][..],
        &[255, 255, 255, 255, 15],
        &[128, 128, 128, 128, 128, 0],
    ] {
        assert!(respawn(&[&RESPAWN[..6], length].concat()).is_err());
    }
}

#[test]
fn packed_spawn_uses_legacy_xyz_order_and_sign_extension() {
    for (word, expected) in [
        (0xff87_7003_4c01_e240_u64, [-123456, 211, 123456]),
        (0x0000_1ec3_ffff_ff91, [123, 255, -111]),
        (0x8000_0020_0200_0000, [-33554432, -2048, -33554432]),
        (0x7fff_ffdf_fdff_ffff, [33554431, 2047, 33554431]),
        (u64::MAX, [-1; 3]),
        (0, [0; 3]),
    ] {
        assert_eq!(spawn(&word.to_be_bytes()).unwrap(), expected);
    }
}

#[test]
fn every_relative_field_requires_a_base_and_resolves_independently() {
    let base = Pose {
        feet: [100., -33., -1000.],
        yaw: 735.,
        pitch: -25.,
    };
    for flags in 0..=31 {
        let packet = correction([1.25, 65.5, -2.5], -450., 5., flags);
        assert_eq!(correct(&packet, None).is_ok(), flags == 0);
        assert_eq!(
            correct(&packet, Some(base)).unwrap(),
            Pose {
                feet: [
                    if flags & 1 == 0 { 1.25 } else { 101.25 },
                    if flags & 2 == 0 { 65.5 } else { 32.5 },
                    if flags & 4 == 0 { -2.5 } else { -1002.5 },
                ],
                yaw: if flags & 8 == 0 { -450. } else { 285. },
                pitch: if flags & 16 == 0 { 5. } else { -20. },
            }
        );
    }
    for flags in 32..=255 {
        assert!(correct(&correction([0.; 3], 0., 0., flags), Some(base)).is_err());
    }
}

#[test]
fn non_finite_values_and_resolved_overflow_are_rejected() {
    let origin = Pose {
        feet: [32_000_000., -32_000_000., 32_000_000.],
        yaw: f32::MAX,
        pitch: 90.,
    };
    for value in [
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NAN,
        32_000_000.1,
        -32_000_000.1,
    ] {
        for i in 0..3 {
            let mut coordinates = [0.; 3];
            coordinates[i] = value;
            assert!(correct(&correction(coordinates, 0., 0., 0), None).is_err());
        }
    }
    for value in [f32::INFINITY, f32::NEG_INFINITY, f32::NAN] {
        assert!(correct(&correction([0.; 3], value, 0., 0), None).is_err());
        assert!(correct(&correction([0.; 3], 0., value, 0), None).is_err());
    }
    assert!(correct(&correction([0.; 3], f32::MAX, 0., 8), Some(origin)).is_err());
    assert!(correct(&correction([0.; 3], 0., 0.5, 16), Some(origin)).is_err());
    assert!(correct(&correction([0.; 3], 0., -90.1, 0), None).is_err());
    assert!(correct(&correction([0.1, 0., 0.], 0., 0., 1), Some(origin)).is_err());
    // The absolute limits apply after adding relative offsets.
    let packet = correction([-64_000_000., 0., 0.], -1080., -180., 17);
    let pose = correct(&packet, Some(origin)).unwrap();
    assert_eq!(pose.feet, [-32_000_000., 0., 0.]);
    assert_eq!((pose.yaw, pose.pitch), (-1080., -90.));
}

#[test]
fn every_prefix_and_trailing_data_fail() {
    fn check(bytes: &[u8], valid: impl Fn(&[u8]) -> bool) {
        assert!(valid(bytes));
        for end in 0..bytes.len() {
            assert!(
                !valid(&bytes[..end]),
                "accepted {end} of {} bytes",
                bytes.len()
            );
        }
        assert!(!valid(&[bytes, &[0]].concat()));
    }
    check(JOIN, |p| join(p).is_ok());
    check(RESPAWN, |p| respawn(p).is_ok());
    check(&[0; 8], |p| spawn(p).is_ok());
    check(&correction([0.; 3], 0., 0., 0), |p| {
        correct(p, None).is_ok()
    });
}
