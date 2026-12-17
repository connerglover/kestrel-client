//! Original byte fixtures for clientbound 0x21. No reference session involved.
use kestrel_protocol::column::{Cell, Kind, decode};

fn packet(full: bool, mask: u16, data: &[u8]) -> Vec<u8> {
    let mut bytes = Vec::from((-174_i32).to_be_bytes());
    bytes.extend(0x0102_i32.to_be_bytes());
    bytes.push(full as u8);
    bytes.extend(mask.to_be_bytes());
    let mut len = data.len();
    while len >= 128 {
        bytes.push((len % 128) as u8 | 0x80);
        len /= 128;
    }
    bytes.push(len as u8);
    bytes.extend(data);
    bytes
}

#[test]
fn sparse_full_column_uses_distinct_planes_and_preserves_metadata() {
    let mut body = vec![0; 2 * 12288 + 256];
    // Second section at local x=2..3, y=4, z=6. Index 1122.
    body[8192 + 2244..8192 + 2248].copy_from_slice(&[0xab, 0x12, 0xcd, 0xfe]);
    body[16384 + 2048 + 561] = 0xf0;
    body[20480 + 2048 + 561] = 0x7a;
    body[24576 + 247] = 53;
    let bytes = packet(true, 0x8002, &body);
    let col = decode(&bytes, true).unwrap();
    assert_eq!(
        (col.x(), col.z(), col.kind(), col.mask()),
        (-174, 258, Kind::Full, 0x8002)
    );
    assert!(col.section(0).is_none());
    assert!(col.section(2).is_none());
    assert!(col.section(16).is_none());
    assert!(col.section(255).is_none());
    assert_eq!(col.section(1).unwrap().cell(2, 4, 6).unwrap().state, 0);
    let s = col.section(15).unwrap();
    assert_eq!(
        s.cell(2, 4, 6),
        Some(Cell {
            state: 0x12ab,
            block_light: 0,
            sky_light: Some(10)
        })
    );
    assert_eq!(
        s.cell(3, 4, 6),
        Some(Cell {
            state: 0xfecd,
            block_light: 15,
            sky_light: Some(7)
        })
    );
    assert_eq!(s.cell(16, 0, 0), None);
    assert_eq!(s.cell(0, 16, 0), None);
    assert_eq!(s.cell(0, 0, 16), None);
    assert_eq!(col.biomes().unwrap()[247], 53);
    assert!(decode(&bytes, false).is_err());
}

#[test]
fn partial_no_sky_has_no_biome_trailer() {
    let mut body = vec![0; 10240];
    body[8190..8192].copy_from_slice(&[1, 2]);
    body[10239] = 0x3c;
    let bytes = packet(false, 0x400, &body);
    let col = decode(&bytes, false).unwrap();
    assert_eq!(col.kind(), Kind::Partial);
    assert!(col.biomes().is_none());
    assert_eq!(
        col.section(10).unwrap().cell(15, 15, 15),
        Some(Cell {
            state: 513,
            block_light: 3,
            sky_light: None
        })
    );
    assert!(decode(&bytes, true).is_err());
    body.extend([0; 256]);
    assert!(decode(&packet(false, 0x400, &body), false).is_err());
    assert!(decode(&packet(true, 0x400, &body), false).is_ok());
}

#[test]
fn zero_mask_distinguishes_unload_from_empty_delta() {
    for sky in [false, true] {
        for body in [&[][..], &[42; 256]] {
            let bytes = packet(true, 0, body);
            let col = decode(&bytes, sky).unwrap();
            assert_eq!(col.kind(), Kind::Unload);
            assert!(col.biomes().is_none());
            assert!(col.section(0).is_none());
        }
        assert_eq!(
            decode(&packet(false, 0, &[]), sky).unwrap().kind(),
            Kind::Partial
        );
        assert!(decode(&packet(false, 0, &[0; 256]), sky).is_err());
        assert!(decode(&packet(true, 0, &[0; 255]), sky).is_err());
    }
}

#[test]
fn maximum_column_and_extreme_signed_coordinates() {
    let mut bytes = packet(true, u16::MAX, &vec![255; 196864]);
    bytes[..4].copy_from_slice(&i32::MIN.to_be_bytes());
    bytes[4..8].copy_from_slice(&i32::MAX.to_be_bytes());
    let col = decode(&bytes, true).unwrap();
    assert_eq!((col.x(), col.z()), (i32::MIN, i32::MAX));
    for y in 0..16 {
        let cell = col.section(y).unwrap().cell(15, 15, 15).unwrap();
        assert_eq!(
            cell,
            Cell {
                state: 65535,
                block_light: 15,
                sky_light: Some(15)
            }
        );
    }
    assert_eq!(col.biomes().unwrap()[255], 255);
}

#[test]
fn invalid_headers_lengths_and_trailing_data_are_rejected() {
    let mut bytes = packet(true, 1, &vec![0; 12544]);
    for len in 0..bytes.len() {
        assert!(decode(&bytes[..len], true).is_err());
    }
    bytes.push(0);
    assert!(decode(&bytes, true).is_err());
    bytes.pop();
    bytes[8] = 2;
    assert!(decode(&bytes, true).is_err());
    bytes[8] = 1;
    bytes[11] += 1;
    assert!(decode(&bytes, true).is_err());
    bytes.push(0); // A plausible length still disagrees with the mask.
    assert!(decode(&bytes, true).is_err());
    bytes.truncate(11);
    bytes.extend([0xff, 0xff, 0xff, 0xff, 0x0f]);
    assert!(decode(&bytes, true).is_err());
    bytes[15] = 0x10;
    assert!(decode(&bytes, true).is_err());
}
