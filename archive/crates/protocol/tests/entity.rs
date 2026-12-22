use kestrel_protocol::{
    Error,
    entity::{motion, remove, spawn},
};

// Entity ID 300, raw object kind 2. All samples authored for protocol tests.
fn object(data: i32) -> Vec<u8> {
    let mut bytes = vec![0xac, 2, 2];
    for coord in [-33i32, 2049, -1] {
        bytes.extend(coord.to_be_bytes());
    }
    bytes.extend([0x81, 0xfe]);
    bytes.extend(data.to_be_bytes());
    if data != 0 {
        bytes.extend([0x80, 0, 0, 1, 0x7f, 0xff]);
    }
    bytes
}

fn teleport(coords: [i32; 3]) -> Vec<u8> {
    let mut bytes = vec![0xac, 2];
    for value in coords {
        bytes.extend(value.to_be_bytes());
    }
    bytes.extend([12, 34, 1]);
    bytes
}

#[test]
fn spawn_angles_and_optional_signed_velocity() {
    let plain = spawn(&object(0)).unwrap();
    assert_eq!((plain.id, plain.kind), (300, 2));
    assert_eq!(plain.position, [-33, 2049, -1]);
    assert_eq!((plain.yaw, plain.pitch), (254, 129));
    assert_eq!(plain.velocity, None);
    assert_eq!(plain.on_ground, None);
    for data in [1, -1, i32::MAX] {
        let obj = spawn(&object(data)).unwrap();
        assert_eq!(obj.velocity, Some([i16::MIN, 1, i16::MAX]));
        assert_eq!(obj.data, data);
    }
}

#[test]
fn axes_and_angles_update_independently_in_wire_order() {
    let mut obj = spawn(&object(1)).unwrap();
    let velocity = obj.velocity;
    motion(0x15, &[0xac, 2, 0x80, 0xff, 0x7f, 0])
        .unwrap()
        .apply(&mut obj)
        .unwrap();
    assert_eq!(obj.position, [-161, 2048, 126]);
    assert_eq!((obj.yaw, obj.pitch, obj.on_ground), (254, 129, Some(false)));
    motion(0x16, &[0xac, 2, 3, 4, 1])
        .unwrap()
        .apply(&mut obj)
        .unwrap();
    assert_eq!(obj.position, [-161, 2048, 126]);
    assert_eq!((obj.yaw, obj.pitch, obj.on_ground), (3, 4, Some(true)));
    motion(0x17, &[0xac, 2, 1, 2, 3, 128, 19, 0])
        .unwrap()
        .apply(&mut obj)
        .unwrap();
    assert_eq!(obj.position, [-160, 2050, 129]);
    assert_eq!((obj.yaw, obj.pitch, obj.on_ground), (128, 19, Some(false)));
    motion(0x18, &teleport([-1, 2, -3]))
        .unwrap()
        .apply(&mut obj)
        .unwrap();
    assert_eq!(obj.position, [-1, 2, -3]);
    assert_eq!((obj.yaw, obj.pitch, obj.on_ground), (12, 34, Some(true)));
    assert_eq!((obj.kind, obj.data, obj.velocity), (2, 1, velocity));
}

#[test]
fn rejected_motion_preserves_position_angles_and_ground_flag() {
    let mut obj = spawn(&object(0)).unwrap();
    let limit = 32_000_000 * 32;
    for edge in [limit, -limit] {
        let point = [0, 1, edge];
        motion(0x18, &teleport(point))
            .unwrap()
            .apply(&mut obj)
            .unwrap();
        let before = obj;
        for id in [0xac, 0xad] {
            let change = motion(0x17, &[id, 2, 1, 2, edge.signum() as u8, 35, 91, 0]).unwrap();
            assert_eq!(change.apply(&mut obj), Err(Error::Packet));
            assert_eq!(obj, before);
        }
        assert!(motion(0x18, &teleport([edge + edge.signum(), 0, 0])).is_err());
    }
    let before = obj;
    let wrong = motion(0x15, &[17, 0, 0, 0, 0]).unwrap();
    assert_eq!(wrong.apply(&mut obj), Err(Error::Packet));
    assert_eq!(obj, before);
    obj.position[2] = i32::MAX;
    let before = obj;
    assert!(
        motion(0x15, &[0xac, 2, 0, 0, 1, 0])
            .unwrap()
            .apply(&mut obj)
            .is_err()
    );
    assert_eq!(obj, before);
    let mut malformed = object(0);
    malformed[3..7].copy_from_slice(&i32::MIN.to_be_bytes());
    assert!(spawn(&malformed).is_err());
}

#[test]
fn strict_packet_lengths_flags_and_phase() {
    for mut bytes in [object(0), object(1)] {
        for n in 0..bytes.len() {
            assert!(spawn(&bytes[..n]).is_err());
        }
        bytes.push(0);
        assert!(spawn(&bytes).is_err());
    }
    for (id, mut bytes) in [
        (0x15, vec![1, 0, 0, 0, 1]),
        (0x16, vec![1, 0, 0, 1]),
        (0x17, vec![1, 0, 0, 0, 0, 0, 1]),
        (0x18, teleport([0; 3])),
    ] {
        assert!(motion(id, &bytes).is_ok());
        for n in 0..bytes.len() {
            assert!(motion(id, &bytes[..n]).is_err());
        }
        bytes.push(0);
        assert!(motion(id, &bytes).is_err());
        bytes.pop();
        *bytes.last_mut().unwrap() = 2;
        assert!(motion(id, &bytes).is_err());
    }
    assert!(motion(0x14, &[1, 0, 0, 0, 1]).is_err());
    assert!(motion(0x19, &[1, 0, 0, 0, 1]).is_err());
}

#[test]
fn removal_list_checks_every_varint_before_returning() {
    let ids = [4, 0xac, 2, 0xff, 0xff, 0xff, 0xff, 0x0f, 3, 3];
    assert_eq!(remove(&ids).unwrap(), [300, -1, 3, 3]);
    for n in 0..ids.len() {
        assert!(remove(&ids[..n]).is_err());
    }
    assert_eq!(remove(&[0]).unwrap(), Vec::<i32>::new());
    assert!(remove(&[1, 1, 0]).is_err());
    assert!(remove(&[1, 0xff, 0xff, 0xff, 0xff, 0x10]).is_err());
    assert!(remove(&[0xff, 0xff, 0xff, 0xff, 0x0f]).is_err());
    let mut cap = vec![0x80, 0x20];
    cap.resize(4098, 1);
    assert_eq!(remove(&cap).unwrap().len(), 4096);
    cap[0] += 1;
    cap.push(1);
    assert_eq!(remove(&cap), Err(Error::FrameSize));
}
