use super::*;

fn joined(scene: &mut Scene) -> (Pump<Stream>, Stream, Instant) {
    let admitted = Instant::now();
    let (mut pump, stream) = admit(
        scene,
        Script {
            reads: [Ok(LOGIN), Ok(JOIN), Ok(ECHO)].into(),
            ..Script::default()
        },
        admitted,
    );
    let at = admitted + Duration::from_secs(10);
    assert!(matches!(
        pump.poll(scene, at),
        Ok(Step::Event(Event::Join(_)))
    ));
    (pump, stream, at)
}

fn expect_retired(
    pump: &mut Pump<Stream>,
    scene: &mut Scene,
    stream: &Stream,
    at: Instant,
    error: Error,
    sent: &[u8],
) {
    let epoch = scene.epoch();
    assert_eq!(pump.poll(scene, at), Err(error));
    assert!(!scene.is_current(&epoch));
    assert_eq!(pump.poll(scene, at), Err(Error::Closed));
    assert_eq!(Rc::strong_count(&stream.0), 1);
    let script = stream.0.borrow();
    assert_eq!(script.sent, sent);
    assert_eq!(script.flushed, 0);
    assert_eq!(
        script.reads.len(),
        1,
        "read past Join before settings flushed"
    );
    assert!(script.writes.is_empty());
    assert!(script.flushes.is_empty());
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_settings_write_and_flush_share_the_five_second_join_deadline() {
    let gpu = Offscreen::rgba8(true).unwrap();
    let mut scene = Scene::new(gpu.device(), FORMAT, 32, [[0; 4]; 256]);
    for flush in [false, true] {
        let (mut pump, stream, join) = joined(&mut scene);
        let deadline = join + Duration::from_secs(5);
        let before = deadline - Duration::from_millis(1);
        // Even a delayed first write must not start a new five-second budget.
        if flush {
            stream.0.borrow_mut().writes.push_back(Ok(SETTINGS.len()));
            assert_eq!(pump.poll(&mut scene, before), Ok(Step::Progress));
            stream
                .0
                .borrow_mut()
                .flushes
                .push_back(Err(ErrorKind::WouldBlock.into()));
        } else {
            stream
                .0
                .borrow_mut()
                .writes
                .push_back(Err(ErrorKind::WouldBlock.into()));
        }
        assert_eq!(pump.poll(&mut scene, before), Ok(Step::Pending));
        expect_retired(
            &mut pump,
            &mut scene,
            &stream,
            deadline,
            Error::Timeout,
            if flush { SETTINGS } else { &[] },
        );
    }
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_settings_zero_write_and_terminal_io_errors_stop_before_keepalive() {
    let gpu = Offscreen::rgba8(true).unwrap();
    let mut scene = Scene::new(gpu.device(), FORMAT, 32, [[0; 4]; 256]);
    for (write, failure) in [
        (Ok(0), ErrorKind::WriteZero),
        (Err(ErrorKind::BrokenPipe.into()), ErrorKind::BrokenPipe),
        (Ok(SETTINGS.len()), ErrorKind::ConnectionReset),
    ] {
        let (mut pump, stream, join) = joined(&mut scene);
        let flush = matches!(write, Ok(n) if n == SETTINGS.len());
        stream.0.borrow_mut().writes.push_back(write);
        let sent = if flush {
            assert_eq!(pump.poll(&mut scene, join), Ok(Step::Progress));
            stream.0.borrow_mut().flushes.push_back(Err(failure.into()));
            SETTINGS
        } else {
            &[]
        };
        expect_retired(
            &mut pump,
            &mut scene,
            &stream,
            join,
            Error::Wire(kestrel_protocol::Error::Io(failure)),
            sent,
        );
    }
}
