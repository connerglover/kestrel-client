//! Scripted transport only. No browser, sockets or account data.
use super::{Listener, receive};
use crate::{
    account::{Failure, Limit},
    online::Cancellation,
};
use std::{
    cell::{Cell, RefCell},
    io::{self, ErrorKind, Read, Write},
    net::SocketAddr,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

const REQUEST: &[u8] = b"GET /kestrel/callback?code=sample-code&state=sample-state HTTP/1.1\r\nHost: 127.0.0.1:49152\r\n\r\n";

#[derive(Default)]
struct Trace {
    launched: Cell<bool>,
    polls: Cell<usize>,
    accepted: Cell<bool>,
    released: Cell<bool>,
    closed: Cell<bool>,
    reads: Cell<usize>,
    response: RefCell<Vec<u8>>,
}

impl Trace {
    fn launch(&self) -> Result<(), Failure> {
        assert!(!self.released.get());
        assert!(!self.launched.replace(true));
        Ok(())
    }

    fn assert_unused(&self) {
        assert!(self.released.get());
        assert!(!self.accepted.get());
        assert_eq!(self.reads.get(), 0);
        assert!(self.response.borrow().is_empty());
    }
}

struct Script<'a> {
    trace: &'a Trace,
    input: &'a [u8],
    peer: SocketAddr,
    errors: Cell<&'static [ErrorKind]>,
    cancel_on_poll: Option<Arc<AtomicBool>>,
}

fn listener(trace: &Trace) -> Script<'_> {
    Script {
        trace,
        input: REQUEST,
        peer: ([127, 0, 0, 1], 50123).into(),
        errors: Cell::new(&[]),
        cancel_on_poll: None,
    }
}

impl Drop for Script<'_> {
    fn drop(&mut self) {
        self.trace.released.set(true);
    }
}

impl<'a> Listener for Script<'a> {
    type Stream = Stream<'a>;

    fn accept(&self) -> io::Result<(Self::Stream, SocketAddr)> {
        assert!(self.trace.launched.get(), "accept before launch");
        self.trace.polls.set(self.trace.polls.get() + 1);
        if let Some(flag) = &self.cancel_on_poll {
            assert!(
                !flag.swap(true, Ordering::Release),
                "polled after cancellation"
            );
        }
        if let Some((&error, rest)) = self.errors.get().split_first() {
            self.errors.set(rest);
            return Err(error.into());
        }
        assert!(!self.trace.accepted.replace(true), "accepted a second peer");
        Ok((
            Stream {
                trace: self.trace,
                input: self.input,
            },
            self.peer,
        ))
    }
}

struct Stream<'a> {
    trace: &'a Trace,
    input: &'a [u8],
}

/// Drive the real handoff from first-time discovery with a scripted peer.
/// Only the bind and OS browser opener are replaced.
pub(in crate::account) fn fixture_callback(
    request: super::BrowserRequest<'_>,
    input: &[u8],
) -> Result<super::Zeroizing<Vec<u8>>, Failure> {
    fixture_launch(request, input, |_, _| Ok(()))
}

/// Run the supplied test opener while the scripted listener is bound.
pub(in crate::account) fn fixture_launch(
    request: super::BrowserRequest<'_>,
    input: &[u8],
    launch: impl FnOnce(&str, &Limit) -> Result<(), Failure>,
) -> Result<super::Zeroizing<Vec<u8>>, Failure> {
    let trace = Trace::default();
    let bound = Cell::new(false);
    let port = request.port();
    let url = request.url;
    let result = request.receive_with(
        |requested| {
            assert_eq!(requested, port);
            assert!(!bound.replace(true));
            let mut script = listener(&trace);
            script.input = input;
            Ok(script)
        },
        |actual, limit| {
            assert!(bound.get() && !trace.released.get());
            assert!(actual == url);
            trace.launch()?;
            launch(actual, limit)
        },
    );
    if result.is_ok() {
        assert!(trace.released.get() && trace.closed.get());
    }
    result
}

impl Drop for Stream<'_> {
    fn drop(&mut self) {
        self.trace.closed.set(true);
    }
}

impl Read for Stream<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        assert!(self.trace.released.get(), "listener held while reading");
        let read = self.trace.reads.get();
        self.trace.reads.set(read + 1);
        match read {
            0 => Err(ErrorKind::WouldBlock.into()),
            2 => Err(ErrorKind::Interrupted.into()),
            _ => {
                let n = buf.len().min(7);
                self.input.read(&mut buf[..n])
            }
        }
    }
}

impl Write for Stream<'_> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        assert!(self.trace.released.get());
        assert!(
            self.input.is_empty(),
            "responded before receiving a complete request"
        );
        let n = buf.len().min(9);
        self.trace
            .response
            .borrow_mut()
            .extend_from_slice(&buf[..n]);
        Ok(n)
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn limit() -> Limit {
    Limit::new(Instant::now() + Duration::from_secs(5))
}

#[test]
fn expired_or_cancelled_attempt_releases_listener_without_launching() {
    let mut cancelled = limit();
    cancelled.selection = Cancellation::from_flag(Arc::new(AtomicBool::new(true)));
    for (budget, failure) in [
        (Limit::new(Instant::now()), Failure::Timeout),
        (cancelled, Failure::Cancelled),
    ] {
        let trace = Trace::default();
        assert_eq!(
            receive(listener(&trace), &budget, || trace.launch()).err(),
            Some(failure)
        );
        assert!(!trace.launched.get());
        assert_eq!(trace.polls.get(), 0);
        trace.assert_unused();
    }
}

#[test]
fn no_browser_launch_after_bind_failure_or_revocation() {
    for cancel in [false, true] {
        let trace = Trace::default();
        let flag = Arc::new(AtomicBool::new(false));
        let mut budget = limit();
        budget.selection = Cancellation::from_flag(flag.clone());
        let request = super::BrowserRequest::new("fixture", 49152, &budget);
        let result = request.receive_with(
            |port| {
                assert_eq!(port, 49152);
                if !cancel {
                    return Err(Failure::Denied);
                }
                flag.store(true, Ordering::Release);
                Ok(listener(&trace))
            },
            |_, _| panic!("launched without a current binding"),
        );
        let expected = if cancel {
            Failure::Cancelled
        } else {
            Failure::Denied
        };
        assert_eq!(result.err(), Some(expected));
        assert_eq!(trace.released.get(), cancel);
        assert_eq!(trace.polls.get(), 0);
    }
}

#[test]
fn failed_or_cancelled_launch_never_polls_for_a_callback() {
    for failure in [Failure::Denied, Failure::Cancelled] {
        let trace = Trace::default();
        let flag = Arc::new(AtomicBool::new(false));
        let mut budget = limit();
        budget.cancel = Cancellation::from_flag(flag.clone());
        let result = receive(listener(&trace), &budget, || {
            trace.launch()?;
            if failure == Failure::Denied {
                return Err(failure);
            }
            flag.store(true, Ordering::Release);
            Ok(())
        });
        assert_eq!(result.err(), Some(failure));
        assert!(trace.launched.get());
        assert_eq!(trace.polls.get(), 0);
        trace.assert_unused();
    }
}

#[test]
fn expiry_during_launch_releases_listener_without_accepting() {
    let trace = Trace::default();
    let budget = Limit::new(Instant::now() + Duration::from_millis(100));
    let result = receive(listener(&trace), &budget, || {
        trace.launch()?;
        std::thread::sleep(budget.deadline().saturating_duration_since(Instant::now()));
        Ok(())
    });
    assert_eq!(result.err(), Some(Failure::Timeout));
    assert!(trace.launched.get());
    assert_eq!(trace.polls.get(), 0);
    trace.assert_unused();
}

#[test]
fn cancellation_during_would_block_stops_accept_retry() {
    let trace = Trace::default();
    let flag = Arc::new(AtomicBool::new(false));
    let mut budget = limit();
    budget.selection = Cancellation::from_flag(flag.clone());
    let mut pending = listener(&trace);
    pending.errors.set(&[ErrorKind::WouldBlock]);
    pending.cancel_on_poll = Some(flag);
    assert_eq!(
        receive(pending, &budget, || trace.launch()).err(),
        Some(Failure::Cancelled)
    );
    assert_eq!(trace.polls.get(), 1);
    trace.assert_unused();
}

#[test]
fn terminal_accept_error_releases_listener_without_retry() {
    let trace = Trace::default();
    let pending = listener(&trace);
    pending.errors.set(&[ErrorKind::PermissionDenied]);
    assert_eq!(
        receive(pending, &limit(), || trace.launch()).err(),
        Some(Failure::InvalidCallback)
    );
    assert_eq!(trace.polls.get(), 1);
    trace.assert_unused();
}

#[test]
fn rejects_wrong_peer_without_callback_io_or_second_accept() {
    for peer in [
        "192.0.2.1:51000",
        "[::1]:51000",
        "127.0.0.2:51000",
        "127.0.0.1:0",
    ] {
        let trace = Trace::default();
        let mut pending = listener(&trace);
        pending.peer = peer.parse().unwrap();
        assert_eq!(
            receive(pending, &limit(), || trace.launch()).err(),
            Some(Failure::InvalidCallback)
        );
        assert!(trace.accepted.get() && trace.released.get() && trace.closed.get());
        assert_eq!(trace.reads.get(), 0);
        assert!(trace.response.borrow().is_empty());
    }
}

#[test]
fn retries_transient_errors_and_reads_one_complete_callback_after_unbinding() {
    let trace = Trace::default();
    let pending = listener(&trace);
    pending
        .errors
        .set(&[ErrorKind::WouldBlock, ErrorKind::Interrupted]);
    let request = receive(pending, &limit(), || trace.launch()).unwrap();
    assert_eq!(request.as_slice(), REQUEST);
    assert_eq!(trace.polls.get(), 3);
    assert!(trace.accepted.get() && trace.released.get() && trace.closed.get());
    assert!(trace.reads.get() > 3);
    let response = trace.response.borrow();
    let body = std::str::from_utf8(&response).unwrap();
    assert!(body.starts_with("HTTP/1.1 ") && body.contains("\r\n\r\n"));
    assert!(!body.contains("sample-code") && !body.contains("sample-state"));
}
