//! Hand-authored protocol 47 payloads. No captured server or account data.
use kestrel_protocol::changes::{Change, multi, single};

fn record(packed: u64, state: &[u8]) -> Vec<u8> {
    let mut data = packed.to_be_bytes().to_vec();
    data.extend(state);
    data
}

fn batch(x: i32, z: i32, records: &[u8]) -> Vec<u8> {
    let mut data = x.to_be_bytes().to_vec();
    data.extend(z.to_be_bytes());
    data.extend(records);
    data
}

#[test]
fn equivalent_signed_single_and_multi_coordinates() {
    let position = [314_159, 63, -271_828];
    let expected = Change {
        position,
        state: 0x1234,
    };
    assert_eq!(
        single(&record(0x0132_cbc0_fffb_da2c, &[0xb4, 0x24])),
        Ok(expected)
    );
    assert_eq!(
        multi(&batch(19_634, -16_990, &[1, 0xfc, 63, 0xb4, 0x24])),
        Ok(vec![expected])
    );
}

#[test]
fn keeps_air_metadata_and_duplicates_in_wire_order() {
    let data = batch(
        -1,
        -2,
        &[3, 0x50, 255, 0xff, 0xff, 3, 0xa7, 0, 127, 0x50, 255, 0],
    );
    let first = single(&record(0xffff_fd43_ffff_ffe0, &[0xff, 0xff, 3])).unwrap();
    assert_eq!(
        first,
        Change {
            position: [-11, 255, -32],
            state: 0xffff
        }
    );
    assert_eq!(
        multi(&data).unwrap(),
        [
            first,
            Change {
                position: [-6, 0, -25],
                state: 127
            },
            Change { state: 0, ..first }
        ]
    );
    assert!(multi(&batch(0, 0, &[0])).unwrap().is_empty());
}

#[test]
fn terrain_bounds_apply_to_both_formats() {
    let edge = 1_875_000;
    for (x, z, offset, y, packed) in [
        (edge, -edge, 0xf0, 255, 0x7270_e3c3_fe36_3c80),
        (-edge, edge, 0x0f, 0, 0x8d8f_2000_01c9_c38f),
    ] {
        let change = single(&record(packed, &[0])).unwrap();
        assert_eq!(multi(&batch(x, z, &[1, offset, y, 0])).unwrap(), [change]);
    }
    for invalid in [
        0x0000_0004_0000_0000, // Y = 256
        0x0000_003f_fc00_0000, // signed Y = -1
        0x8d8f_1fc0_0000_0000, // X below first column
        0x7270_e400_0000_0000, // X above last column
        0x0000_0000_01c9_c390, // Z above last column
        0x0000_0000_0236_3c7f, // Z below first column
    ] {
        assert!(single(&record(invalid, &[0])).is_err());
    }
    for value in [i32::MIN, -edge - 1, edge + 1, i32::MAX] {
        assert!(multi(&batch(value, 0, &[1, 0, 0, 0])).is_err());
        assert!(multi(&batch(0, value, &[1, 0, 0, 0])).is_err());
    }
}

#[test]
fn rejects_all_truncations_bad_lengths_and_trailing_bytes() {
    let mut one = record(0, &[0x80, 1]);
    for end in 0..one.len() {
        assert!(single(&one[..end]).is_err());
    }
    one.push(0);
    assert!(single(&one).is_err());
    let mut many = batch(0, 0, &[2, 0, 0, 0, 0, 255, 0x80, 1]);
    for end in 0..many.len() {
        assert!(multi(&many[..end]).is_err());
    }
    many.push(0);
    assert!(multi(&many).is_err());
    assert!(multi(&batch(0, 0, &[0, 1])).is_err());
}

#[test]
fn rejects_invalid_varints_without_narrowing_or_partial_success() {
    for invalid in [
        &[0x80, 0x80, 4][..],            // 65536
        &[0xff, 0xff, 0xff, 0xff, 0x0f], // -1
        &[0x80, 0x80, 0x80, 0x80, 0x10], // fifth byte overflow
        &[0x80, 0x80, 0x80, 0x80, 0x80, 0],
    ] {
        assert!(single(&record(0, invalid)).is_err());
        let mut data = batch(0, 0, &[2, 0, 0, 1, 0, 1]);
        data.extend(invalid);
        assert!(multi(&data).is_err());
        assert!(multi(&batch(0, 0, invalid)).is_err());
    }
}

#[test]
fn admits_one_column_of_records_and_bounds_further_work() {
    let mut max = batch(0, 0, &[0x80, 0x80, 4]);
    for xz in 0..=255 {
        for y in 0..=255 {
            max.extend([xz, y, 1]);
        }
    }
    let changes = multi(&max).unwrap();
    assert_eq!(changes.len(), 65536);
    assert_eq!(changes[65535].position, [15, 255, 15]);
    max[8] = 0x81;
    max.extend([0, 0, 1]);
    assert!(multi(&max).is_err());
}
