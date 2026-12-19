use super::*;

#[test]
#[ignore = "requires wgpu"]
fn gpu_pump_flushes_settings_once_before_a_buffered_keepalive_at_every_split() {
    // One transport read, so the keepalive is already available at every stall.
    const JOIN_AND_ECHO: &[u8] = b"\x0f\x01\0\0\0\x42\0\0\x01\x02\x04flat\0\x03\0\xac\x02";
    let gpu = Offscreen::new().unwrap();
    let mut scene = Scene::new(gpu.device(), FORMAT, 1, [[0; 4]; 256]);
    let now = Instant::now();
    for split in 0..SETTINGS.len() {
        let mut script = Script {
            reads: [Ok(LOGIN), Ok(JOIN_AND_ECHO)].into(),
            writes: [
                Err(ErrorKind::WouldBlock.into()),
                Err(ErrorKind::Interrupted.into()),
                Ok(SETTINGS.len() - split),
            ]
            .into(),
            flushes: [
                Err(ErrorKind::WouldBlock.into()),
                Err(ErrorKind::Interrupted.into()),
                Ok(()),
            ]
            .into(),
            ..Script::default()
        };
        // A stall before byte one is WouldBlock. Ok(0) is a fatal WriteZero.
        if split != 0 {
            script.writes.push_front(Ok(split));
        }
        let (mut pump, stream) = admit(&mut scene, script, now);
        assert!(matches!(
            pump.poll(&mut scene, now),
            Ok(Step::Event(Event::Join(_)))
        ));
        assert!(stream.0.borrow().reads.is_empty());
        assert!(stream.0.borrow().sent.is_empty());
        if split != 0 {
            assert_eq!(pump.poll(&mut scene, now), Ok(Step::Progress));
        }
        // Observer input neither inserts gameplay bytes ahead of the
        // buffered keepalive nor withdraws the settings reply on focus loss.
        pump.input(&scene, Input::Focus(true)).unwrap();
        pump.input(&scene, Input::SelectSlot(4)).unwrap();
        pump.input(&scene, Input::Look(9., -3.)).unwrap();
        pump.input(&scene, Input::Focus(false)).unwrap();
        for _ in 0..2 {
            assert_eq!(pump.poll(&mut scene, now), Ok(Step::Pending));
            assert_eq!(stream.0.borrow().sent, SETTINGS[..split]);
            assert_eq!(stream.0.borrow().flushed, 0);
        }
        assert_eq!(pump.poll(&mut scene, now), Ok(Step::Progress));
        for _ in 0..2 {
            assert_eq!(pump.poll(&mut scene, now), Ok(Step::Pending));
            assert_eq!(stream.0.borrow().sent, SETTINGS);
            assert_eq!(stream.0.borrow().flushed, 0);
        }
        assert_eq!(pump.poll(&mut scene, now), Ok(Step::Progress));
        check_flushed(&stream, SETTINGS);
        assert_eq!(
            pump.poll(&mut scene, now),
            Ok(Step::Event(Event::KeepAlive(300)))
        );
        expect_flush(&mut pump, &mut scene, &stream, now, ECHO);
        expect_idle(&mut pump, &mut scene, &stream, now, Step::Pending);
        assert_eq!(pump.session(&scene).unwrap().selected_slot(), None);
        assert_eq!(pump.display_pose(&scene), Ok(None));
    }
}
