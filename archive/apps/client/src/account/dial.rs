//! One game connection after the account adapter authorizes local play.
use super::{Failure, Limit};
use crate::online::LOCAL;
use std::{
    io::{self, ErrorKind},
    net::{SocketAddr, TcpStream},
    time::{Duration, Instant},
};

pub(super) fn connect(limit: &Limit) -> Result<TcpStream, Failure> {
    connect_with(limit, TcpStream::connect_timeout)
}

fn connect_with<T>(
    limit: &Limit,
    dial: impl FnOnce(&SocketAddr, Duration) -> io::Result<T>,
) -> Result<T, Failure> {
    limit.run(|limit| {
        let start = Instant::now();
        let budget = limit
            .deadline()
            .saturating_duration_since(start)
            .min(Duration::from_secs(5));
        if budget.is_zero() {
            return Err(Failure::Timeout);
        }
        let result = dial(&LOCAL, budget);
        if start.elapsed() >= budget {
            return Err(Failure::Timeout);
        }
        result.map_err(|error| match error.kind() {
            ErrorKind::TimedOut | ErrorKind::WouldBlock => Failure::Timeout,
            _ => Failure::Denied,
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::online::Cancellation;
    use std::sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    };

    fn limit() -> Limit {
        Limit::new(Instant::now() + Duration::from_secs(60))
    }

    #[test]
    fn only_the_fixed_game_endpoint_and_the_shorter_budget_are_used() {
        let budget = connect_with(&limit(), |endpoint, budget| {
            assert_eq!(*endpoint, SocketAddr::from(([127, 0, 0, 1], 25565)));
            Ok(budget)
        });
        assert_eq!(budget, Ok(Duration::from_secs(5)));

        let short = Limit::new(Instant::now() + Duration::from_secs(3));
        let before = short.deadline().saturating_duration_since(Instant::now());
        let budget = connect_with(&short, |_, budget| Ok(budget)).unwrap();
        let after = short.deadline().saturating_duration_since(Instant::now());
        assert!(!budget.is_zero() && (after..=before).contains(&budget));
    }

    #[test]
    fn expired_or_cancelled_attempts_never_dial() {
        let unexpected =
            |_: &SocketAddr, _: Duration| -> io::Result<()> { panic!("unexpected dial") };
        assert_eq!(
            connect_with(&Limit::new(Instant::now()), unexpected),
            Err(Failure::Timeout)
        );
        let mut limit = limit();
        limit.cancel = Cancellation::from_flag(Arc::new(AtomicBool::new(true)));
        assert_eq!(connect_with(&limit, unexpected), Err(Failure::Cancelled));
    }

    #[test]
    fn selection_revocation_during_connect_discards_success_and_error() {
        for result in [Ok(()), Err(ErrorKind::ConnectionRefused.into())] {
            let revoked = Arc::new(AtomicBool::new(false));
            let mut limit = limit();
            limit.selection = Cancellation::from_flag(revoked.clone());
            let outcome = connect_with(&limit, |_, _| {
                revoked.store(true, Ordering::Release);
                result
            });
            assert_eq!(outcome, Err(Failure::Cancelled));
        }
    }

    #[test]
    fn socket_failures_are_redacted_without_retry() {
        for (kind, expected) in [
            (ErrorKind::TimedOut, Failure::Timeout),
            (ErrorKind::WouldBlock, Failure::Timeout),
            (ErrorKind::Interrupted, Failure::Denied),
            (ErrorKind::ConnectionRefused, Failure::Denied),
        ] {
            let outcome = connect_with::<()>(&limit(), |_, _| {
                Err(io::Error::new(kind, "private socket details"))
            });
            assert_eq!(outcome, Err(expected));
        }
    }
}
