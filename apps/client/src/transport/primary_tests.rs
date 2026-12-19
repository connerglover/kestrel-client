use super::*;

const SWING: &[u8] = &[1, 0x0a];

#[derive(Default)]
struct SwingPeer {
    incoming: Cursor<Vec<u8>>,
    sent: Vec<u8>,
    next_write: Option<usize>,
    next_flush_error: Option<ErrorKind>,
    flushes: usize,
}

impl Read for SwingPeer {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        match self.incoming.read(buf)? {
            0 => Err(ErrorKind::WouldBlock.into()),
            count => Ok(count),
        }
    }
}

impl Write for SwingPeer {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        match self.next_write.take() {
            Some(0) => Err(ErrorKind::WouldBlock.into()),
            Some(n) => self.sent.write(&bytes[..n]),
            None => self.sent.write(bytes),
        }
    }

    fn flush(&mut self) -> io::Result<()> {
        if let Some(error) = self.next_flush_error.take() {
            return Err(error.into());
        }
        self.flushes += 1;
        Ok(())
    }
}

fn clicked<'a>(
    scene: &mut Scene,
    peer: &'a mut SwingPeer,
    now: Instant,
) -> Pump<&'a mut SwingPeer> {
    peer.incoming = positioned().incoming;
    let mut pump = Pump::start(scene, peer, Default::default(), now);
    assert!(matches!(
        pump.poll(scene, now),
        Ok(Step::Event(Event::Join(_)))
    ));
    for expected in [
        Step::Progress,
        Step::Progress,
        Step::Event(Event::Terrain),
        Step::Event(Event::Correction),
        Step::Progress,
        Step::Progress,
        Step::Pending,
    ] {
        assert_eq!(pump.poll(scene, now), Ok(expected));
    }
    let peer = &mut pump.live.as_mut().unwrap().stream;
    assert_eq!(peer.flushes, 2);
    peer.sent.clear();
    peer.flushes = 0;
    pump.input(scene, Input::Focus(true)).unwrap();
    let session = pump.session(scene).unwrap();
    assert_eq!(session.readiness(), Readiness::Ready);
    let camera = session.camera(1.62, 1., 128.).unwrap();
    pump.primary(scene, camera, now).unwrap();
    pump
}

// Stop before sampling, between sampling and the first write, or after a stall.
fn unsent<'a>(
    scene: &mut Scene,
    peer: &'a mut SwingPeer,
    now: Instant,
    polls: usize,
) -> Pump<&'a mut SwingPeer> {
    let mut pump = clicked(scene, peer, now);
    if polls >= 1 {
        assert_eq!(pump.poll(scene, now), Ok(Step::Progress));
    }
    if polls == 2 {
        pump.live.as_mut().unwrap().stream.next_write = Some(0);
        assert_eq!(pump.poll(scene, now), Ok(Step::Pending));
        assert!(pump.live.as_ref().unwrap().stream.next_write.is_none());
    }
    pump
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_primary_blur_withdraws_unsent_swings_even_after_a_stalled_write() {
    let gpu = Offscreen::rgba8(true).unwrap();
    let mut scene = Scene::new(gpu.device(), FORMAT, 32, [[0; 4]; 256]);
    let now = Instant::now();
    for polls in 0..=2 {
        let mut peer = SwingPeer::default();
        let mut pump = unsent(&mut scene, &mut peer, now, polls);
        pump.input(&scene, Input::Focus(false)).unwrap();
        assert_eq!(pump.poll(&mut scene, now), Ok(Step::Pending));
        pump.input(&scene, Input::Focus(true)).unwrap();
        assert_eq!(pump.poll(&mut scene, now), Ok(Step::Pending));
        assert!(peer.sent.is_empty());
        assert_eq!(peer.flushes, 0);
    }
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_primary_unwritten_swings_expire_at_250ms_without_losing_movement() {
    let gpu = Offscreen::rgba8(true).unwrap();
    let mut scene = Scene::new(gpu.device(), FORMAT, 32, [[0; 4]; 256]);
    let now = Instant::now();
    let expiry = now + Duration::from_millis(250);
    // The same sampled swing remains valid up to the boundary.
    let mut peer = SwingPeer::default();
    let mut pump = unsent(&mut scene, &mut peer, now, 1);
    let before = expiry - Duration::from_millis(1);
    assert_eq!(pump.poll(&mut scene, before), Ok(Step::Progress));
    assert_eq!(pump.poll(&mut scene, before), Ok(Step::Progress));
    assert_eq!(peer.sent, SWING);
    assert_eq!(peer.flushes, 1);

    for polls in 0..=2 {
        let mut peer = SwingPeer::default();
        let mut pump = unsent(&mut scene, &mut peer, now, polls);
        // At expiry only the overdue on-ground sample should be written.
        for expected in [
            Step::Progress,
            Step::Progress,
            Step::Progress,
            Step::Pending,
        ] {
            assert_eq!(pump.poll(&mut scene, expiry), Ok(expected));
        }
        assert_eq!(peer.sent, [2, 3, 1]);
        assert_eq!(peer.flushes, 1);
    }
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_primary_stalled_swing_reframes_after_a_fragmented_compression_change() {
    let gpu = Offscreen::rgba8(true).unwrap();
    let mut scene = Scene::new(gpu.device(), FORMAT, 32, [[0; 4]; 256]);
    let now = Instant::now();
    let mut peer = SwingPeer::default();
    let mut pump = unsent(&mut scene, &mut peer, now, 2);
    pump.live
        .as_mut()
        .unwrap()
        .stream
        .incoming
        .get_mut()
        .extend([2, 0x46]);
    assert_eq!(pump.poll(&mut scene, now), Ok(Step::Progress));
    assert_eq!(pump.poll(&mut scene, now), Ok(Step::Pending));
    assert!(pump.live.as_ref().unwrap().stream.sent.is_empty());
    pump.live
        .as_mut()
        .unwrap()
        .stream
        .incoming
        .get_mut()
        .push(64);
    assert_eq!(
        pump.poll(&mut scene, now),
        Ok(Step::Event(Event::Compression))
    );
    for expected in [
        Step::Progress,
        Step::Progress,
        Step::Progress,
        Step::Pending,
    ] {
        assert_eq!(pump.poll(&mut scene, now), Ok(expected));
    }
    assert_eq!(peer.sent, [2, 0, 0x0a]);
    assert_eq!(peer.flushes, 1);
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_primary_buffered_correction_beyond_event_budget_cancels_stalled_swing() {
    let gpu = Offscreen::rgba8(true).unwrap();
    let mut scene = Scene::new(gpu.device(), FORMAT, 32, [[0; 4]; 256]);
    let now = Instant::now();
    let mut peer = SwingPeer::default();
    let mut pump = unsent(&mut scene, &mut peer, now, 2);
    let incoming = pump.live.as_mut().unwrap().stream.incoming.get_mut();
    let mut correction = incoming[incoming.len() - 35..].to_vec();
    let mut time = [0; 18];
    time[..2].copy_from_slice(&[17, 3]);
    incoming.extend(time.repeat(16));
    incoming.extend(&correction);
    for _ in 0..16 {
        assert_eq!(pump.poll(&mut scene, now), Ok(Step::Event(Event::Time)));
    }
    assert_eq!(
        pump.poll(&mut scene, now),
        Ok(Step::Event(Event::Correction))
    );
    assert_eq!(pump.poll(&mut scene, now), Ok(Step::Progress));
    assert_eq!(pump.poll(&mut scene, now), Ok(Step::Progress));
    assert_eq!(pump.poll(&mut scene, now), Ok(Step::Pending));
    correction[1] = 6; // Only the mandatory correction acknowledgement.
    assert_eq!(peer.sent, correction);
    assert_eq!(peer.flushes, 1);
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_primary_blur_finishes_every_started_swing_once_even_after_an_interrupted_flush() {
    let gpu = Offscreen::rgba8(true).unwrap();
    let mut scene = Scene::new(gpu.device(), FORMAT, 32, [[0; 4]; 256]);
    let now = Instant::now();
    for split in 1..=SWING.len() {
        let mut peer = SwingPeer::default();
        let mut pump = clicked(&mut scene, &mut peer, now);
        assert_eq!(pump.poll(&mut scene, now), Ok(Step::Progress));
        pump.live.as_mut().unwrap().stream.next_write = Some(split);
        assert_eq!(pump.poll(&mut scene, now), Ok(Step::Progress));
        assert_eq!(pump.live.as_ref().unwrap().stream.sent, SWING[..split]);
        pump.input(&scene, Input::Focus(false)).unwrap();
        // A frame with an accepted prefix outlives the click's freshness limit.
        let later = now + Duration::from_millis(250);
        if split < SWING.len() {
            assert_eq!(pump.poll(&mut scene, later), Ok(Step::Progress));
        }
        let stream = &mut pump.live.as_mut().unwrap().stream;
        assert_eq!(stream.sent, SWING);
        stream.next_flush_error = Some(ErrorKind::Interrupted);
        assert_eq!(pump.poll(&mut scene, later), Ok(Step::Pending));
        assert_eq!(pump.live.as_ref().unwrap().stream.flushes, 0);
        assert_eq!(pump.poll(&mut scene, later), Ok(Step::Progress));
        assert_eq!(pump.poll(&mut scene, later), Ok(Step::Pending));
        assert_eq!(peer.sent, SWING);
        assert_eq!(peer.flushes, 1);
    }
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_primary_stalled_write_or_flush_retires_the_stream_at_five_seconds() {
    let gpu = Offscreen::rgba8(true).unwrap();
    let mut scene = Scene::new(gpu.device(), FORMAT, 32, [[0; 4]; 256]);
    let now = Instant::now();
    let deadline = now + Duration::from_secs(5);
    let before = deadline - Duration::from_millis(1);
    for split in 1..=SWING.len() {
        let mut peer = SwingPeer::default();
        let mut pump = clicked(&mut scene, &mut peer, now);
        let epoch = scene.epoch();
        assert_eq!(pump.poll(&mut scene, now), Ok(Step::Progress));
        pump.live.as_mut().unwrap().stream.next_write = Some(split);
        assert_eq!(pump.poll(&mut scene, now), Ok(Step::Progress));
        let stream = &mut pump.live.as_mut().unwrap().stream;
        if split < SWING.len() {
            stream.next_write = Some(0);
        } else {
            stream.next_flush_error = Some(ErrorKind::WouldBlock);
        }
        assert_eq!(pump.poll(&mut scene, before), Ok(Step::Pending));
        assert_eq!(pump.poll(&mut scene, deadline), Err(Error::Timeout));
        assert!(!scene.is_current(&epoch));
        assert_eq!(pump.poll(&mut scene, deadline), Err(Error::Closed));
        assert_eq!(peer.sent, SWING[..split]);
        assert_eq!(peer.flushes, 0);
        assert!(peer.next_write.is_none() && peer.next_flush_error.is_none());
    }
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_primary_close_retires_every_prefix_without_sending_more() {
    let gpu = Offscreen::rgba8(true).unwrap();
    let mut scene = Scene::new(gpu.device(), FORMAT, 32, [[0; 4]; 256]);
    let now = Instant::now();
    for split in 0..=SWING.len() {
        let mut peer = SwingPeer::default();
        let mut pump = clicked(&mut scene, &mut peer, now);
        let epoch = scene.epoch();
        assert_eq!(pump.poll(&mut scene, now), Ok(Step::Progress));
        if split != 0 {
            pump.live.as_mut().unwrap().stream.next_write = Some(split);
            assert_eq!(pump.poll(&mut scene, now), Ok(Step::Progress));
        }
        pump.close(&mut scene).unwrap();
        assert!(!scene.is_current(&epoch));
        assert_eq!(pump.poll(&mut scene, now), Err(Error::Closed));
        assert_eq!(peer.sent, SWING[..split]);
        assert_eq!(peer.flushes, 0);
    }
}
