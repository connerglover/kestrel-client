//! The scripted account can shorten a grant during either service call.
use super::{
    Account, Channel, Duration, Error, Harness, Instant, Mode, Player, Read, Service, SocketAddr,
    Write, fixture_service, io, login_local,
};
use kestrel_client::online::LocalStream;
use kestrel_protocol::login::LoginStart;
use std::{cell::Cell, rc::Rc};

const RESPONSE_BUDGET: Duration = Duration::from_secs(15);

// Channel clears Login Start on flush. Count even partially accepted writes
// across that boundary so a late timeout cannot hide a disclosure.
struct Counted {
    inner: Channel,
    sent: Rc<Cell<usize>>,
    before_join: Instant,
    limit: Option<Duration>,
}

impl Read for Counted {
    fn read(&mut self, bytes: &mut [u8]) -> io::Result<usize> {
        self.limit = None;
        self.inner.read(bytes)
    }
}

impl Write for Counted {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if self.inner.flushes == 1 {
            // Even at write time the old deadline must still have more
            // time left than the entire new grant. A stall cannot mask it.
            assert!(self.before_join.saturating_duration_since(Instant::now()) > RESPONSE_BUDGET);
            let limit = self
                .limit
                .take()
                .expect("missing encryption response limit");
            assert!(limit <= RESPONSE_BUDGET, "stale response limit {limit:?}");
        }
        let n = self.inner.write(bytes)?;
        self.sent.set(self.sent.get() + n);
        Ok(n)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.limit = None;
        self.inner.flush()
    }
}

impl LocalStream for Counted {
    fn peer(&self) -> io::Result<SocketAddr> {
        self.inner.peer()
    }

    fn set_limit(&mut self, remaining: Duration) -> io::Result<()> {
        self.limit = Some(remaining);
        self.inner.set_limit(remaining)
    }

    fn start_play(&mut self) -> io::Result<()> {
        self.inner.start_play()
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Expire {
    Open,
    Join,
    Never,
}

struct Grant {
    service: Service,
    expire: Expire,
    until: Instant,
    sent: Rc<Cell<usize>>,
}

impl Account for Grant {
    type Channel = Counted;

    fn authorize(&mut self, deadline: Instant) -> Result<Player, Error> {
        self.service.authorize(deadline)
    }

    fn login_expiry(&self) -> Option<Instant> {
        Some(self.until)
    }

    fn open(&mut self, endpoint: SocketAddr, deadline: Instant) -> Result<Counted, Error> {
        assert_eq!(deadline, self.until);
        let inner = self.service.open(endpoint, deadline)?;
        self.until = if self.expire == Expire::Open {
            Instant::now()
        } else {
            deadline - Duration::from_secs(5)
        };
        Ok(Counted {
            inner,
            sent: self.sent.clone(),
            before_join: self.until,
            limit: None,
        })
    }

    fn join(&mut self, player: &Player, hash: &str, deadline: Instant) -> Result<(), Error> {
        assert_eq!(deadline, self.until);
        self.service.join(player, hash, deadline)?;
        self.until = if self.expire == Expire::Join {
            Instant::now()
        } else {
            Instant::now() + RESPONSE_BUDGET
        };
        Ok(())
    }

    fn abort_login(&mut self) {
        self.service.abort_login();
    }
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_login_expiry_after_open_or_join_blocks_the_next_write() {
    let mut h = Harness::new(true);
    let epoch = h.scene.epoch();
    let start_len = LoginStart::new(super::NAME).unwrap().bytes().len();
    for expire in [Expire::Open, Expire::Join, Expire::Never] {
        let mut grant = Grant {
            service: fixture_service(Mode::Accept(0)),
            expire,
            until: Instant::now() + Duration::from_secs(60),
            sent: Rc::default(),
        };
        let deadline = grant.until + Duration::from_secs(5);
        let result = login_local(&mut h.scene, &mut grant, deadline);
        assert_eq!(grant.service.opens, 1);
        assert_eq!(grant.service.joins, usize::from(expire != Expire::Open));
        if expire == Expire::Never {
            let _pump = result.unwrap();
            assert_eq!(grant.service.aborts, 0);
            assert!(grant.sent.get() > start_len);
            assert!(!h.scene.is_current(&epoch));
        } else {
            assert_eq!(result.err(), Some(Error::Timeout), "{expire:?}");
            assert_eq!(grant.service.aborts, 1);
            let expected = if expire == Expire::Open { 0 } else { start_len };
            assert_eq!(grant.sent.get(), expected, "{expire:?}");
            assert!(h.scene.is_current(&epoch));
        }
    }
}
