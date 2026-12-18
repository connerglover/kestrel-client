//! Protocol 47 online-mode handoff. Only the trusted host can supply the
//! approved account service. There is no live service implementation yet.
//! <https://c4k3.github.io/wiki.vg/Protocol_Encryption.html>
mod status;
pub use status::check_local_status;

use crate::{Error, exchange, protected::Protected, transport::Pump};
use kestrel_protocol::{
    admission::{self, ExpectedProfile},
    login::{self, LoginStart},
};
use kestrel_scene::session::Scene;
use std::{
    io::{self, Read, Write},
    net::{Ipv4Addr, SocketAddr, TcpStream},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

pub(crate) const LOCAL: SocketAddr =
    SocketAddr::V4(std::net::SocketAddrV4::new(Ipv4Addr::LOCALHOST, 25565));

/// A worker can observe host cancellation but cannot clear it.
#[derive(Clone, Default)]
pub struct Cancellation(Option<Arc<AtomicBool>>);
impl Cancellation {
    pub(crate) fn from_flag(flag: Arc<AtomicBool>) -> Self {
        Self(Some(flag))
    }

    pub fn cancelled(&self) -> bool {
        self.0
            .as_ref()
            .is_some_and(|flag| flag.load(Ordering::Acquire))
    }
}

/// Identity of the selected entitled player. Tokens stay in the service.
pub struct Player {
    pub uuid: [u8; 16],
    pub name: String,
}

/// Trusted host contract. Never implement on a plugin, UI or theme.
/// All calls must respect the same monotonic deadline and account selection.
pub trait Account {
    type Channel: LocalStream;
    fn set_cancellation(&mut self, _: Cancellation) {}
    /// Capture the selected identity's revocation token before authorization.
    /// Replacing the selection must revoke the old token, even during login.
    fn selection_cancellation(&self) -> Cancellation {
        Cancellation::default()
    }
    /// Retire any outstanding approval and session on a failed handshake.
    /// Stateful accounts must implement this even if the caller retains them.
    fn abort_login(&mut self) {}
    /// Check owner consent, isolated server, application approval, valid
    /// Microsoft session, ownership and selected Java profile before dialing.
    fn authorize(&mut self, deadline: Instant) -> Result<Player, Error>;
    /// A shorter grant must bound the wire handshake as well as service calls.
    fn login_expiry(&self) -> Option<Instant> {
        None
    }
    /// Open a fresh authorized connection. Never reuse a status connection.
    fn open(&mut self, endpoint: SocketAddr, deadline: Instant) -> Result<Self::Channel, Error>;
    /// Succeed only on confirmed game-service join for this exact profile
    /// and signed server hash. No retries under another account.
    fn join(&mut self, player: &Player, hash: &str, deadline: Instant) -> Result<(), Error>;
}

pub trait LocalStream: Read + Write {
    fn peer(&self) -> io::Result<SocketAddr>;
    fn set_limit(&mut self, remaining: std::time::Duration) -> io::Result<()>;
    fn start_play(&mut self) -> io::Result<()>;
}

impl LocalStream for TcpStream {
    fn peer(&self) -> io::Result<SocketAddr> {
        self.peer_addr()
    }
    fn set_limit(&mut self, remaining: std::time::Duration) -> io::Result<()> {
        self.set_read_timeout(Some(remaining))?;
        self.set_write_timeout(Some(remaining))
    }
    fn start_play(&mut self) -> io::Result<()> {
        self.set_nonblocking(true)?;
        self.set_nodelay(true)
    }
}

// A socket's per-operation timeout alone allows a slow sender to keep the
// handshake open indefinitely. Recompute the remaining time on each transfer.
struct Channel<T> {
    inner: T,
    deadline: Option<Instant>,
    cancel: Option<[Cancellation; 2]>,
}
impl<T: LocalStream> Channel<T> {
    fn remaining(&self, until: Instant) -> io::Result<Duration> {
        if self
            .cancel
            .as_ref()
            .is_some_and(|tokens| tokens.iter().any(Cancellation::cancelled))
        {
            return Err(io::ErrorKind::ConnectionAborted.into());
        }
        let left = until.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(io::ErrorKind::TimedOut.into());
        }
        Ok(left)
    }

    fn bound(&mut self) -> io::Result<()> {
        if let Some(until) = self.deadline {
            let left = self.remaining(until)?;
            self.inner.set_limit(left)?;
            // Configuring the stream can itself outlast the login attempt.
            self.remaining(until)?;
        }
        Ok(())
    }

    fn enter_play(&mut self) -> Result<(), Error> {
        let deadline = self.deadline.ok_or(Error::Closed)?;
        let [worker, selection] = self.cancel.as_ref().ok_or(Error::Closed)?;
        check_login(deadline, worker, selection)?;
        self.inner
            .start_play()
            .map_err(kestrel_protocol::Error::from)?;
        // A selection can change while the adapter switches to nonblocking I/O.
        check_login(deadline, worker, selection)?;
        self.deadline = None;
        self.cancel = None;
        Ok(())
    }
}
impl<T: LocalStream> Read for Channel<T> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.bound()?;
        self.inner.read(buf)
    }
}
impl<T: LocalStream> Write for Channel<T> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.bound()?;
        self.inner.write(buf)
    }
    fn flush(&mut self) -> io::Result<()> {
        self.bound()?;
        self.inner.flush()
    }
}

pub(crate) fn check_login(
    deadline: Instant,
    worker: &Cancellation,
    selection: &Cancellation,
) -> Result<(), Error> {
    if selection.cancelled() {
        return Err(Error::Closed);
    }
    guard(deadline, &worker.0)
}

fn guard(end: Instant, cancel: &Option<Arc<AtomicBool>>) -> Result<(), Error> {
    if cancel
        .as_ref()
        .is_some_and(|flag| flag.load(Ordering::Acquire))
    {
        Err(Error::Closed)
    } else if Instant::now() >= end {
        Err(Error::Timeout)
    } else {
        Ok(())
    }
}

/// Run off the render thread. The first Join Game packet, actual spawn and
/// a rendered world still have to be observed after this returns.
pub fn login_local<A: Account>(
    scene: &mut Scene,
    service: &mut A,
    deadline: Instant,
) -> Result<Pump<impl Read + Write + use<A>>, Error> {
    login_until(scene, service, deadline, None)
}

/// Recheck cancellation between account operations and individual transfers.
/// Already executing service calls remain subject to the original deadline.
pub(crate) fn login_until<A: Account>(
    scene: &mut Scene,
    service: &mut A,
    deadline: Instant,
    cancel: Option<Arc<AtomicBool>>,
) -> Result<Pump<impl Read + Write + use<A>>, Error> {
    let worker = cancel.map(Cancellation::from_flag).unwrap_or_default();
    let selection = service.selection_cancellation();
    login_until_with_selection(scene, service, deadline, worker, selection).map(|(pump, _)| pump)
}

/// The viewport must retain both tokens and the narrowed deadline through
/// publication. The account may already have consumed the grant by then.
pub(crate) fn login_until_with_selection<A: Account>(
    scene: &mut Scene,
    service: &mut A,
    deadline: Instant,
    worker: Cancellation,
    selection: Cancellation,
) -> Result<(Pump<impl Read + Write + use<A>>, Instant), Error> {
    // The caller can keep the account after the stream is dropped. An early
    // wire failure must retire the approval even when join was never reached.
    handshake(scene, service, deadline, worker, selection).inspect_err(|_| service.abort_login())
}

fn handshake<A: Account>(
    scene: &mut Scene,
    service: &mut A,
    deadline: Instant,
    worker: Cancellation,
    selection: Cancellation,
) -> Result<(Pump<impl Read + Write + use<A>>, Instant), Error> {
    check_login(deadline, &worker, &selection)?;
    service.set_cancellation(worker.clone());
    check_login(deadline, &worker, &selection)?;
    let player = service.authorize(deadline)?;
    check_login(deadline, &worker, &selection)?;
    let deadline = service
        .login_expiry()
        .map_or(deadline, |expiry| deadline.min(expiry));
    let profile = ExpectedProfile::new(player.uuid, &player.name)?;
    let start = LoginStart::new(&player.name)?;
    check_login(deadline, &worker, &selection)?;
    let inner = service.open(LOCAL, deadline)?;
    check_login(deadline, &worker, &selection)?;
    if inner.peer().map_err(kestrel_protocol::Error::from)? != LOCAL {
        return Err(Error::Authorization);
    }
    let mut stream = Channel {
        inner,
        deadline: Some(deadline),
        cancel: Some([worker.clone(), selection.clone()]),
    };
    stream
        .write_all(start.bytes())
        .map_err(kestrel_protocol::Error::from)?;
    stream.flush().map_err(kestrel_protocol::Error::from)?;
    let login::Reply::Challenge(challenge) = start.read_response(&mut stream)? else {
        return Err(Error::Closed);
    };
    check_login(deadline, &worker, &selection)?;
    let prepared = exchange::prepare(challenge)?;
    check_login(deadline, &worker, &selection)?;
    service.join(&player, &prepared.server_hash, deadline)?;
    check_login(deadline, &worker, &selection)?;
    stream
        .write_all(&prepared.response)
        .map_err(kestrel_protocol::Error::from)?;
    stream.flush().map_err(kestrel_protocol::Error::from)?;
    let mut protected = Protected::new(stream, &prepared.secret);
    drop(prepared);
    let admission::Reply::ProfileMatched(framing) = profile.read_reply(&mut protected)? else {
        return Err(Error::Closed);
    };
    protected.inner_mut().enter_play()?;
    check_login(deadline, &worker, &selection)?;
    Ok((
        Pump::start(scene, protected, framing, Instant::now()),
        deadline,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Interrupted(Option<Arc<AtomicBool>>);

    impl LocalStream for Interrupted {
        fn peer(&self) -> io::Result<SocketAddr> {
            Ok(LOCAL)
        }

        fn set_limit(&mut self, remaining: Duration) -> io::Result<()> {
            if let Some(cancel) = &self.0 {
                cancel.store(true, Ordering::Release);
            } else {
                std::thread::sleep(remaining);
            }
            Ok(())
        }

        fn start_play(&mut self) -> io::Result<()> {
            self.0.as_ref().unwrap().store(true, Ordering::Release);
            Ok(())
        }
    }

    impl Read for Interrupted {
        fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
            panic!("read after interruption")
        }
    }

    impl Write for Interrupted {
        fn write(&mut self, _: &[u8]) -> io::Result<usize> {
            panic!("write after interruption")
        }

        fn flush(&mut self) -> io::Result<()> {
            panic!("flush after interruption")
        }
    }

    fn interrupted(revoke: usize) -> Channel<Interrupted> {
        let flags = [
            Arc::new(AtomicBool::new(false)),
            Arc::new(AtomicBool::new(false)),
        ];
        Channel {
            inner: Interrupted(Some(flags[revoke].clone())),
            deadline: Some(Instant::now() + Duration::from_secs(5)),
            cancel: Some(flags.map(Cancellation::from_flag)),
        }
    }

    #[test]
    fn cancellation_during_set_limit_prevents_each_transfer() {
        for revoke in 0..2 {
            let aborted = io::ErrorKind::ConnectionAborted;
            assert_eq!(
                interrupted(revoke).read(&mut [0]).unwrap_err().kind(),
                aborted
            );
            assert_eq!(interrupted(revoke).write(&[1]).unwrap_err().kind(), aborted);
            assert_eq!(interrupted(revoke).flush().unwrap_err().kind(), aborted);
        }
    }

    #[test]
    fn either_cancellation_during_start_play_blocks_the_handoff() {
        for revoke in 0..2 {
            let mut channel = interrupted(revoke);
            assert_eq!(channel.enter_play(), Err(Error::Closed));
            let flags = channel.cancel.as_ref().unwrap();
            assert!(flags[revoke].cancelled());
            assert!(!flags[1 - revoke].cancelled());
            assert_eq!(
                channel.flush().unwrap_err().kind(),
                io::ErrorKind::ConnectionAborted
            );
        }
    }

    #[test]
    fn expiry_during_set_limit_prevents_transfer() {
        let mut channel = Channel {
            inner: Interrupted(None),
            deadline: Some(Instant::now() + Duration::from_millis(25)),
            cancel: None,
        };
        assert_eq!(channel.flush().unwrap_err().kind(), io::ErrorKind::TimedOut);
    }

    #[derive(Clone, Copy, PartialEq)]
    enum Revoke {
        BeforeLogin,
        Authorize,
        SetLimit,
    }

    struct SwitchingAccount {
        revoke: Revoke,
        selected: Arc<AtomicBool>,
        worker: Option<Cancellation>,
        authorized: bool,
        aborted: bool,
    }

    impl Account for SwitchingAccount {
        type Channel = Interrupted;

        fn selection_cancellation(&self) -> Cancellation {
            Cancellation::from_flag(self.selected.clone())
        }

        fn set_cancellation(&mut self, worker: Cancellation) {
            self.worker = Some(worker);
        }

        fn abort_login(&mut self) {
            assert!(!self.aborted);
            self.aborted = true;
        }

        fn authorize(&mut self, _: Instant) -> Result<Player, Error> {
            self.authorized = true;
            // A newly selected profile has a fresh, valid token. Re-reading
            // selection_cancellation here would lose the earlier revocation.
            if self.revoke == Revoke::Authorize {
                self.selected.store(true, Ordering::Release);
                self.selected = Arc::new(AtomicBool::new(false));
            }
            assert!(!self.worker.as_ref().unwrap().cancelled());
            Ok(Player {
                uuid: [1; 16],
                name: "Login_Test".into(),
            })
        }

        fn open(&mut self, _: SocketAddr, _: Instant) -> Result<Self::Channel, Error> {
            assert!(self.revoke == Revoke::SetLimit);
            Ok(Interrupted(Some(self.selected.clone())))
        }

        fn join(&mut self, _: &Player, _: &str, _: Instant) -> Result<(), Error> {
            panic!("joined after a selection change")
        }
    }

    #[test]
    #[ignore = "requires wgpu"]
    fn gpu_selection_revocation_preserves_the_scene_and_aborts_once() {
        use kestrel_studio::capture::{FORMAT, Offscreen};
        let gpu = Offscreen::rgba8(true).unwrap();
        let mut scene = Scene::new(gpu.device(), FORMAT, 1, [[0; 4]; 256]);
        let epoch = scene.epoch();
        for revoke in [Revoke::BeforeLogin, Revoke::Authorize, Revoke::SetLimit] {
            let mut account = SwitchingAccount {
                revoke,
                selected: Arc::new(AtomicBool::new(revoke == Revoke::BeforeLogin)),
                worker: None,
                authorized: false,
                aborted: false,
            };
            let worker = Arc::new(AtomicBool::new(false));
            let until = Instant::now() + Duration::from_secs(5);
            let result = login_until(&mut scene, &mut account, until, Some(worker.clone()));
            let expected = match revoke {
                Revoke::SetLimit => Error::Wire(kestrel_protocol::Error::Io(
                    io::ErrorKind::ConnectionAborted,
                )),
                _ => Error::Closed,
            };
            assert_eq!(result.err(), Some(expected));
            assert!(account.aborted);
            assert_eq!(account.authorized, revoke != Revoke::BeforeLogin);
            assert!(scene.is_current(&epoch));
            assert!(!worker.load(Ordering::Acquire));
            if revoke != Revoke::BeforeLogin {
                worker.store(true, Ordering::Release);
                assert!(account.worker.unwrap().cancelled());
                assert_eq!(
                    account.selected.load(Ordering::Acquire),
                    revoke == Revoke::SetLimit
                );
            }
        }
    }
}
