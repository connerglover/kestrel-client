//! Explicit status request for the isolated local test server.

use kestrel_client::{Error, online::check_local_status};
use kestrel_protocol::Error as WireError;
use std::{env, ffi::OsString, io::ErrorKind, process::ExitCode};

const USAGE: &str = "\
Check status at 127.0.0.1:25565 after you accept the server EULA and verify \
that your isolated stock Minecraft Java 1.8.9 test server is running there.
The check sends only status and ping traffic to that address. It uses no account \
or credentials and prints no server response data.

cargo run --locked --offline -p kestrel-client --bin kestrel-status -- --check-my-local-server";

fn main() -> ExitCode {
    let (code, message) = run(env::args_os().skip(1), check_local_status);
    if code == ExitCode::SUCCESS {
        println!("{message}");
    } else {
        eprintln!("{message}");
    }
    code
}

fn run(
    mut args: impl Iterator<Item = OsString>,
    check: impl FnOnce() -> Result<(), Error>,
) -> (ExitCode, &'static str) {
    let first = args.next();
    if args.next().is_some() {
        return (ExitCode::from(2), USAGE);
    }
    match first.as_deref() {
        Some(arg) if arg == "--help" => (ExitCode::SUCCESS, USAGE),
        Some(arg) if arg == "--check-my-local-server" => match check() {
            Ok(()) => (
                ExitCode::SUCCESS,
                "Received the expected status and pong from 127.0.0.1:25565.",
            ),
            Err(error) => (ExitCode::FAILURE, failure(error)),
        },
        _ => (ExitCode::from(2), USAGE),
    }
}

fn failure(error: Error) -> &'static str {
    match error {
        Error::Timeout
        | Error::Wire(WireError::Io(ErrorKind::TimedOut | ErrorKind::WouldBlock)) => {
            "The status check timed out at 127.0.0.1:25565."
        }
        Error::Wire(WireError::Io(ErrorKind::ConnectionRefused)) => {
            "127.0.0.1:25565 refused the connection. Verify that your isolated test server is running."
        }
        Error::Wire(WireError::Version) => {
            "The status response did not advertise the expected version."
        }
        Error::Wire(WireError::Echo) => "The server returned an unexpected pong.",
        Error::Wire(WireError::Io(_)) => "The status connection failed at 127.0.0.1:25565.",
        Error::Wire(_) => "The server returned an invalid status response.",
        _ => "The local status check could not complete.",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn help_and_invalid_arguments_never_check() {
        let never = || panic!("unexpected status request");
        assert_eq!(
            run(["--help"].map(OsString::from).into_iter(), never),
            (ExitCode::SUCCESS, USAGE)
        );
        for arguments in [
            &[][..],
            &["127.0.0.1:25565"][..],
            &["--CHECK-MY-LOCAL-SERVER"][..],
            &["--check-my-local-server", "--help"][..],
            &["--check-my-local-server", "--check-my-local-server"][..],
        ] {
            assert_eq!(
                run(arguments.iter().map(OsString::from), never),
                (ExitCode::from(2), USAGE)
            );
        }
    }

    #[test]
    fn explicit_check_calls_the_checker_once_and_returns_its_outcome() {
        let args = || ["--check-my-local-server"].map(OsString::from).into_iter();
        let mut checked = 0;
        let (code, message) = run(args(), || {
            checked += 1;
            Ok(())
        });
        assert_eq!(checked, 1);
        assert_eq!(code, ExitCode::SUCCESS);
        assert_eq!(
            message,
            "Received the expected status and pong from 127.0.0.1:25565."
        );

        let (code, message) = run(args(), || Err(Error::Timeout));
        assert_eq!(code, ExitCode::FAILURE);
        assert_eq!(message, "The status check timed out at 127.0.0.1:25565.");
    }
}
