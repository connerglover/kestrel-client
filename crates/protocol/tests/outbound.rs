use kestrel_protocol::{Error, outbound::Outbound, pose::Pose};

#[test]
fn keep_alive_echoes_signed_varint() {
    for (id, bytes) in [
        (0, [0x00, 0].as_slice()),
        (300, &[0x00, 0xac, 0x02]),
        (-1, &[0x00, 0xff, 0xff, 0xff, 0xff, 0x0f]),
        (i32::MIN, &[0x00, 0x80, 0x80, 0x80, 0x80, 0x08]),
    ] {
        assert_eq!(Outbound::KeepAlive(id).body().unwrap(), bytes);
    }
}

#[test]
fn movement_bodies_follow_protocol_47() {
    let feet = [1.0, 64.0, -2.0];
    let coordinates = [
        0x3f, 0xf0, 0, 0, 0, 0, 0, 0, 0x40, 0x50, 0, 0, 0, 0, 0, 0, 0xc0, 0, 0, 0, 0, 0, 0, 0,
    ];
    let look = [0x43, 0xb4, 0, 0, 0xc2, 0xb4, 0, 0];
    assert_eq!(Outbound::Ground(false).body().unwrap(), [0x03, 0]);
    assert_eq!(Outbound::Ground(true).body().unwrap(), [0x03, 1]);
    assert_eq!(
        Outbound::Position {
            feet,
            on_ground: true
        }
        .body()
        .unwrap(),
        [&[0x04], coordinates.as_slice(), &[1]].concat(),
    );
    assert_eq!(
        Outbound::Look {
            yaw: 360.0,
            pitch: -90.0,
            on_ground: false
        }
        .body()
        .unwrap(),
        [&[0x05], look.as_slice(), &[0]].concat(),
    );
    assert_eq!(
        Outbound::PositionLook {
            pose: Pose {
                feet,
                yaw: 360.0,
                pitch: -90.0
            },
            on_ground: true,
        }
        .body()
        .unwrap(),
        [&[0x06], coordinates.as_slice(), look.as_slice(), &[1]].concat(),
    );
}

#[test]
fn invalid_coordinates_and_angles_fail_closed() {
    for coordinate in [f64::NAN, f64::INFINITY, -32_000_001.0, 32_000_001.0] {
        for axis in 0..3 {
            let mut feet = [0.0; 3];
            feet[axis] = coordinate;
            assert!(matches!(
                Outbound::Position {
                    feet,
                    on_ground: false
                }
                .body(),
                Err(Error::Packet)
            ));
        }
    }

    for (yaw, pitch) in [
        (f32::NAN, 0.0),
        (f32::INFINITY, 0.0),
        (0.0, f32::NAN),
        (0.0, -90.1),
        (0.0, 90.1),
    ] {
        assert!(matches!(
            Outbound::Look {
                yaw,
                pitch,
                on_ground: false
            }
            .body(),
            Err(Error::Packet)
        ));
        assert!(matches!(
            Outbound::PositionLook {
                pose: Pose {
                    feet: [0.0; 3],
                    yaw,
                    pitch
                },
                on_ground: false,
            }
            .body(),
            Err(Error::Packet)
        ));
    }
}

#[test]
fn exact_position_and_pitch_limits_are_allowed() {
    let packet = Outbound::PositionLook {
        pose: Pose {
            feet: [-32_000_000.0, 32_000_000.0, 0.0],
            yaw: -720.0,
            pitch: 90.0,
        },
        on_ground: false,
    };
    assert_eq!(packet.body().unwrap().len(), 34);
}
