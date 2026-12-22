//! Authored time updates over the in-memory encrypted play stream.
use super::*;
use kestrel_protocol::time::Time;

const FIRST: Time = Time {
    age: 4_294_967_300,
    day: 6_000,
};
const FROZEN: Time = Time {
    age: FIRST.age + 20,
    day: -18_000,
};
const FEET: [f64; 3] = [-8.5, 3., 20.];

fn update(time: Time) -> Vec<u8> {
    let mut body = vec![0x03];
    body.extend(time.age.to_be_bytes());
    body.extend(time.day.to_be_bytes());
    zipped(&body)
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_encrypted_time_keeps_reply_order_and_resets_on_reconnect() {
    let mut h = Harness::new(true);
    for _ in 0..2 {
        let (mut account, phase, writes) = staged_fixture(|| {
            vec![
                [frame(&[3, 0]), zipped(SUCCESS), zipped(JOIN)].concat(),
                [
                    update(FIRST),
                    zipped(&[0, 42]),
                    update(FROZEN),
                    zipped(&correction(FEET, 180., 0)),
                ]
                .concat(),
                zipped(BYE),
            ]
        });
        let deadline = Instant::now() + Duration::from_secs(15);
        let mut pump = login_local(&mut h.scene, &mut account, deadline).unwrap();
        let epoch = h.scene.epoch();
        let offset = writes.lock().unwrap().len();
        let now = Instant::now();
        let mut next = |expected| {
            for _ in 0..64 {
                let step = pump.poll(&mut h.scene, now).unwrap();
                if step == Step::Progress {
                    continue;
                }
                if step != Step::Event(Event::Disconnect) {
                    assert_eq!(pump.session(&h.scene).unwrap().world_time(), expected);
                }
                return step;
            }
            panic!("encrypted time transcript did not advance")
        };
        assert!(matches!(next(None), Step::Event(Event::Join(_))));
        assert_eq!(writes.lock().unwrap().len(), offset);
        assert_eq!(next(None), Step::Pending);
        let settings = zipped(SETTINGS);
        assert_eq!(&writes.lock().unwrap()[offset..], settings);
        phase.store(1, Ordering::Release);
        assert_eq!(next(Some(FIRST)), Step::Event(Event::Time));
        assert_eq!(next(Some(FIRST)), Step::Event(Event::KeepAlive(42)));
        assert_eq!(next(Some(FROZEN)), Step::Event(Event::Time));
        assert_eq!(next(Some(FROZEN)), Step::Event(Event::Correction));
        assert_eq!(next(Some(FROZEN)), Step::Pending);
        phase.store(2, Ordering::Release);
        assert_eq!(next(None), Step::Event(Event::Disconnect));
        assert!(!h.scene.is_current(&epoch));
        assert!(matches!(pump.session(&h.scene), Err(Error::Closed)));

        // The peer decrypts every play write. Neither clock update gets a reply.
        let mut ack = correction(FEET, 180., 0);
        ack[0] = 6;
        let expected = [settings, zipped(&[0, 42]), zipped(&ack)].concat();
        assert_eq!(&writes.lock().unwrap()[offset..], expected);
    }
}
