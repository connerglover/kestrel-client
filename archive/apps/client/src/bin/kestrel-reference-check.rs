//! Read-only offline check of the local reference files.

use kestrel_client::reference::{Issue, inspect};
use std::{env, ffi::OsString, process::ExitCode};

const USAGE: &str = "\
Run from the repository root without arguments to check the reference server \
archive, logging configuration and selected server properties. This offline \
check only reads local files.

cargo run --locked --offline -p kestrel-client --bin kestrel-reference-check";

const LIMITS: &str = "\
Owner startup, acceptance of terms, process identity, runtime compatibility, \
account consent and service approval remain unverified.";

fn main() -> ExitCode {
    let (code, message) = run(env::args_os().skip(1), inspect);
    if code == ExitCode::SUCCESS {
        println!("{message}\n{LIMITS}");
    } else {
        eprintln!("{message}\n{LIMITS}");
    }
    code
}

fn run(
    mut args: impl Iterator<Item = OsString>,
    check: impl FnOnce() -> Result<(), Issue>,
) -> (ExitCode, &'static str) {
    if let Some(arg) = args.next() {
        return if arg == "--help" && args.next().is_none() {
            (ExitCode::SUCCESS, USAGE)
        } else {
            (ExitCode::from(2), USAGE)
        };
    }
    match check() {
        Ok(()) => (
            ExitCode::SUCCESS,
            "The reference server archive, logging configuration and selected server properties passed the offline file checks.",
        ),
        Err(issue) => (ExitCode::FAILURE, failure(issue)),
    }
}

fn failure(issue: Issue) -> &'static str {
    match issue {
        Issue::Directory => "Could not verify the local reference directory.",
        Issue::Server => "Could not verify the reference server archive.",
        Issue::Logging => "Could not verify the reference logging configuration.",
        Issue::Properties => "Could not verify the server properties file.",
        Issue::Configuration => "The selected server settings failed the offline checks.",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn help_and_invalid_arguments_never_read_files_or_echo_input() {
        let never = || panic!("unexpected reference inspection");
        assert_eq!(
            run(["--help"].map(OsString::from).into_iter(), never),
            (ExitCode::SUCCESS, USAGE)
        );
        for args in [
            &["private-folder"][..],
            &["--check-my-local-server"][..],
            &["--help", "private-folder"][..],
            &["--help", "--help"][..],
        ] {
            assert_eq!(
                run(args.iter().map(OsString::from), never),
                (ExitCode::from(2), USAGE)
            );
        }
    }

    #[test]
    fn no_arguments_checks_once_and_distinguishes_file_failures() {
        let mut checked = 0;
        let (code, message) = run(std::iter::empty(), || {
            checked += 1;
            Ok(())
        });
        assert_eq!(checked, 1);
        assert_eq!(code, ExitCode::SUCCESS);
        assert!(message.contains("offline file checks"));
        for (issue, context) in [
            (Issue::Directory, "directory"),
            (Issue::Server, "archive"),
            (Issue::Logging, "logging"),
            (Issue::Properties, "properties file"),
            (Issue::Configuration, "settings"),
        ] {
            let (code, message) = run(std::iter::empty(), || Err(issue));
            assert_eq!(code, ExitCode::FAILURE);
            assert!(message.contains(context));
        }
    }
}
