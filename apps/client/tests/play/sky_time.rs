//! Authored time updates on a GPU-backed session. No clock interpolation.
use super::*;
use kestrel_client::play::Readiness;
use kestrel_protocol::time::Time;

fn update(time: Time) -> Vec<u8> {
    let mut body = vec![0x03];
    body.extend(time.age.to_be_bytes());
    body.extend(time.day.to_be_bytes());
    body
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_fragmented_time_replaces_both_readings_without_affecting_observer_pose() {
    let mut h = Harness::new(true);
    let mut play = Session::new(&mut h.scene, Framing::negotiated(&[0]).unwrap());
    assert!(matches!(one(&mut play, &mut h, JOIN), Event::Join(_)));
    assert_eq!(play.world_time(), None);
    assert_eq!(one(&mut play, &mut h, &bulk()), Event::Terrain);
    let position = correction([-8.5, 5., 15.5], 35., 0);
    assert_eq!(one(&mut play, &mut h, &position), Event::Correction);
    assert!(play.take_reply(&h.scene).unwrap().is_some());
    let pose = play.pose().unwrap();
    assert_eq!(play.readiness(), Readiness::Ready);

    for (age, day) in [
        (0x0102_0304_0506_0708, -24_001),
        (i64::MIN, i64::MAX),
        (i64::MAX, i64::MIN),
        (0, 0),
    ] {
        let previous = play.world_time();
        let next = Time { age, day };
        let bytes = zipped(&update(next));
        let (last, prefix) = bytes.split_last().unwrap();
        for mut byte in prefix.chunks(1) {
            assert_eq!(play.ingest(&mut h.scene, &mut byte), Ok(None));
            assert!(byte.is_empty());
            assert_eq!(play.world_time(), previous);
        }
        let mut tail = std::slice::from_ref(last);
        assert_eq!(play.ingest(&mut h.scene, &mut tail), Ok(Some(Event::Time)));
        assert!(tail.is_empty());
        assert_eq!(play.world_time(), Some(next));
        assert_eq!(play.pose(), Some(pose));
        assert_eq!(play.readiness(), Readiness::Ready);
        assert_eq!(play.take_reply(&h.scene), Ok(None));
    }
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_time_clears_on_same_dimension_respawn_dimension_change_and_disconnect() {
    let mut h = Harness::new(true);
    let mut play = Session::new(&mut h.scene, Framing::negotiated(&[0]).unwrap());
    assert!(matches!(one(&mut play, &mut h, JOIN), Event::Join(_)));
    let reading = Time { age: 42, day: -1 };
    for dimension in [0_i32, -1] {
        assert_eq!(one(&mut play, &mut h, &update(reading)), Event::Time);
        assert_eq!(play.world_time(), Some(reading));
        let mut respawn = vec![0x07];
        respawn.extend(dimension.to_be_bytes());
        respawn.extend(b"\x01\0\x04flat");
        assert_eq!(one(&mut play, &mut h, &respawn), Event::Respawn);
        assert_eq!(play.dimension(), Some(dimension));
        assert_eq!(play.world_time(), None);
        assert_eq!(play.take_reply(&h.scene), Ok(None));
    }
    assert_eq!(one(&mut play, &mut h, &update(reading)), Event::Time);
    assert_eq!(play.world_time(), Some(reading));
    assert_eq!(one(&mut play, &mut h, BYE), Event::Disconnect);
    assert_eq!(play.world_time(), None);
}
