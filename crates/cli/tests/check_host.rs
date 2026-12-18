// SPDX-License-Identifier: GPL-3.0-only
//! Checking declarations is a read-only comparison, even for a complete offer.

use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

const CLI: &str = env!("CARGO_BIN_EXE_kestrel");
const MATCH: &str = "Declarations match. Host unverified. Gameplay and sign-in unavailable.\n";

fn offer(extra: Option<&str>) -> String {
    let capabilities = [
        "OfflineRights",
        "NativeSession",
        "WorldPersistence",
        "ResourcePacks",
        "TrustedActions",
        "FrameSnapshots",
        "SharedHud",
        "Disconnect",
    ]
    .into_iter()
    .chain(extra)
    .map(|name| format!(r#"{{"name":"{name}","version":{{"major":1,"minor":0}}}}"#))
    .collect::<Vec<_>>()
    .join(",");
    format!(
        r#"{{"schema":1,"edition":"Java","game_version":"1.8.9","runtime":"NativeRust",
            "abi":{{"major":1,"minor":0}},"capabilities":[{capabilities}]}}"#
    )
}

struct Fixture(PathBuf);

impl Fixture {
    fn new(case: &str) -> Self {
        let base = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/cli-tests");
        fs::create_dir_all(&base).unwrap();
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = base.join(format!("host-{case}-{}-{stamp}", std::process::id()));
        fs::create_dir(&path).unwrap();
        Self(path)
    }

    fn check(&self, args: &[&str], input: &[u8], expected: Result<(), &str>) {
        let mut child = Command::new(CLI)
            .current_dir(&self.0)
            .arg("check-host")
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child.stdin.take().unwrap().write_all(input).unwrap();
        let output = child.wait_with_output().unwrap();
        match expected {
            Ok(()) => {
                assert_eq!(output.status.code(), Some(0));
                assert_eq!(output.stdout, MATCH.as_bytes());
                assert!(output.stderr.is_empty());
            }
            Err(message) => {
                assert_eq!(output.status.code(), Some(1));
                assert!(output.stdout.is_empty());
                assert_eq!(output.stderr, format!("Kestrel: {message}\n").as_bytes());
            }
        }
        assert!(fs::read_dir(&self.0).unwrap().next().is_none());
    }

    fn assert_unavailable(&self) {
        let output = Command::new(CLI)
            .current_dir(&self.0)
            .arg("status")
            .output()
            .unwrap();
        assert!(output.status.success() && output.stderr.is_empty());
        let status = String::from_utf8(output.stdout).unwrap();
        assert!(status.contains("Gameplay unavailable"));
        assert!(status.contains("Sign-in unavailable"));
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        if !std::thread::panicking() {
            fs::remove_dir(&self.0).unwrap();
        }
    }
}

#[test]
fn matching_declarations_never_unlock_gameplay_or_sign_in() {
    let cli = Fixture::new("match");
    cli.assert_unavailable();
    cli.check(&["hud"], offer(None).as_bytes(), Ok(()));
    let world = offer(Some("WorldGraph"));
    for mode in ["hud", "world"] {
        cli.check(&[mode], world.as_bytes(), Ok(()));
    }
    cli.assert_unavailable();
}

#[test]
fn incompatible_declarations_report_only_the_static_reason() {
    let cli = Fixture::new("incompatible");
    for (mode, input, reason) in [
        ("world", offer(None), "Missing(WorldGraph)"),
        ("hud", offer(Some("SharedHud")), "Duplicate(SharedHud)"),
        ("hud", offer(Some("PRIVATE_HOOK")), "UnknownCapability"),
        (
            "world",
            offer(None).replace("1.8.9", "PRIVATE_VERSION"),
            "Game",
        ),
    ] {
        cli.check(
            &[mode],
            input.as_bytes(),
            Err(&format!("Incompatible host declarations: {reason}")),
        );
    }
    cli.assert_unavailable();
}

#[test]
fn malformed_input_and_bad_selectors_are_rejected_without_echo() {
    let cli = Fixture::new("invalid");
    for args in [
        &[][..],
        &["HUD"],
        &["PRIVATE_SELECTOR"],
        &["world", "PRIVATE_PATH"],
    ] {
        cli.check(args, b"", Err("choose hud or world"));
    }
    for input in [
        b"".as_slice(),
        b"\xffPRIVATE_BYTES",
        br#"{"token":"PRIVATE_TOKEN"}"#,
    ] {
        cli.check(&["hud"], input, Err("invalid host offer"));
    }
    cli.assert_unavailable();
}

#[test]
fn stdin_limit_rejects_even_a_valid_prefix_with_one_extra_byte() {
    let cli = Fixture::new("limit");
    let mut input = offer(None).into_bytes();
    input.resize(65_536, b' ');
    cli.check(&["hud"], &input, Ok(()));
    input.push(b' ');
    cli.check(&["hud"], &input, Err("invalid host offer"));
    cli.assert_unavailable();
}
