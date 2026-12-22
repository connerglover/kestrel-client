//! Exercise only help, argument errors and rejected offline recordings.
use std::{fs, path::Path, process::Command};

fn client(dir: &Path) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_kestrel-client"));
    command.current_dir(dir);
    command
}

#[test]
fn help_and_argument_errors_leave_the_working_directory_empty() {
    let dir = tempfile::tempdir().unwrap();
    let help = client(dir.path()).arg("--help").output().unwrap();
    assert!(help.status.success());
    let usage = std::str::from_utf8(&help.stdout).unwrap();
    for option in ["--replay", "--capture", "--at-ms"] {
        assert!(usage.contains(option));
    }
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
    let empty = client(dir.path()).output().unwrap();
    assert!(empty.status.success());
    assert_eq!(empty.stdout, help.stdout);
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
    for flag in ["--private-option", "--replay"] {
        let error = client(dir.path()).arg(flag).output().unwrap();
        assert_eq!(error.status.code(), Some(2));
        assert!(error.stdout.is_empty());
        assert_eq!(error.stderr, help.stdout);
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
    }
}

#[test]
fn missing_or_truncated_recording_cannot_publish_a_capture() {
    let dir = tempfile::Builder::new()
        .prefix("private-replay-")
        .tempdir()
        .unwrap();
    let input = dir.path().join("input.kstrpl");
    let capture = dir.path().join("new.png");
    assert!(input.is_absolute() && capture.is_absolute());
    let run = || {
        let output = client(dir.path())
            .arg("--replay")
            .arg(&input)
            .arg("--capture")
            .arg(&capture)
            .args(["--at-ms", "0"])
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(1));
        assert!(output.stdout.is_empty());
        let error = String::from_utf8(output.stderr)
            .unwrap()
            .to_ascii_lowercase();
        assert!(error.contains("capture"));
        for private in ["private-replay-", "input.kstrpl", "new.png"] {
            assert!(!error.contains(private), "client echoed a private path");
        }
        assert!(!capture.try_exists().unwrap());
    };
    run();
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);

    // A valid Join at the capture time must not hide a truncated later entry.
    let join = b"\x01\0\0\0\x42\0\0\x01\x02\x04flat\0";
    let mut tape = b"KSTRPL01".to_vec();
    tape.extend(0u32.to_be_bytes());
    tape.extend((join.len() as u32).to_be_bytes());
    tape.extend(join);
    tape.extend(50u32.to_be_bytes());
    tape.extend(2u32.to_be_bytes());
    tape.push(0);
    fs::write(&input, &tape).unwrap();
    run();
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    assert_eq!(fs::read(input).unwrap(), tape);
}
