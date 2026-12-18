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
    /// Report the current grant expiry after authorize, open and join, even
    /// after consuming the session. Shorter grants bound I/O and delivery.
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
    /// Return true after switching to nonblocking login I/O. Blocking
    /// adapters may report WouldBlock for an expired operation timeout.
    fn prepare_login(&mut self) -> io::Result<bool> {
        Ok(false)
    }
    fn set_limit(&mut self, remaining: std::time::Duration) -> io::Result<()>;
    fn start_play(&mut self) -> io::Result<()>;
}

impl LocalStream for TcpStream {
    fn peer(&self) -> io::Result<SocketAddr> {
        self.peer_addr()
    }
    fn prepare_login(&mut self) -> io::Result<bool> {
        self.set_nonblocking(true)?;
        Ok(true)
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

struct LoginIo {
    tokens: [Cancellation; 2],
    nonblocking: bool,
}

// A socket's per-operation timeout alone allows a slow sender to keep the
// handshake open indefinitely. Recompute the remaining time on each transfer.
struct Channel<T> {
    inner: T,
    deadline: Option<Instant>,
    cancel: Option<LoginIo>,
}
impl<T: LocalStream> Channel<T> {
    fn login(mut inner: T, until: Instant, tokens: [Cancellation; 2]) -> Result<Self, Error> {
        let peer = inner.peer();
        let [worker, selection] = &tokens;
        check_login(until, worker, selection)?;
        if peer.map_err(kestrel_protocol::Error::from)? != LOCAL {
            return Err(Error::Authorization);
        }
        let prepared = inner.prepare_login();
        check_login(until, worker, selection)?;
        let nonblocking = prepared.map_err(kestrel_protocol::Error::from)?;
        Ok(Self {
            inner,
            deadline: Some(until),
            cancel: Some(LoginIo {
                tokens,
                nonblocking,
            }),
        })
    }

    fn remaining(&self, until: Instant) -> io::Result<Duration> {
        if self
            .cancel
            .as_ref()
            .is_some_and(|login| login.tokens.iter().any(Cancellation::cancelled))
        {
            return Err(io::ErrorKind::ConnectionAborted.into());
        }
        let left = until.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(io::ErrorKind::TimedOut.into());
        }
        Ok(left)
    }

    fn transfer<R>(&mut self, mut operation: impl FnMut(&mut T) -> io::Result<R>) -> io::Result<R> {
        let Some(until) = self.deadline else {
            // Play is already nonblocking. The frame scheduler owns retries.
            return operation(&mut self.inner);
        };
        loop {
            let left = self.remaining(until)?;
            let configured = self.inner.set_limit(left);
            // Configuring the stream can itself outlast the login attempt.
            self.remaining(until)?;
            configured?;
            let result = operation(&mut self.inner);
            // Status is a single blocking exchange with its own timeout.
            let (Some(login), Err(error)) = (&self.cancel, &result) else {
                return result;
            };
            let left = self.remaining(until)?;
            if !login.nonblocking
                || !matches!(
                    error.kind(),
                    io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted
                )
            {
                return result;
            }
            // Retry only an unaccepted transfer, never a frame or its
            // previously accepted prefix. The original deadline still applies.
            std::thread::sleep(left.min(Duration::from_millis(2)));
        }
    }

    fn enter_play(&mut self) -> Result<(), Error> {
        let deadline = self.deadline.ok_or(Error::Closed)?;
        let [worker, selection] = &self.cancel.as_ref().ok_or(Error::Closed)?.tokens;
        check_login(deadline, worker, selection)?;
        let started = self.inner.start_play();
        // A selection can change while the adapter switches to nonblocking I/O.
        check_login(deadline, worker, selection)?;
        started.map_err(kestrel_protocol::Error::from)?;
        self.deadline = None;
        self.cancel = None;
        Ok(())
    }
}
impl<T: LocalStream> Read for Channel<T> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.transfer(|inner| inner.read(buf))
    }
}
impl<T: LocalStream> Write for Channel<T> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.transfer(|inner| inner.write(buf))
    }
    fn flush(&mut self) -> io::Result<()> {
        self.transfer(Write::flush)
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
/// Each call must respect the shortest deadline established so far.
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
    let checked_deadline = |deadline: Instant, expiry: Option<Instant>| -> Result<Instant, Error> {
        let deadline = deadline.min(expiry.unwrap_or(deadline));
        check_login(deadline, &worker, &selection)?;
        Ok(deadline)
    };
    check_login(deadline, &worker, &selection)?;
    service.set_cancellation(worker.clone());
    check_login(deadline, &worker, &selection)?;
    let player = service.authorize(deadline)?;
    let deadline = checked_deadline(deadline, service.login_expiry())?;
    let profile = ExpectedProfile::new(player.uuid, &player.name)?;
    let start = LoginStart::new(&player.name)?;
    check_login(deadline, &worker, &selection)?;
    let inner = service.open(LOCAL, deadline)?;
    let deadline = checked_deadline(deadline, service.login_expiry())?;
    let mut stream = Channel::login(inner, deadline, [worker.clone(), selection.clone()])?;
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
    let deadline = checked_deadline(deadline, service.login_expiry())?;
    stream.deadline = Some(deadline);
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
    use std::{collections::VecDeque, io::ErrorKind};

    #[derive(Default)]
    struct Script {
        transfers: VecDeque<Result<(), ErrorKind>>,
        peer: Option<Result<SocketAddr, ErrorKind>>,
        revoke: Option<Arc<AtomicBool>>,
        limits: Vec<Duration>,
        sent: Vec<u8>,
        next: u8,
    }

    impl Script {
        fn attempt(&mut self) -> io::Result<()> {
            if let Some(flag) = self.revoke.take() {
                flag.store(true, Ordering::Release);
            }
            self.transfers
                .pop_front()
                .expect("unexpected retry")
                .map_err(Into::into)
        }
    }

    impl LocalStream for Script {
        fn peer(&self) -> io::Result<SocketAddr> {
            if let Some(flag) = &self.revoke {
                flag.store(true, Ordering::Release);
            }
            self.peer.unwrap_or(Ok(LOCAL)).map_err(Into::into)
        }
        fn prepare_login(&mut self) -> io::Result<bool> {
            Ok(true)
        }
        fn set_limit(&mut self, left: Duration) -> io::Result<()> {
            self.limits.push(left);
            Ok(())
        }
        fn start_play(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    impl Read for Script {
        fn read(&mut self, bytes: &mut [u8]) -> io::Result<usize> {
            self.attempt()?;
            self.next += 1;
            bytes[0] = self.next;
            Ok(1)
        }
    }

    impl Write for Script {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            self.attempt()?;
            self.sent.push(bytes[0]);
            Ok(1)
        }
        fn flush(&mut self) -> io::Result<()> {
            self.attempt()
        }
    }

    fn scripted<const N: usize>(transfers: [Result<(), ErrorKind>; N]) -> Channel<Script> {
        Channel::login(
            Script {
                transfers: transfers.into(),
                ..Script::default()
            },
            Instant::now() + Duration::from_secs(5),
            Default::default(),
        )
        .unwrap()
    }

    #[test]
    fn cancellation_and_expiry_take_precedence_over_peer_failures() {
        let wrong = SocketAddr::from(([127, 0, 0, 1], 25566));
        for peer in [Ok(wrong), Err(ErrorKind::NotConnected)] {
            let stream = |revoke| Script {
                peer: Some(peer),
                revoke,
                ..Script::default()
            };
            let until = Instant::now() + Duration::from_secs(5);
            let active = Channel::login(stream(None), until, Default::default());
            let expected = match peer {
                Ok(_) => Error::Authorization,
                Err(kind) => Error::Wire(kestrel_protocol::Error::Io(kind)),
            };
            assert_eq!(active.err(), Some(expected));
            for index in 0..2 {
                let flag = Arc::new(AtomicBool::new(false));
                let mut tokens = [Cancellation::default(), Cancellation::default()];
                tokens[index] = Cancellation::from_flag(flag.clone());
                let result = Channel::login(stream(Some(flag)), until, tokens);
                assert_eq!(result.err(), Some(Error::Closed));
            }
            let expired = Channel::login(stream(None), Instant::now(), Default::default());
            assert_eq!(expired.err(), Some(Error::Timeout));
        }
    }

    #[test]
    fn login_retries_only_unaccepted_bytes_within_the_original_budget() {
        let blocked = Err(ErrorKind::WouldBlock);
        let mut channel = scripted([
            Ok(()),
            blocked,
            Ok(()),
            Ok(()),
            blocked,
            Ok(()),
            blocked,
            Err(ErrorKind::Interrupted),
            Ok(()),
        ]);
        let mut bytes = [0; 2];
        channel.read_exact(&mut bytes).unwrap();
        assert_eq!(bytes, [1, 2]);
        channel.write_all(&[3, 4]).unwrap();
        channel.flush().unwrap();
        assert_eq!(channel.inner.sent, [3, 4]);
        assert!(channel.inner.transfers.is_empty());
        let limits = &channel.inner.limits;
        assert_eq!(limits.len(), 9);
        assert!(limits.windows(2).all(|pair| pair[0] >= pair[1]));
        assert!(limits[8] < limits[0]);
    }

    #[test]
    fn repeated_login_stalls_expire_without_sending_bytes() {
        let mut channel = scripted([Err(ErrorKind::WouldBlock); 64]);
        channel.deadline = Some(Instant::now() + Duration::from_millis(20));
        assert_eq!(channel.write(&[1]).unwrap_err().kind(), ErrorKind::TimedOut);
        assert!(channel.inner.sent.is_empty());
    }

    #[test]
    fn either_revocation_stops_blocked_login_io_before_any_retry() {
        for index in 0..2 {
            let stalled = || {
                let mut channel = scripted([Err(ErrorKind::WouldBlock)]);
                let flag = Arc::new(AtomicBool::new(false));
                channel.cancel.as_mut().unwrap().tokens[index] =
                    Cancellation::from_flag(flag.clone());
                channel.inner.revoke = Some(flag);
                channel
            };
            let aborted = ErrorKind::ConnectionAborted;
            assert_eq!(stalled().read(&mut [0]).unwrap_err().kind(), aborted);
            assert_eq!(stalled().write(&[1]).unwrap_err().kind(), aborted);
            assert_eq!(stalled().flush().unwrap_err().kind(), aborted);
        }
    }

    #[test]
    fn terminal_errors_status_and_play_are_not_retried() {
        for error in [ErrorKind::TimedOut, ErrorKind::ConnectionReset] {
            let mut login = scripted([Err(error)]);
            assert_eq!(login.read(&mut [0]).unwrap_err().kind(), error);
        }
        let mut blocking = scripted([Err(ErrorKind::WouldBlock)]);
        blocking.cancel.as_mut().unwrap().nonblocking = false;
        assert_eq!(
            blocking.read(&mut [0]).unwrap_err().kind(),
            ErrorKind::WouldBlock
        );
        let mut status = scripted([Err(ErrorKind::WouldBlock)]);
        status.cancel = None;
        assert_eq!(status.flush().unwrap_err().kind(), ErrorKind::WouldBlock);
        assert_eq!(status.inner.limits.len(), 1);

        let mut play = scripted([Err(ErrorKind::WouldBlock), Err(ErrorKind::Interrupted)]);
        play.enter_play().unwrap();
        assert_eq!(
            play.read(&mut [0]).unwrap_err().kind(),
            ErrorKind::WouldBlock
        );
        assert_eq!(play.write(&[1]).unwrap_err().kind(), ErrorKind::Interrupted);
        assert!(play.inner.limits.is_empty());
    }

    struct Interrupted {
        cancel: Option<Arc<AtomicBool>>,
        prepared: bool,
        fail: bool,
    }

    impl LocalStream for Interrupted {
        fn peer(&self) -> io::Result<SocketAddr> {
            Ok(LOCAL)
        }

        fn prepare_login(&mut self) -> io::Result<bool> {
            assert!(!self.prepared);
            self.prepared = true;
            if self.fail {
                self.cancel.as_ref().unwrap().store(true, Ordering::Release);
                return Err(ErrorKind::NotConnected.into());
            }
            Ok(false)
        }

        fn set_limit(&mut self, remaining: Duration) -> io::Result<()> {
            assert!(self.prepared);
            if let Some(cancel) = &self.cancel {
                cancel.store(true, Ordering::Release);
            } else {
                std::thread::sleep(remaining);
            }
            if self.fail {
                return Err(ErrorKind::NotConnected.into());
            }
            Ok(())
        }

        fn start_play(&mut self) -> io::Result<()> {
            self.cancel.as_ref().unwrap().store(true, Ordering::Release);
            if self.fail {
                return Err(ErrorKind::NotConnected.into());
            }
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
        Channel::login(
            Interrupted {
                cancel: Some(flags[revoke].clone()),
                prepared: false,
                fail: false,
            },
            Instant::now() + Duration::from_secs(5),
            flags.map(Cancellation::from_flag),
        )
        .unwrap()
    }

    #[test]
    fn revocation_supersedes_setup_errors() {
        for revoke in 0..2 {
            let mut setup = interrupted(revoke);
            setup.inner.fail = true;
            setup.inner.prepared = false;
            let result = Channel::login(
                setup.inner,
                setup.deadline.unwrap(),
                setup.cancel.unwrap().tokens,
            );
            assert_eq!(result.err(), Some(Error::Closed));
            let mut transfer = interrupted(revoke);
            transfer.inner.fail = true;
            assert_eq!(
                transfer.flush().unwrap_err().kind(),
                ErrorKind::ConnectionAborted
            );
            let mut play = interrupted(revoke);
            play.inner.fail = true;
            assert_eq!(play.enter_play(), Err(Error::Closed));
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
            let flags = &channel.cancel.as_ref().unwrap().tokens;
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
            inner: Interrupted {
                cancel: None,
                prepared: true,
                fail: false,
            },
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
            Ok(Interrupted {
                fail: false,
                cancel: Some(self.selected.clone()),
                prepared: false,
            })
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
