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
    cancel: Option<Arc<AtomicBool>>,
}
impl<T: LocalStream> Channel<T> {
    fn remaining(&self, until: Instant) -> io::Result<Duration> {
        if self
            .cancel
            .as_ref()
            .is_some_and(|flag| flag.load(Ordering::Acquire))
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
    // The caller can keep the account after the stream is dropped. An early
    // wire failure must retire the approval even when join was never reached.
    handshake(scene, service, deadline, cancel).inspect_err(|_| service.abort_login())
}

fn handshake<A: Account>(
    scene: &mut Scene,
    service: &mut A,
    deadline: Instant,
    cancel: Option<Arc<AtomicBool>>,
) -> Result<Pump<impl Read + Write + use<A>>, Error> {
    guard(deadline, &cancel)?;
    service.set_cancellation(Cancellation(cancel.clone()));
    let player = service.authorize(deadline)?;
    let deadline = service
        .login_expiry()
        .map_or(deadline, |expiry| deadline.min(expiry));
    let profile = ExpectedProfile::new(player.uuid, &player.name)?;
    let start = LoginStart::new(&player.name)?;
    guard(deadline, &cancel)?;
    let inner = service.open(LOCAL, deadline)?;
    guard(deadline, &cancel)?;
    if inner.peer().map_err(kestrel_protocol::Error::from)? != LOCAL {
        return Err(Error::Authorization);
    }
    let mut stream = Channel {
        inner,
        deadline: Some(deadline),
        cancel: cancel.clone(),
    };
    stream
        .write_all(start.bytes())
        .map_err(kestrel_protocol::Error::from)?;
    stream.flush().map_err(kestrel_protocol::Error::from)?;
    let login::Reply::Challenge(challenge) = start.read_response(&mut stream)? else {
        return Err(Error::Closed);
    };
    let prepared = exchange::prepare(challenge)?;
    guard(deadline, &cancel)?;
    service.join(&player, &prepared.server_hash, deadline)?;
    guard(deadline, &cancel)?;
    stream
        .write_all(&prepared.response)
        .map_err(kestrel_protocol::Error::from)?;
    stream.flush().map_err(kestrel_protocol::Error::from)?;
    let mut protected = Protected::new(stream, &prepared.secret);
    drop(prepared);
    let admission::Reply::ProfileMatched(framing) = profile.read_reply(&mut protected)? else {
        return Err(Error::Closed);
    };
    guard(deadline, &cancel)?;
    let channel = protected.inner_mut();
    channel
        .inner
        .start_play()
        .map_err(kestrel_protocol::Error::from)?;
    channel.deadline = None;
    channel.cancel = None;
    guard(deadline, &cancel)?;
    Ok(Pump::start(scene, protected, framing, Instant::now()))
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
            panic!("interrupted login entered play")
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

    #[test]
    fn cancellation_during_set_limit_prevents_each_transfer() {
        let channel = || {
            let flag = Arc::new(AtomicBool::new(false));
            Channel {
                inner: Interrupted(Some(flag.clone())),
                deadline: Some(Instant::now() + Duration::from_secs(5)),
                cancel: Some(flag),
            }
        };
        let aborted = io::ErrorKind::ConnectionAborted;
        assert_eq!(channel().read(&mut [0]).unwrap_err().kind(), aborted);
        assert_eq!(channel().write(&[1]).unwrap_err().kind(), aborted);
        assert_eq!(channel().flush().unwrap_err().kind(), aborted);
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
}
