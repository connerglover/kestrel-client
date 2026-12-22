//! A single reviewed browser handoff on the trusted sign-in worker.
mod io;
#[cfg(test)]
mod tests;
#[cfg(test)]
pub(super) use tests::{fixture_callback, fixture_launch};

use super::{Failure, Limit, loopback};
use std::{
    io::{ErrorKind, Read, Write},
    net::{IpAddr, Ipv4Addr, SocketAddr},
    thread,
    time::{Duration, Instant},
};
use zeroize::Zeroizing;

/// Borrowed request constructed only after application review. The URL
/// contains challenge state. Never display, persist or log this value.
pub struct BrowserRequest<'a> {
    url: &'a str,
    port: u16,
    limit: &'a Limit,
}
impl<'a> BrowserRequest<'a> {
    pub(super) fn new(url: &'a str, port: u16, limit: &'a Limit) -> Self {
        Self { url, port, limit }
    }
    pub fn url(&self) -> &str {
        self.url
    }
    pub fn port(&self) -> u16 {
        self.port
    }
    pub fn limit(&self) -> &Limit {
        self.limit
    }

    /// Bind the registered endpoint before invoking the approved browser opener.
    /// The response is untrusted until checked by the account adapter.
    pub fn receive(
        self,
        launch: impl FnOnce(&str, &Limit) -> Result<(), Failure>,
    ) -> Result<Zeroizing<Vec<u8>>, Failure> {
        self.receive_with(loopback::bind, launch)
    }

    fn receive_with<L: Listener>(
        self,
        bind: impl FnOnce(u16) -> Result<L, Failure>,
        launch: impl FnOnce(&str, &Limit) -> Result<(), Failure>,
    ) -> Result<Zeroizing<Vec<u8>>, Failure> {
        let listener = self.limit.run(|_| bind(self.port))?;
        receive(listener, self.limit, || launch(self.url, self.limit))
    }
}

pub(super) trait Listener {
    type Stream: Read + Write;
    fn accept(&self) -> std::io::Result<(Self::Stream, SocketAddr)>;
}
fn receive<L: Listener>(
    listener: L,
    limit: &Limit,
    launch: impl FnOnce() -> Result<(), Failure>,
) -> Result<Zeroizing<Vec<u8>>, Failure> {
    limit.run(|_| launch())?;
    let (mut stream, peer) = loop {
        limit.check()?;
        let result = listener.accept();
        limit.check()?;
        match result {
            Ok(pair) => break pair,
            Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::Interrupted) => {
                thread::sleep(
                    Duration::from_millis(10)
                        .min(limit.deadline().saturating_duration_since(Instant::now())),
                );
            }
            Err(_) => return Err(Failure::InvalidCallback),
        }
    };
    drop(listener);
    if peer.ip() != IpAddr::V4(Ipv4Addr::LOCALHOST) || peer.port() == 0 {
        return Err(Failure::InvalidCallback);
    }
    limit.run(|limit| io::exchange(&mut stream, limit))
}
