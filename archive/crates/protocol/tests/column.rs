//! Original byte fixtures for clientbound 0x21 and 0x26. No reference session involved.
use kestrel_protocol::column::{Cell, Kind, decode, decode_bulk};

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

fn header(out: &mut Vec<u8>, x: i32, z: i32, mask: u16) {
    out.extend(x.to_be_bytes());
    out.extend(z.to_be_bytes());
    out.extend(mask.to_be_bytes());
}

#[test]
fn bulk_preserves_wire_order_and_biome_only_columns() {
    let mut bytes = vec![1, 3];
    header(&mut bytes, 7, -5, 0x8001);
    header(&mut bytes, -18, -5, 0);
    header(&mut bytes, 7, 9, 0x10);
    for value in [0x11, 0x22] {
        bytes.extend([value; 8192]);
    }
    // Both state arrays precede block light and sky light, per column.
    for light in [0xf1, 0xe2, 0xd3, 0xc4] {
        bytes.extend([light; 2048]);
    }
    bytes.extend([17; 256]);
    bytes.extend([29; 256]);
    bytes.extend([0x33; 8192]);
    bytes.extend([0xb5; 2048]);
    bytes.extend([0xa6; 2048]);
    bytes.extend([41; 256]);

    let columns = decode_bulk(&bytes, true).unwrap();
    assert_eq!(columns.len(), 3);
    for (column, (x, z, mask, biome)) in
        columns
            .iter()
            .zip([(7, -5, 0x8001, 17), (-18, -5, 0, 29), (7, 9, 0x10, 41)])
    {
        assert_eq!(column.kind(), Kind::Full);
        assert_eq!((column.x(), column.z(), column.mask()), (x, z, mask));
        assert_eq!(column.biomes().unwrap(), &[biome; 256]);
    }
    assert!(columns[1].section(0).is_none());
    for (i, y, state, block, sky) in [
        (0, 0, 0x1111, 1, 3),
        (0, 15, 0x2222, 2, 4),
        (2, 4, 0x3333, 5, 6),
    ] {
        assert_eq!(
            columns[i].section(y).unwrap().cell(0, 0, 0),
            Some(Cell {
                state,
                block_light: block,
                sky_light: Some(sky)
            })
        );
    }
    assert!(decode_bulk(&bytes, false).is_err());
}

#[test]
fn bulk_requires_every_body_and_an_exact_final_boundary() {
    let mut bytes = vec![0, 2];
    header(&mut bytes, i32::MIN, i32::MAX, 0);
    header(&mut bytes, i32::MAX, i32::MIN, 2);
    bytes.extend([88; 256]);
    bytes.extend([1; 8192]);
    bytes.extend([0x87; 2048]);
    bytes.extend([99; 256]);
    for end in 0..bytes.len() {
        assert!(
            decode_bulk(&bytes[..end], false).is_err(),
            "accepted prefix {end}"
        );
    }
    let batch = decode_bulk(&bytes, false).unwrap();
    assert_eq!((batch[0].x(), batch[0].z()), (i32::MIN, i32::MAX));
    assert_eq!(
        batch[1].section(1).unwrap().cell(15, 15, 15),
        Some(Cell {
            state: 257,
            block_light: 8,
            sky_light: None
        })
    );
    assert!(decode_bulk(&bytes, true).is_err());
    bytes.push(0);
    assert!(decode_bulk(&bytes, false).is_err());
    bytes.pop();
    bytes[0] = 2;
    assert!(decode_bulk(&bytes, false).is_err());
    bytes[0] = 0;
    bytes.copy_within(2..10, 12);
    assert!(decode_bulk(&bytes, false).is_err()); // Duplicate despite different masks.
}

#[test]
fn bulk_bounds_column_count_before_allocating() {
    for bytes in [
        &[1, 0][..],
        &[1, 0x80],
        &[1, 0xff, 0xff, 0xff, 0xff, 0x0f],
        &[1, 0xff, 0xff, 0xff, 0xff, 0x10],
    ] {
        assert!(decode_bulk(bytes, true).is_err());
    }
    for n in [256, 257] {
        let mut bytes = vec![1, (n % 128) as u8 | 0x80, 2];
        for i in 0..n {
            header(&mut bytes, i, 0, 0);
        }
        bytes.resize(bytes.len() + n as usize * 256, 0);
        if n == 256 {
            assert_eq!(decode_bulk(&bytes, true).unwrap().len(), 256);
        } else {
            assert!(decode_bulk(&bytes, true).is_err());
        }
    }
}

#[test]
fn bulk_rejects_otherwise_valid_payload_over_byte_budget() {
    // With 11 headers and 11 biome arrays, 170 sky-lit sections fit. 171 exceed 2 MiB.
    for sections in [170usize, 171] {
        let mut bytes = vec![1, 11];
        for i in 0..10 {
            header(&mut bytes, 0, i, u16::MAX);
        }
        header(&mut bytes, 0, 10, (1 << (sections - 160)) - 1);
        bytes.resize(bytes.len() + sections * 12288 + 11 * 256, 0);
        assert_eq!(decode_bulk(&bytes, true).is_ok(), sections == 170);
    }
}
