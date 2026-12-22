//! Authored protocol 47 play bodies for the offline sample. The tape adds framing.

pub(super) fn join() -> Vec<u8> {
    b"\x01\0\0\0\x42\0\0\x01\x02\x04flat\0".to_vec()
}

pub(super) fn position(feet: [f64; 3], yaw: f32, pitch: f32) -> Vec<u8> {
    let mut body = vec![0x08];
    for coordinate in feet {
        body.extend(coordinate.to_be_bytes());
    }
    body.extend(yaw.to_be_bytes());
    body.extend(pitch.to_be_bytes());
    body.push(0); // Absolute position and angles.
    body
}

pub(super) fn time(day: i64) -> Vec<u8> {
    let mut body = vec![0x03];
    body.extend(0_i64.to_be_bytes()); // The sample has no simulated world age.
    body.extend(day.to_be_bytes());
    body
}

pub(super) fn weather(reason: u8, level: f32) -> Vec<u8> {
    let mut body = vec![0x2b, reason];
    body.extend(level.to_be_bytes());
    body
}

/// One ground-up column. States are already in wire order, x + 16*z + 256*y.
pub(super) fn column(x: i32, z: i32, states: &[u16; 4096]) -> Vec<u8> {
    let mut body = Vec::with_capacity(14 + 12_544);
    body.push(0x21);
    body.extend(x.to_be_bytes());
    body.extend(z.to_be_bytes());
    body.extend([1, 0, 1]); // Full column, only section zero.
    body.extend([0x80, 0x62]); // VarInt for 8192 + 2048 + 2048 + 256 bytes.
    for state in states {
        body.extend(state.to_le_bytes());
    }
    body.extend([0; 2048]); // Block light.
    body.extend([0xff; 2048]); // Sky light, two cells per byte.
    body.extend([1; 256]); // Plains.
    body
}

#[cfg(test)]
mod tests {
    use super::*;
    use kestrel_protocol::{column, pose, time, weather};

    #[test]
    fn sample_bodies_decode_without_a_transport_envelope() {
        let body = join();
        assert_eq!(body[0], 0x01);
        let player = pose::join(&body[1..]).unwrap();
        assert_eq!(
            (player.entity_id, player.game_mode, player.dimension),
            (66, 0, 0)
        );

        let feet = [-1.25, 8.5, 19.75];
        let body = position(feet, -75., 16.);
        assert_eq!(body[0], 0x08);
        let pose = pose::correct(&body[1..], None).unwrap();
        assert_eq!((pose.feet, pose.yaw, pose.pitch), (feet, -75., 16.));

        let body = time(-6000);
        assert_eq!(body[0], 0x03);
        assert_eq!(time::decode(&body[1..]).unwrap().day, -6000);

        let body = weather(8, 0.75);
        assert_eq!(body[0], 0x2b);
        assert_eq!(
            weather::decode(&body[1..]),
            Ok(Some(weather::Weather::Thunder(0.75)))
        );
    }

    #[test]
    fn full_column_preserves_every_state_word_and_both_light_planes() {
        let states = std::array::from_fn(|i| i as u16);
        let body = column(-3, 7, &states);
        assert_eq!(body[0], 0x21);
        let decoded = column::decode(&body[1..], true).unwrap();
        assert_eq!((decoded.x(), decoded.z()), (-3, 7));
        assert_eq!((decoded.kind(), decoded.mask()), (column::Kind::Full, 1));
        assert_eq!(decoded.biomes(), Some(&[1; 256]));
        let section = decoded.section(0).unwrap();
        for (i, state) in states.into_iter().enumerate() {
            let cell = section
                .cell((i % 16) as u8, (i / 256) as u8, (i / 16 % 16) as u8)
                .unwrap();
            assert_eq!(cell.state, state);
            assert_eq!((cell.block_light, cell.sky_light), (0, Some(15)));
        }
    }
}
