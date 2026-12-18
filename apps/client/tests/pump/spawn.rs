use super::*;

const RESPAWN: &[u8] = b"\x0c\x07\0\0\0\0\x01\0\x04flat";

#[test]
#[ignore = "requires wgpu"]
fn gpu_settings_are_never_sent_for_invalid_or_repeated_joins() {
    let gpu = Offscreen::rgba8(true).unwrap();
    let mut scene = Scene::new(gpu.device(), FORMAT, 32, [[0; 4]; 256]);
    let now = Instant::now();
    for (packet, error, repeated) in [
        (
            b"\x01\x01".as_slice(),
            Error::Wire(kestrel_protocol::Error::FrameSize),
            false,
        ),
        (ECHO, Error::Phase, false),
        (JOIN, Error::Phase, true),
    ] {
        let mut script = Script::default();
        script.reads.push_back(Ok(LOGIN));
        if repeated {
            script.reads.push_back(Ok(JOIN));
        }
        script.reads.push_back(Ok(packet));
        let (mut pump, stream) = admit(&mut scene, script, now);
        if repeated {
            expect_join(&mut pump, &mut scene, &stream, now);
        }
        let epoch = scene.epoch();
        assert_eq!(pump.poll(&mut scene, now), Err(error));
        assert!(!scene.is_current(&epoch));
        assert_eq!(pump.poll(&mut scene, now), Err(Error::Closed));
        assert!(stream.0.borrow().sent.is_empty());
    }
}

fn correct(pump: &mut Pump<Stream>, scene: &mut Scene, stream: &Stream, now: Instant) {
    stream.0.borrow_mut().reads.push_back(Ok(&CORRECTION));
    assert_eq!(next(pump, scene, now), Event::Correction);
    let mut ack = CORRECTION;
    ack[1] = 6;
    expect_flush(pump, scene, stream, now, &ack);
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_first_position_wait_survives_heartbeats_and_repeated_respawns() {
    let gpu = Offscreen::rgba8(true).unwrap();
    let mut scene = Scene::new(gpu.device(), FORMAT, 32, [[0; 4]; 256]);
    let admitted = Instant::now();
    let join = admitted + Duration::from_secs(9);
    for respawn in [false, true] {
        for in_time in [false, true] {
            let (mut pump, stream) = admit(
                &mut scene,
                Script {
                    reads: [Ok(LOGIN), Ok(JOIN)].into(),
                    ..Script::default()
                },
                admitted,
            );
            expect_join(&mut pump, &mut scene, &stream, join);
            let start = if respawn {
                correct(&mut pump, &mut scene, &stream, join);
                let later = join + Duration::from_secs(12);
                stream.0.borrow_mut().reads.push_back(Ok(RESPAWN));
                assert_eq!(next(&mut pump, &mut scene, later), Event::Respawn);
                later
            } else {
                join
            };
            let epoch = scene.epoch();
            let end = start + Duration::from_secs(30);
            let before = end - Duration::from_millis(1);
            let middle = start + Duration::from_secs(17);
            stream.0.borrow_mut().reads.push_back(Ok(ECHO));
            assert_eq!(next(&mut pump, &mut scene, middle), Event::KeepAlive(300));
            expect_flush(&mut pump, &mut scene, &stream, middle, ECHO);
            if respawn {
                stream.0.borrow_mut().reads.push_back(Ok(RESPAWN));
                assert_eq!(next(&mut pump, &mut scene, before), Event::Respawn);
            }
            if in_time {
                correct(&mut pump, &mut scene, &stream, before);
                stream.0.borrow_mut().reads.push_back(Ok(ECHO));
                assert_eq!(next(&mut pump, &mut scene, end), Event::KeepAlive(300));
                expect_flush(&mut pump, &mut scene, &stream, end, ECHO);
                assert!(scene.is_current(&epoch));
                pump.close(&mut scene).unwrap();
            } else {
                stream.0.borrow_mut().reads.push_back(Ok(&CORRECTION));
                assert_eq!(pump.poll(&mut scene, end), Err(Error::Timeout));
                assert_eq!(stream.0.borrow().reads.len(), 1);
                assert_eq!(pump.poll(&mut scene, end), Err(Error::Closed));
            }
            assert!(!scene.is_current(&epoch));
        }
    }
}
