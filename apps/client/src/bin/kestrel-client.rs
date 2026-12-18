//! Offline native viewer for an authored sample or a selected replay.

use kestrel_client::Error;
use kestrel_store::OfflineAccounts;
use std::{
    env,
    ffi::{OsStr, OsString},
    path::PathBuf,
    process::ExitCode,
};

const USAGE: &str = "\
Kestrel offline viewer
  kestrel-client accounts list
  kestrel-client accounts add <name>
  kestrel-client accounts use <name>
  kestrel-client accounts remove <name>
  kestrel-client accounts fov <30-100|default>
  kestrel-client --sample
  kestrel-client --replay <file.kstrpl>

Guest is the default. Adding a local player selects it for future launches.
Use 1-16 letters A-Z, digits or underscores. Field of view is per player.
Add --capture <frame.png> to save a new PNG without opening a window.
With --capture, use --at-ms <time> for 0 to 600000 milliseconds (default 0).
Use local files only. The viewer does not sign in or connect to a server.";

fn main() -> ExitCode {
    let args: Vec<_> = env::args_os().skip(1).collect();
    if args.first().is_some_and(|arg| arg == "accounts") {
        return accounts(&args[1..]);
    }
    let (code, message) = run(&args, |source, capture| {
        let players = local_players().map_err(|_| Error::LocalPlayers)?;
        kestrel_client::replay::run_offline(source, capture, Some(players.selected()))
    });
    if code == ExitCode::SUCCESS {
        println!("{message}");
    } else {
        eprintln!("{message}");
    }
    code
}

fn local_players() -> kestrel_store::Result<OfflineAccounts> {
    let exe = env::current_exe()?;
    let root = exe
        .parent()
        .ok_or(kestrel_store::Error::Invalid("No local install directory."))?;
    OfflineAccounts::open(root)
}

fn accounts(args: &[OsString]) -> ExitCode {
    let invalid = || {
        eprintln!("{USAGE}");
        ExitCode::from(2)
    };
    let Some(args) = args
        .iter()
        .map(|arg| arg.to_str())
        .collect::<Option<Vec<_>>>()
    else {
        return invalid();
    };
    let mut players = match local_players() {
        Ok(state) => state,
        Err(_) => {
            eprintln!("{}", failure(Error::LocalPlayers, false));
            return ExitCode::FAILURE;
        }
    };
    let result = match args.as_slice() {
        ["list"] => Ok(()),
        ["add", name] => players.add(name),
        ["use", name] => players.select(name),
        ["remove", name] => players.remove(name),
        ["fov", "default"] => players.set_fov(None),
        ["fov", value] if value.bytes().all(|b| b.is_ascii_digit()) => {
            let Ok(degrees @ 30..=100) = value.parse::<u8>() else {
                return invalid();
            };
            players.set_fov(Some(degrees))
        }
        _ => return invalid(),
    };
    if let Err(error) = result {
        match error {
            kestrel_store::Error::Conflict => eprintln!(
                "Another process changed or is saving offline players. Run 'kestrel-client accounts list' before retrying."
            ),
            other => eprintln!("Offline account change failed. {other}"),
        }
        return ExitCode::FAILURE;
    }
    if args == ["list"] {
        println!("Offline players (* selected)");
        for player in players.players() {
            let marker = if player.name() == players.selected().name() {
                '*'
            } else {
                ' '
            };
            let fov = player
                .fov()
                .map_or_else(|| "default".to_owned(), |value| format!("{value}°"));
            println!("{marker} {}   FOV {fov}", player.name());
        }
    } else {
        println!("Saved offline player settings for the next launch.");
    }
    ExitCode::SUCCESS
}

fn file(value: &OsStr, extension: &str) -> Option<PathBuf> {
    let text = value.to_string_lossy();
    if text.starts_with("--")
        || text.starts_with("//")
        || text.starts_with(r"\\")
        || text.contains("://")
    {
        return None;
    }
    let path = PathBuf::from(value);
    (path.extension()? == extension).then_some(path)
}

struct Request {
    source: Option<PathBuf>,
    capture: Option<(PathBuf, u32)>,
}

fn parse(args: &[OsString]) -> Option<Request> {
    let mut source = None;
    let mut sample = false;
    let mut capture = None;
    let mut time = None;
    let mut args = args.iter();
    while let Some(flag) = args.next() {
        match flag.to_str()? {
            "--sample" if !sample => sample = true,
            "--replay" if source.is_none() => source = Some(file(args.next()?, "kstrpl")?),
            "--capture" if capture.is_none() => capture = Some(file(args.next()?, "png")?),
            "--at-ms" if time.is_none() => {
                let value = args.next()?.to_str()?;
                if !value.bytes().all(|b| b.is_ascii_digit()) {
                    return None;
                }
                time = Some(value.parse::<u32>().ok().filter(|&ms| ms <= 600_000)?);
            }
            _ => return None,
        }
    }
    if sample == source.is_some() || (time.is_some() && capture.is_none()) {
        return None;
    }
    Some(Request {
        source,
        capture: capture.map(|path| (path, time.unwrap_or(0))),
    })
}

fn run(
    args: &[OsString],
    view: impl FnOnce(Option<PathBuf>, Option<(PathBuf, u32)>) -> Result<(), Error>,
) -> (ExitCode, &'static str) {
    if args.is_empty() || matches!(args, [flag] if flag == "--help") {
        return (ExitCode::SUCCESS, USAGE);
    }
    let Some(request) = parse(args) else {
        return (ExitCode::from(2), USAGE);
    };
    let saving = request.capture.is_some();
    match view(request.source, request.capture) {
        Ok(()) if saving => (ExitCode::SUCCESS, "Saved the replay frame as a PNG."),
        Ok(()) => (ExitCode::SUCCESS, "Offline viewer closed."),
        Err(error) => (ExitCode::FAILURE, failure(error, saving)),
    }
}

fn failure(error: Error, saving: bool) -> &'static str {
    match error {
        Error::LocalPlayers => {
            "Cannot read offline accounts. Check offline-accounts.json beside the executable."
        }
        Error::Device => {
            "Could not start the graphics device. Check the graphics driver and device support."
        }
        Error::Readback(_) | Error::Presentation(_) => "Could not render the replay frame.",
        Error::Export => {
            "Could not save the capture. Choose a new PNG filename in an existing writable folder."
        }
        Error::Phase if saving => {
            "No camera position is available at the requested capture time. Try a later --at-ms value."
        }
        Error::Phase => "The recording has no usable camera position.",
        Error::Recording if saving => {
            "Could not capture the frame. Choose a readable, complete local .kstrpl recording."
        }
        Error::Recording => {
            "Could not open the replay. Choose a readable, complete local .kstrpl recording."
        }
        _ if saving => "Could not capture this frame. Check the recording and the requested time.",
        _ => "Could not play this recording.",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn never(_: Option<PathBuf>, _: Option<(PathBuf, u32)>) -> Result<(), Error> {
        panic!("unexpected viewer launch")
    }

    #[test]
    fn help_and_no_arguments_are_inert() {
        assert!(USAGE.contains("kestrel-client"));
        for args in [vec![], vec!["--help".into()]] {
            assert_eq!(run(&args, never), (ExitCode::SUCCESS, USAGE));
        }
    }

    #[test]
    fn invalid_requests_never_launch_or_echo_input() {
        for args in [
            &["--help", "--sample"][..],
            &["--sample", "--sample"],
            &["--replay"],
            &["--replay", "private.kstrpl", "--sample"],
            &["--replay", "a.kstrpl", "--replay", "b.kstrpl"],
            &["--replay", "private.txt"],
            &["--replay", "private.KSTRPL"],
            &["--replay", "private.kstrPl"],
            &["--replay", "https://example.invalid/private.kstrpl"],
            &["--replay", r"\\server\private.kstrpl"],
            &["--sample", "--account", "private"],
            &["--capture", "frame.png"],
            &["--sample", "--capture"],
            &["--sample", "--capture", "frame.jpg"],
            &["--sample", "--capture", "a.png", "--capture", "b.png"],
            &["--sample", "--at-ms", "0"],
            &["--sample", "--capture", "a.png", "--at-ms"],
            &[
                "--sample",
                "--capture",
                "a.png",
                "--at-ms",
                "0",
                "--at-ms",
                "1",
            ],
        ] {
            let flags: Vec<_> = args.iter().map(OsString::from).collect();
            assert_eq!(run(&flags, never), (ExitCode::from(2), USAGE));
        }
        for time in ["", "-1", "+1", "1.5", "600001", "4294967296"] {
            let args = ["--sample", "--capture", "a.png", "--at-ms", time].map(OsString::from);
            assert_eq!(run(&args, never), (ExitCode::from(2), USAGE));
        }
    }

    #[test]
    fn dispatches_sample_and_selected_file_with_optional_capture() {
        let mut seen = Vec::new();
        for args in [
            &["--sample"][..],
            &["--replay", "local game.kstrpl"],
            &["--sample", "--capture", "first.png"],
            &[
                "--at-ms",
                "600000",
                "--replay",
                "game.kstrpl",
                "--capture",
                "end.png",
            ],
        ] {
            let flags: Vec<_> = args.iter().map(OsString::from).collect();
            let (code, _) = run(&flags, |source, capture| {
                seen.push((source, capture));
                Ok(())
            });
            assert_eq!(code, ExitCode::SUCCESS);
        }
        assert_eq!(
            seen,
            [
                (None, None),
                (Some("local game.kstrpl".into()), None),
                (None, Some(("first.png".into(), 0))),
                (
                    Some("game.kstrpl".into()),
                    Some(("end.png".into(), 600_000))
                ),
            ]
        );
    }

    #[test]
    fn runtime_failure_is_redacted() {
        let args = ["--replay", "private.kstrpl", "--capture", "private.png"].map(OsString::from);
        for (error, hint) in [
            (Error::Recording, "recording"),
            (Error::Device, "graphics"),
            (Error::Phase, "--at-ms"),
            (Error::Export, "new PNG"),
        ] {
            let (code, message) = run(&args, |_, _| Err(error));
            assert_eq!(code, ExitCode::FAILURE);
            assert!(message.contains(hint));
            assert!(!message.contains("private"));
        }
    }

    #[test]
    fn missing_camera_without_capture_omits_the_time_option() {
        let (code, message) = run(&["--sample".into()], |_, _| Err(Error::Phase));
        assert_eq!(code, ExitCode::FAILURE);
        assert!(message.contains("camera position"));
        assert!(!message.contains("--at-ms"));
    }
}
