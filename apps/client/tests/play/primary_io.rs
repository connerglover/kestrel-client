//! Force short writes below the encrypted stream, with one continuous peer.
use super::*;
use std::{cell::Cell, rc::Rc};

pub(super) struct Limited<T> {
    pub(super) inner: T,
    // None records that a write actually encountered WouldBlock.
    pub(super) remaining: Rc<Cell<Option<usize>>>,
}

impl<A: Account> Account for Limited<A> {
    type Channel = Limited<A::Channel>;

    fn authorize(&mut self, deadline: Instant) -> Result<Player, Error> {
        self.inner.authorize(deadline)
    }

    fn open(&mut self, endpoint: SocketAddr, deadline: Instant) -> Result<Self::Channel, Error> {
        Ok(Limited {
            inner: self.inner.open(endpoint, deadline)?,
            remaining: self.remaining.clone(),
        })
    }

    fn join(&mut self, player: &Player, hash: &str, deadline: Instant) -> Result<(), Error> {
        self.inner.join(player, hash, deadline)
    }

    fn login_expiry(&self) -> Option<Instant> {
        self.inner.login_expiry()
    }

    fn abort_login(&mut self) {
        self.inner.abort_login();
    }
}

impl<T: LocalStream> LocalStream for Limited<T> {
    fn peer(&self) -> io::Result<SocketAddr> {
        self.inner.peer()
    }

    fn set_limit(&mut self, remaining: Duration) -> io::Result<()> {
        self.inner.set_limit(remaining)
    }

    fn start_play(&mut self) -> io::Result<()> {
        self.inner.start_play()
    }
}

impl<T: Read> Read for Limited<T> {
    fn read(&mut self, bytes: &mut [u8]) -> io::Result<usize> {
        self.inner.read(bytes)
    }
}

impl<T: Write> Write for Limited<T> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let left = self.remaining.get().unwrap_or(0);
        if left == 0 {
            self.remaining.set(None);
            return Err(io::ErrorKind::WouldBlock.into());
        }
        let n = self.inner.write(&bytes[..bytes.len().min(left)])?;
        self.remaining.set(Some(left - n));
        Ok(n)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.inner.flush()
    }
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_primary_blur_completes_only_started_frames_and_a_wall_cancels_an_unwritten_hit() {
    let mut gpu = Offscreen::new().unwrap();
    let window = WindowId::dummy();
    let (inner, phase, writes) = staged_fixture(primary::transcript);
    let mut account = Limited {
        inner,
        remaining: Rc::new(Cell::new(Some(usize::MAX))),
    };
    let mut session = viewport::connect(
        window,
        gpu.device(),
        capture::FORMAT,
        Terrain::load(None, &[]).unwrap(),
        &mut account,
        Instant::now() + Duration::from_secs(15),
    )
    .unwrap();
    let now = Instant::now();
    assert!(matches!(next(&mut session, now), Event::Join(_)));
    assert_eq!(next(&mut session, now), Event::Correction);
    assert_eq!(next(&mut session, now), Event::Terrain);
    assert_eq!(sample(&mut session, now), Step::Pending);
    phase.store(1, Ordering::Release);
    assert_eq!(next(&mut session, now), Event::Object);

    let options = Options {
        eye_height: 1.25,
        observe: Some(([8, 2, 8], 300)),
        ..reconnect_options()
    };
    let swing = zipped(&[0x0a]);
    let hit = [swing.clone(), zipped(&[0x02, 0xac, 0x02, 1])].concat();
    let mut start = writes.lock().unwrap().len();
    let mut capture = |session: &mut Viewport<_>| {
        session
            .window_event(window, &WindowEvent::Focused(true))
            .unwrap();
        session.set_captured(true).unwrap();
        assert!(session.is_captured());
        let (_, frame) = settle(&mut gpu, session, now, &options);
        assert!(frame.observation.is_some());
        assert_eq!(sample(session, now), Step::Pending);
    };

    // Test every split, including the boundary after swing has flushed
    // and before the peer accepts the first attack byte.
    for accepted in 0..hit.len() {
        capture(&mut session);
        assert_eq!(writes.lock().unwrap().len(), start);
        account.remaining.set(Some(accepted));
        primary::click(&mut session, now);
        assert_eq!(account.remaining.get(), None, "prefix {accepted}");
        assert_eq!(writes.lock().unwrap()[start..], hit[..accepted]);
        session
            .window_event(window, &WindowEvent::Focused(false))
            .unwrap();
        account.remaining.set(Some(usize::MAX));
        assert_eq!(sample(&mut session, now), Step::Pending);
        let expected = if accepted == 0 {
            0
        } else if accepted <= swing.len() {
            swing.len()
        } else {
            hit.len()
        };
        assert_eq!(
            writes.lock().unwrap()[start..],
            hit[..expected],
            "prefix {accepted}"
        );
        start += expected;
    }

    // Keep focus while a wall appears between the two frames. Restoring
    // write capacity must not send the now obstructed attack.
    capture(&mut session);
    account.remaining.set(Some(swing.len()));
    primary::click(&mut session, now);
    assert_eq!(account.remaining.get(), None);
    phase.store(2, Ordering::Release);
    assert_eq!(next(&mut session, now), Event::Terrain);
    account.remaining.set(Some(usize::MAX));
    assert_eq!(sample(&mut session, now), Step::Pending);
    assert_eq!(writes.lock().unwrap()[start..], swing);
    session.close().unwrap();
}
