use kestrel_protocol::metadata::flags;

#[test]
fn omitted_flags_differ_from_explicit_clear() {
    assert_eq!(flags(&[127]), Ok(None));
    assert_eq!(flags(&[31, 127, 127]), Ok(None));
    assert_eq!(flags(&[0, 0, 127]), Ok(Some(0)));
    assert_eq!(flags(&[0, 255, 127]), Ok(Some(255)));
}

#[test]
fn all_wire_types_and_every_truncation() {
    let mut tail = vec![0x21, 0, 1, 0x42, 0, 0, 0, 1, 0x63, 63, 128, 0, 0];
    tail.extend([0x84, 2, 0xc3, 0xa9, 0xa5, 255, 255]);
    tail.extend([0xc6]);
    tail.extend([0; 12]);
    tail.extend([0xe7]);
    tail.extend([0; 12]);
    tail.extend([0xa8, 0, 1, 1, 0, 0, 0]); // item without NBT
    tail.extend([0, 0x20, 0xa9, 0, 1, 1, 0, 0, 10, 0, 0]);
    tail.extend([9, 0, 1, b'x', 10, 0, 0, 0, 1]); // list of one compound
    tail.extend([8, 0, 0, 0, 2, 192, 128, 0]); // modified UTF-8 NUL, end compound
    tail.extend([7, 0, 0, 0, 0, 0, 2, 127, 127]);
    tail.extend([11, 0, 0, 0, 0, 0, 1, 1, 2, 3, 4, 0, 127]);
    assert_eq!(flags(&tail), Ok(Some(32)));
    for end in 0..tail.len() {
        assert!(flags(&tail[..end]).is_err(), "prefix {end}");
    }
}

#[test]
fn rejects_ambiguous_fields_and_bad_strings() {
    for tail in [
        &[127, 0][..],
        &[0, 1, 0, 2, 127],
        &[1, 1, 33, 0, 0, 127],
        &[32, 0, 0, 127],
        &[129, 1, 255, 127],
        &[129, 255, 255, 255, 255, 15, 127],
        &[161, 255, 254, 127],
        &[161, 0, 1, 1, 0, 0, 1, 127],
    ] {
        assert!(flags(tail).is_err(), "{tail:?}");
    }
    let mut long = vec![129, 128, 128, 2];
    long.extend([b'a'; 32768]);
    long.push(127);
    assert!(flags(&long).is_err());
}

#[test]
fn invalid_nbt_never_exposes_earlier_flags() {
    let root = [0, 32, 161, 0, 1, 1, 0, 0, 10, 0, 0];
    for child in [
        &[12, 0, 0, 0, 0, 0, 0][..],
        &[7, 0, 0, 255, 255, 255, 255],
        &[11, 0, 0, 127, 255, 255, 255],
        &[9, 0, 0, 0, 0, 0, 0, 1],
        &[9, 0, 0, 1, 127, 255, 255, 255],
        &[8, 0, 0, 0, 1, 192],
    ] {
        assert!(flags(&[&root[..], child, &[0, 127]].concat()).is_err());
    }
    for depth in [64, 65] {
        let mut tail = root.to_vec();
        tail.extend([10, 0, 0].repeat(depth - 1));
        tail.extend(vec![0; depth]);
        tail.push(127);
        assert_eq!(flags(&tail).is_ok(), depth == 64);
    }
}
