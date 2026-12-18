use super::*;
use kestrel_protocol::Error::{FrameSize, Packet};

#[test]
#[ignore = "requires wgpu"]
fn gpu_malformed_time_or_weather_retires_session_and_pending_reply() {
    let mut h = Harness::new(true);
    let framing = Framing::negotiated(&[0]).unwrap();
    let suffix = zipped(&[0, 8]);
    let mut reject = |body: &[u8], error| {
        let mut play = Session::new(&mut h.scene, framing);
        assert!(matches!(one(&mut play, &mut h, JOIN), Event::Join(_)));
        let epoch = h.scene.epoch();
        assert_eq!(one(&mut play, &mut h, &[0, 7]), Event::KeepAlive(7));

        // A malformed field cannot borrow bytes from the next complete frame.
        let bytes = [zipped(body), suffix.clone()].concat();
        let mut input = bytes.as_slice();
        assert_eq!(
            play.receive(&mut h.scene, &mut input),
            Err(Error::Wire(error)),
            "packet {body:02x?}"
        );
        assert!(!h.scene.is_current(&epoch));
        assert_eq!(play.dimension(), None);
        assert_eq!(play.take_reply(&h.scene), Err(Error::Closed));
        assert_eq!(play.receive(&mut h.scene, &mut input), Err(Error::Closed));
        assert_eq!(input, suffix);
    };

    let mut time = [0; 18];
    time[0] = 0x03;
    for len in [8, 16, 18] {
        reject(&time[..len], FrameSize);
    }
    for reason in [7, 8] {
        reject(&[0x2b, reason, 0, 0, 0], FrameSize);
        reject(&[0x2b, reason, 0, 0, 0, 0, 0], FrameSize);
        for level in [
            f32::NAN,
            f32::NEG_INFINITY,
            f32::INFINITY,
            -f32::EPSILON,
            1.0 + f32::EPSILON,
        ] {
            let mut body = vec![0x2b, reason];
            body.extend(level.to_be_bytes());
            reject(&body, Packet);
        }
    }
}
