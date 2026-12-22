//! IPv4 transport for the single, registered browser callback.
use super::{Failure, browser};
use crate::online::LOCAL;
use std::{
    io,
    net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream},
};

pub(super) struct Listener(TcpListener);

pub(super) fn endpoint(port: u16) -> Result<SocketAddr, Failure> {
    if port < 1024 || port == LOCAL.port() {
        return Err(Failure::Denied);
    }
    Ok(SocketAddr::from((Ipv4Addr::LOCALHOST, port)))
}

pub(super) fn bind(port: u16) -> Result<Listener, Failure> {
    let expected = endpoint(port)?;
    let listener = TcpListener::bind(expected).map_err(|_| Failure::Denied)?;
    if listener.local_addr().map_err(|_| Failure::Denied)? != expected {
        return Err(Failure::Denied);
    }
    listener
        .set_nonblocking(true)
        .map_err(|_| Failure::Denied)?;
    Ok(Listener(listener))
}

impl browser::Listener for Listener {
    type Stream = TcpStream;

    fn accept(&self) -> io::Result<(Self::Stream, SocketAddr)> {
        let (stream, peer) = self.0.accept()?;
        // Accepted sockets do not portably inherit the listener's mode.
        stream.set_nonblocking(true)?;
        Ok((stream, peer))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn callback_rejects_automatic_privileged_and_game_ports() {
        for port in (0..1024).chain([25565]) {
            assert_eq!(endpoint(port), Err(Failure::Denied));
        }
    }
}
