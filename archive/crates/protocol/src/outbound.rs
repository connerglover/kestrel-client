//! Trusted serverbound play packet bodies for protocol 47.
//! Layout and IDs follow the serverbound section of the
//! [public 1.8 schema](https://raw.githubusercontent.com/PrismarineJS/minecraft-data/master/data/pc/1.8/protocol.json).

use crate::{Error, Result, pose::Pose, put};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Outbound {
    KeepAlive(i32),
    /// One target chosen by the trusted host. The server resolves the hit.
    /// [1.8 Use Entity](https://github.com/PrismarineJS/minecraft-data/blob/master/data/pc/1.8/proto.yml#L872-L883).
    Attack(i32),
    Ground(bool),
    Position {
        feet: [f64; 3],
        on_ground: bool,
    },
    Look {
        yaw: f32,
        pitch: f32,
        on_ground: bool,
    },
    PositionLook {
        pose: Pose,
        on_ground: bool,
    },
    /// Stop using the held item via [1.8 Player Digging](https://github.com/PrismarineJS/minecraft-data/blob/master/data/pc/1.8/proto.yml#L902-L905).
    /// [Status 5](https://c4k3.github.io/wiki.vg/Protocol.html#Player_Digging)
    /// uses the origin and bottom face. Verify these sentinels against the local reference.
    ReleaseItem,
    /// Zero-based hotbar slot (0–8), sent as a signed short.
    HeldItem(u8),
    /// [1.8 Arm Animation](https://github.com/PrismarineJS/minecraft-data/blob/master/data/pc/1.8/proto.yml#L915-L916) has no hand field.
    Swing,
    /// Start or stop sneaking for the local player ID from Join Game.
    /// [1.8 Entity Action](https://github.com/PrismarineJS/minecraft-data/blob/master/data/pc/1.8/proto.yml#L917-L927).
    Sneak {
        entity_id: i32,
        held: bool,
    },
    /// Stage 2a uses a fixed locale and view distance for repeatable local trials.
    /// Chat, chat colors and outer skin layers are disabled to match the current client.
    /// [Protocol 47 settings layout and ID](https://github.com/PrismarineJS/minecraft-data/blob/master/data/pc/1.8/proto.yml#L964-L1006).
    ClientSettings,
    /// Only on an explicit player request. The server decides whether to respawn.
    /// [1.8 client_command, perform_respawn](https://github.com/PrismarineJS/minecraft-data/blob/master/data/pc/1.8/proto.yml#L970-L1007).
    RequestRespawn,
}

impl Outbound {
    /// Includes the VarInt packet ID. The session applies compression and framing.
    pub fn body(&self) -> Result<Vec<u8>> {
        let mut body = Vec::with_capacity(34);
        match *self {
            Self::KeepAlive(id) => {
                put(&mut body, 0x00);
                put(&mut body, id);
            }
            Self::Attack(target) => {
                put(&mut body, 0x02);
                put(&mut body, target);
                put(&mut body, 1); // Attack has no interaction coordinates.
            }
            Self::Ground(on_ground) => {
                put(&mut body, 0x03);
                body.push(u8::from(on_ground));
            }
            Self::Position { feet, on_ground } => {
                put(&mut body, 0x04);
                put_feet(&mut body, feet)?;
                body.push(u8::from(on_ground));
            }
            Self::Look {
                yaw,
                pitch,
                on_ground,
            } => {
                put(&mut body, 0x05);
                put_look(&mut body, yaw, pitch)?;
                body.push(u8::from(on_ground));
            }
            Self::PositionLook { pose, on_ground } => {
                put(&mut body, 0x06);
                put_feet(&mut body, pose.feet)?;
                put_look(&mut body, pose.yaw, pose.pitch)?;
                body.push(u8::from(on_ground));
            }
            Self::ReleaseItem => {
                put(&mut body, 0x07);
                put(&mut body, 5);
                body.extend_from_slice(&0_u64.to_be_bytes()); // Packed origin.
                body.push(0); // Bottom face.
            }
            Self::HeldItem(slot) => {
                if slot > 8 {
                    return Err(Error::Packet);
                }
                put(&mut body, 0x09);
                body.extend_from_slice(&i16::from(slot).to_be_bytes());
            }
            Self::Swing => put(&mut body, 0x0a),
            Self::Sneak { entity_id, held } => {
                put(&mut body, 0x0b);
                put(&mut body, entity_id);
                put(&mut body, i32::from(!held)); // Start = 0, stop = 1.
                put(&mut body, 0); // No horse jump boost.
            }
            Self::ClientSettings => {
                let locale = b"en_US";
                put(&mut body, 0x15);
                put(&mut body, locale.len() as i32);
                body.extend_from_slice(locale);
                // Six chunks, hidden chat, no colors, no outer skin layers.
                body.extend_from_slice(&[6, 2, 0, 0]);
            }
            Self::RequestRespawn => {
                put(&mut body, 0x16);
                put(&mut body, 0);
            }
        }
        Ok(body)
    }
}

fn put_feet(body: &mut Vec<u8>, feet: [f64; 3]) -> Result<()> {
    // Match the local bound accepted for server corrections on every axis.
    for coordinate in feet {
        if !(-32_000_000.0..=32_000_000.0).contains(&coordinate) {
            return Err(Error::Packet);
        }
        body.extend_from_slice(&coordinate.to_be_bytes());
    }
    Ok(())
}

fn put_look(body: &mut Vec<u8>, yaw: f32, pitch: f32) -> Result<()> {
    if !yaw.is_finite() || !(-90.0..=90.0).contains(&pitch) {
        return Err(Error::Packet);
    }
    body.extend_from_slice(&yaw.to_be_bytes());
    body.extend_from_slice(&pitch.to_be_bytes());
    Ok(())
}

#[test]
fn swing_has_no_payload_and_attack_uses_a_signed_varint_target() {
    use crate::framing::Framing;

    let plain = Framing::default();
    assert_eq!(plain.encode(&Outbound::Swing).unwrap(), [1, 0x0a]);
    assert_eq!(
        plain.encode(&Outbound::Attack(127)).unwrap(),
        [3, 0x02, 127, 1]
    );
    assert_eq!(
        plain.encode(&Outbound::Attack(128)).unwrap(),
        [4, 0x02, 0x80, 1, 1]
    );
    assert_eq!(
        plain.encode(&Outbound::Attack(-1)).unwrap(),
        [7, 0x02, 0xff, 0xff, 0xff, 0xff, 0x0f, 1]
    );
}

#[test]
fn swing_and_attack_keep_separate_frames_under_compression() {
    use crate::framing::Framing;

    for threshold in [1, 4] {
        let framing = Framing::negotiated(&[threshold]).unwrap();
        let mut wire = framing.encode(&Outbound::Swing).unwrap();
        assert_eq!(wire[1], u8::from(threshold == 1));
        let attack = framing.encode(&Outbound::Attack(300)).unwrap();
        assert_eq!(attack[1], 4);
        wire.extend(attack);

        let mut input = wire.as_slice();
        let swing = framing.read(&mut input).unwrap();
        assert_eq!(swing.id(), 0x0a);
        assert!(swing.payload().is_empty());
        let hit = framing.read(&mut input).unwrap();
        assert_eq!(hit.id(), 0x02);
        assert_eq!(hit.payload(), [0xac, 0x02, 1]);
        assert!(input.is_empty());
    }
}

#[test]
fn release_item_has_a_fixed_status_origin_and_face() {
    use crate::framing::Framing;

    let request = Outbound::ReleaseItem;
    assert_eq!(
        Framing::default().encode(&request).unwrap(),
        [11, 0x07, 5, 0, 0, 0, 0, 0, 0, 0, 0, 0]
    );
    let below = Framing::negotiated(&[12]).unwrap();
    assert_eq!(
        below.encode(&request).unwrap(),
        [12, 0, 0x07, 5, 0, 0, 0, 0, 0, 0, 0, 0, 0]
    );
    let at_threshold = Framing::negotiated(&[11]).unwrap();
    let wire = at_threshold.encode(&request).unwrap();
    assert_eq!(wire[1], 11);
    let mut input = wire.as_slice();
    let packet = at_threshold.read(&mut input).unwrap();
    assert_eq!(packet.id(), 0x07);
    assert_eq!(packet.payload(), [5, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
    assert!(input.is_empty());
}

#[test]
fn held_item_accepts_only_the_nine_hotbar_slots() {
    use crate::framing::Framing;

    let plain = Framing::default();
    let below = Framing::negotiated(&[4]).unwrap();
    let at_threshold = Framing::negotiated(&[3]).unwrap();
    for slot in 0..=u8::MAX {
        let request = Outbound::HeldItem(slot);
        if slot > 8 {
            assert!(matches!(request.body(), Err(Error::Packet)));
            for framing in [&plain, &below, &at_threshold] {
                assert!(matches!(framing.encode(&request), Err(Error::Packet)));
            }
            continue;
        }

        assert_eq!(request.body().unwrap(), [0x09, 0, slot]);
        assert_eq!(plain.encode(&request).unwrap(), [3, 0x09, 0, slot]);
        assert_eq!(below.encode(&request).unwrap(), [4, 0, 0x09, 0, slot]);

        let wire = at_threshold.encode(&request).unwrap();
        assert_eq!(wire[1], 3);
        let mut input = wire.as_slice();
        let packet = at_threshold.read(&mut input).unwrap();
        assert_eq!(packet.id(), 0x09);
        assert_eq!(packet.payload(), [0, slot]);
        assert!(input.is_empty());
    }
}

#[test]
fn sneak_press_and_release_use_the_local_entity_id_and_zero_boost() {
    use crate::framing::Framing;

    for (held, action) in [(true, 0), (false, 1)] {
        let request = Outbound::Sneak {
            entity_id: 300,
            held,
        };
        assert_eq!(request.body().unwrap(), [0x0b, 0xac, 0x02, action, 0]);
        assert_eq!(
            Framing::default().encode(&request).unwrap(),
            [5, 0x0b, 0xac, 0x02, action, 0]
        );
    }
}

#[test]
fn sneak_preserves_signed_varint_entity_ids() {
    let request = Outbound::Sneak {
        entity_id: -1,
        held: true,
    };
    assert_eq!(
        request.body().unwrap(),
        [0x0b, 0xff, 0xff, 0xff, 0xff, 0x0f, 0, 0]
    );
}

#[test]
fn client_settings_match_the_fixed_stage_2a_profile() {
    use crate::framing::Framing;

    let request = Outbound::ClientSettings;
    assert_eq!(
        request.body().unwrap().as_slice(),
        b"\x15\x05en_US\x06\x02\x00\x00"
    );
    assert_eq!(
        Framing::default().encode(&request).unwrap().as_slice(),
        b"\x0b\x15\x05en_US\x06\x02\x00\x00"
    );
}

#[test]
fn respawn_request_uses_client_status_and_action_zero() {
    use crate::framing::Framing;

    let request = Outbound::RequestRespawn;
    assert_eq!(request.body().unwrap(), [0x16, 0]);
    assert_eq!(Framing::default().encode(&request).unwrap(), [2, 0x16, 0]);
    let below = Framing::negotiated(&[3]).unwrap();
    assert_eq!(below.encode(&request).unwrap(), [3, 0, 0x16, 0]);

    let at_threshold = Framing::negotiated(&[2]).unwrap();
    let wire = at_threshold.encode(&request).unwrap();
    assert_eq!(wire[1], 2);
    let mut input = wire.as_slice();
    let packet = at_threshold.read(&mut input).unwrap();
    assert_eq!(packet.id(), 0x16);
    assert_eq!(packet.payload(), [0]);
    assert!(input.is_empty());
}
