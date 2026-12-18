//! Single-request exchange on a nonblocking stream owned by the listener.
//! Only the account adapter can validate the returned browser response.
use crate::account::{Failure, Limit, read_callback};
use std::{
    io::{self, ErrorKind, Read, Write},
    thread,
    time::{Duration, Instant},
};
use zeroize::Zeroizing;

const POLL: Duration = Duration::from_millis(2);
const WRITE_BUDGET: Duration = Duration::from_millis(500);
const RESPONSE: &[u8] = b"HTTP/1.1 200 OK\r\n\
    Content-Type: text/plain; charset=utf-8\r\n\
    Cache-Control: no-store\r\n\
    Referrer-Policy: no-referrer\r\n\
    Connection: close\r\n\
    Content-Length: 31\r\n\r\n\
    Return to Kestrel to continue.\n";

fn pause(deadline: Instant) {
    thread::sleep(POLL.min(deadline.saturating_duration_since(Instant::now())));
}

struct PollReader<'a, R>(&'a mut R, &'a Limit);

impl<R: Read> Read for PollReader<'_, R> {
    fn read(&mut self, bytes: &mut [u8]) -> io::Result<usize> {
        match self.0.read(bytes) {
            Err(error)
                if matches!(error.kind(), ErrorKind::WouldBlock | ErrorKind::Interrupted) =>
            {
                // read_callback rechecks cancellation and resumes the same
                // header on Interrupted. WouldBlock normally means timeout.
                if self.1.check().is_ok() {
                    pause(self.1.deadline());
                }
                Err(ErrorKind::Interrupted.into())
            }
            result => result,
        }
    }
}

fn respond(stream: &mut impl Write, limit: &Limit, deadline: Instant) -> Result<(), Failure> {
    let check = || {
        limit.check()?;
        if Instant::now() >= deadline {
            return Err(Failure::Timeout);
        }
        Ok(())
    };
    let mut remaining = RESPONSE;
    loop {
        check()?;
        let result = if remaining.is_empty() {
            stream.flush().map(|()| None)
        } else {
            stream.write(remaining).map(Some)
        };
        check()?;
        match result {
            Ok(None) => return Ok(()),
            Ok(Some(count)) if count > 0 && count <= remaining.len() => {
                remaining = &remaining[count..];
            }
            Err(error)
                if matches!(error.kind(), ErrorKind::WouldBlock | ErrorKind::Interrupted) =>
            {
                pause(deadline);
            }
            Err(error) if error.kind() == ErrorKind::TimedOut => return Err(Failure::Timeout),
            _ => return Err(Failure::InvalidCallback),
        }
    }
}

/// The caller closes the stream on every exit. Acknowledging receipt says
/// nothing about the request's contents or sign-in outcome.
pub(super) fn exchange(
    stream: &mut (impl Read + Write),
    limit: &Limit,
) -> Result<Zeroizing<Vec<u8>>, Failure> {
    let request = read_callback(&mut PollReader(stream, limit), limit)?;
    let deadline = limit.deadline().min(Instant::now() + WRITE_BUDGET);
    // A tab may close after sending a complete request. Only the static
    // receipt is best effort. The original attempt must still be current
    // before handing the untrusted request back for state validation.
    let _ = respond(stream, limit, deadline);
    limit.check()?;
    Ok(request)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{account::callback::parse, online::Cancellation};
    use std::sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    };

    const INPUT: &[u8] = b"GET /kestrel/callback?code=synthetic HTTP/1.1\r\nHost: local\r\n\r\n";

    fn limit() -> Limit {
        Limit::new(Instant::now() + Duration::from_secs(5))
    }

    #[derive(Clone, Copy, PartialEq)]
    enum At {
        Read,
        Write,
        Flush,
    }

    #[derive(Default)]
    struct Browser {
        input: &'static [u8],
        output: Vec<u8>,
        stall: Option<At>,
        fail_receipt: Option<(usize, ErrorKind)>,
        cancel: Option<(At, Arc<AtomicBool>)>,
        flushed: bool,
    }

    impl Browser {
        fn step(&mut self, at: At) -> io::Result<()> {
            if let Some((stage, flag)) = &self.cancel
                && *stage == at
            {
                flag.store(true, Ordering::Release);
            }
            let partial = match at {
                At::Read => self.input.len() < INPUT.len(),
                At::Write => !self.output.is_empty(),
                At::Flush => true,
            };
            if self.stall == Some(at) && partial {
                self.stall = None;
                return Err(ErrorKind::WouldBlock.into());
            }
            if at != At::Read
                && let Some((offset, error)) = self.fail_receipt
                && self.output.len() == offset
            {
                return Err(error.into());
            }
            Ok(())
        }
    }

    impl Read for Browser {
        fn read(&mut self, bytes: &mut [u8]) -> io::Result<usize> {
            self.step(At::Read)?;
            let size = bytes.len().min(7);
            self.input.read(&mut bytes[..size])
        }
    }

    impl Write for Browser {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            self.step(At::Write)?;
            let size = bytes.len().min(11);
            self.output.extend_from_slice(&bytes[..size]);
            Ok(size)
        }

        fn flush(&mut self) -> io::Result<()> {
            self.step(At::Flush)?;
            self.flushed = true;
            Ok(())
        }
    }

    #[test]
    fn short_transfers_resume_with_a_fixed_receipt_even_for_unvalidated_input() {
        for at in [At::Read, At::Write, At::Flush] {
            let mut stream = Browser {
                input: INPUT,
                stall: Some(at),
                ..Browser::default()
            };
            let request = exchange(&mut stream, &limit()).unwrap();
            assert_eq!(request.as_slice(), INPUT);
            assert!(stream.stall.is_none());
            assert!(stream.flushed);
            let text = std::str::from_utf8(&stream.output).unwrap();
            let (head, body) = text.split_once("\r\n\r\n").unwrap();
            assert_eq!(body, "Return to Kestrel to continue.\n");
            for line in [
                "Cache-Control: no-store",
                "Content-Type: text/plain; charset=utf-8",
                "Connection: close",
                &format!("Content-Length: {}", body.len()),
            ] {
                assert!(head.lines().any(|header| header == line));
            }
            assert!(!text.contains("synthetic"));
        }
    }

    #[test]
    fn failed_receipt_preserves_the_complete_request_for_validation() {
        let input = b"GET /kestrel/callback?code=sample&state=fixture HTTP/1.1\r\nHost: 127.0.0.1:49152\r\n\r\n";
        for (offset, error) in [
            (0, ErrorKind::BrokenPipe),
            (11, ErrorKind::BrokenPipe),
            (11, ErrorKind::TimedOut),
            (RESPONSE.len(), ErrorKind::ConnectionReset),
        ] {
            let mut stream = Browser {
                input,
                fail_receipt: Some((offset, error)),
                ..Browser::default()
            };
            let request = exchange(&mut stream, &limit()).unwrap();
            assert_eq!(request.as_slice(), input);
            assert_eq!(stream.output, &RESPONSE[..offset]);
            assert!(!stream.flushed);
            assert!(parse(&request, 49152, "fixture").is_ok());
            assert!(matches!(
                parse(&request, 49152, "different"),
                Err(Failure::InvalidCallback)
            ));
        }
    }

    #[test]
    fn zero_progress_after_partial_response_stops_receipt() {
        let mut bytes = [0; 7];
        let limit = limit();
        assert_eq!(
            respond(&mut bytes.as_mut_slice(), &limit, limit.deadline()),
            Err(Failure::InvalidCallback)
        );
        assert_eq!(&bytes, &RESPONSE[..7]);
    }

    #[test]
    fn cancellation_during_transfer_or_final_flush_discards_the_request() {
        for at in [At::Read, At::Write, At::Flush] {
            let flag = Arc::new(AtomicBool::new(false));
            let mut budget = limit();
            budget.cancel = Cancellation::from_flag(flag.clone());
            let mut stream = Browser {
                input: INPUT,
                cancel: Some((at, flag)),
                ..Browser::default()
            };
            assert!(matches!(
                exchange(&mut stream, &budget),
                Err(Failure::Cancelled)
            ));
            if at == At::Read {
                assert!(stream.output.is_empty());
            }
        }
    }

    #[test]
    fn incomplete_requests_and_expired_response_budget_produce_no_output() {
        let mut stream = Browser {
            input: b"GET /incomplete HTTP/1.1\r\n",
            ..Browser::default()
        };
        assert!(matches!(
            exchange(&mut stream, &limit()),
            Err(Failure::InvalidCallback)
        ));
        stream.input = INPUT;
        assert!(matches!(
            exchange(&mut stream, &Limit::new(Instant::now())),
            Err(Failure::Timeout)
        ));
        assert_eq!(stream.input, INPUT);
        assert_eq!(
            respond(&mut stream, &limit(), Instant::now()),
            Err(Failure::Timeout)
        );
        assert!(stream.output.is_empty());
    }
}
