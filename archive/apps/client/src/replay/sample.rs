//! An authored, offline camera pass around a lighthouse at dusk.
mod packets;
mod tower;
mod trees;

use std::collections::BTreeMap;

type Columns = BTreeMap<(i32, i32), Box<[u16; 4096]>>;

fn coast() -> Columns {
    let mut columns = Columns::new();
    let mut set = |x: i32, y: i32, z: i32, state| {
        let section = columns
            .entry((x.div_euclid(16), z.div_euclid(16)))
            .or_insert_with(|| Box::new([0; 4096]));
        section[(x.rem_euclid(16) + 16 * z.rem_euclid(16) + 256 * y) as usize] = state;
    };
    for z in -80i32..32 {
        for x in -80i32..80 {
            if x * x + z * z > 80 * 80 {
                continue;
            }
            let radius = x * x + z * z + x * z / 3;
            let ripple = (x * 37 + z * 13 + x * z).rem_euclid(23);
            let edge = radius + ripple;
            let sea = (35 << 4) | if edge < 220 { 3 } else { 9 };
            set(x, 0, z, sea);
            if edge < 152 {
                set(
                    x,
                    1,
                    z,
                    if edge < 100 || x < -5 {
                        1 << 4
                    } else {
                        12 << 4
                    },
                );
                if edge < 113 {
                    let path = z > 2 && (x - (z - 3) / 2).abs() <= 1;
                    set(x, 2, z, if path { 13 << 4 } else { 2 << 4 });
                }
            } else if radius > 800 {
                // Leave open channels between the distant headlands.
                let ridge = [
                    (x + 52).abs() + (z + 17).abs() / 2,
                    (x - 9).abs() / 2 + (z + 52).abs(),
                    (x - 50).abs() + (z + 22).abs() / 2,
                ]
                .into_iter()
                .min()
                .unwrap();
                let height = 15 - ridge - ripple / 10;
                for y in 1..=height {
                    set(
                        x,
                        y,
                        z,
                        if y > 10 {
                            80 << 4
                        } else if y == height && y < 5 {
                            2 << 4
                        } else {
                            1 << 4
                        },
                    );
                }
            }
        }
    }
    for z in 9..=14 {
        for x in 2..=4 {
            set(x, 2, z, 5 << 4);
            if x != 3 && (z == 11 || z == 14) {
                for y in 1..=3 {
                    set(x, y, z, 17 << 4);
                }
            }
        }
    }
    for (x, z, height) in [
        (-7, 2, 8),
        (-7, 5, 5),
        (-4, -5, 10),
        (5, -6, 9),
        (8, -2, 7),
        (7, 2, 5),
    ] {
        trees::pine(&mut set, x, 3, z, height);
    }
    tower::draw(set);
    columns
}

pub(super) fn recording() -> Vec<u8> {
    let mut bytes = b"KSTRPL01".to_vec();
    let mut push = |ms: u32, body: Vec<u8>| {
        bytes.extend(ms.to_be_bytes());
        bytes.extend((body.len() as u32).to_be_bytes());
        bytes.extend(body);
    };
    push(0, packets::join());
    push(0, packets::weather(7, 0.));
    for ((cx, cz), states) in coast() {
        let mut body = packets::column(cx, cz, &states);
        // Two 4-bit block-light samples per byte after the state plane.
        for i in 0..4096 {
            let (x, y, z) = (cx * 16 + i % 16, i / 256, cz * 16 + i / 16 % 16);
            let distance = (y - 12).abs() + x.abs() + z.abs();
            let porch = (y - 6).abs() + x.abs() + (z - 4).abs();
            let light = (19 - 2 * distance).max(14 - 2 * porch).clamp(0, 15);
            body[14 + 8192 + i as usize / 2] |= (light as u8) << (4 * (i % 2));
        }
        push(0, body);
    }
    for frame in 0..=960 {
        let ms = frame * 1000 / 60;
        let t = f64::from(frame) / 960.;
        let ease = t * t * (3. - 2. * t);
        let angle = 0.65 - 1.08 * ease;
        let feet = [0.5 + 32. * angle.sin(), 13., 0.5 + 32. * angle.cos()];
        push(ms, packets::time(-6000 - (12000. * ease) as i64));
        push(
            ms,
            packets::position(feet, 180. - angle.to_degrees() as f32, 14.6),
        );
    }
    bytes
}
