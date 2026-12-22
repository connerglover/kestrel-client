//! An owner-initiated availability check. No account or login state.
use super::{Channel, LOCAL, LocalStream, guard};
use crate::Error;
use kestrel_protocol::Error as Wire;
use std::{
    io::ErrorKind,
    net::TcpStream,
    time::{Duration, Instant},
};

#[cfg(test)]
mod tests;

/// Call only after the owner has verified the isolated instance and
/// explicitly requested this check. Never call during startup or login.
/// A matching advertisement and echo cannot verify a server's identity.
pub fn check_local_status() -> Result<(), Error> {
    let mut bytes = [0; 8];
    getrandom::fill(&mut bytes).map_err(|_| Error::Challenge)?;
    let budget = Duration::from_secs(5);
    let deadline = Instant::now() + budget;
    let socket = TcpStream::connect_timeout(&LOCAL, budget).map_err(Wire::from)?;
    exchange(socket, i64::from_be_bytes(bytes), deadline)
}

fn exchange<T: LocalStream>(inner: T, nonce: i64, deadline: Instant) -> Result<(), Error> {
    guard(deadline, &None)?;
    if inner.peer().map_err(Wire::from)? != LOCAL {
        return Err(Error::Authorization);
    }
    // Consume the socket here. Login must always use a fresh connection.
    let mut stream = Channel {
        inner,
        deadline: Some(deadline),
        cancel: None,
    };
    match kestrel_protocol::check_status(&mut stream, nonce) {
        Err(Wire::Io(ErrorKind::TimedOut | ErrorKind::WouldBlock)) => Err(Error::Timeout),
        Err(error) => Err(error.into()),
        Ok(()) => guard(deadline, &None),
    }
}
