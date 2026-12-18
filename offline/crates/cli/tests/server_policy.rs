// SPDX-License-Identifier: GPL-3.0-only
//! The local policy preview must neither authorize a display nor change preferences.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fs;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

const ROOT: &str = "PRIVATE_ROOT profiles";
const PROFILE: &str = "PRIVATE_PROFILE";
const COMMAND: &str = "server-policy";

struct Fixture(PathBuf);

impl Fixture {
    fn new(case: &str) -> Self {
        let base = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/cli-tests");
        fs::create_dir_all(&base).unwrap();
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = base.join(format!("policy-{case}-{}-{stamp}", std::process::id()));
        fs::create_dir(&path).unwrap();
        let cli = Self(path);
        cli.run(&["init", ROOT], true);
        cli.run(&["create", ROOT, PROFILE, "1"], true);
        cli.run(&["select", ROOT, "2"], true);
        cli
    }

    fn run(&self, args: &[&str], success: bool) -> (String, String) {
        let output = Command::new(env!("CARGO_BIN_EXE_kestrel"))
            .current_dir(&self.0)
            .args(args)
            .stdin(Stdio::null())
            .output()
            .unwrap();
        let stdout = String::from_utf8(output.stdout).unwrap();
        let stderr = String::from_utf8(output.stderr).unwrap();
        for marker in ["PRIVATE_", ".invalid", "192.0.2.1", "2001:db8"] {
            assert!(!stdout.contains(marker) && !stderr.contains(marker));
        }
        assert_eq!(
            output.status.code(),
            Some(if success { 0 } else { 1 }),
            "{args:?}"
        );
        if !success {
            assert!(stdout.is_empty() && !stderr.is_empty());
        }
        (stdout, stderr)
    }

    fn snapshot(&self) -> BTreeMap<OsString, (SystemTime, Vec<u8>)> {
        assert_eq!(fs::read_dir(&self.0).unwrap().count(), 1);
        fs::read_dir(self.0.join(ROOT))
            .unwrap()
            .map(|entry| {
                let file = entry.unwrap();
                assert!(file.file_type().unwrap().is_file());
                let modified = file.metadata().unwrap().modified().unwrap();
                (file.file_name(), (modified, fs::read(file.path()).unwrap()))
            })
            .collect()
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        if !std::thread::panicking() {
            let base = self.0.parent().unwrap().canonicalize().unwrap();
            let expected = base.join(self.0.file_name().unwrap());
            assert_eq!(self.0.canonicalize().unwrap(), expected);
            fs::remove_dir_all(expected).unwrap();
        }
    }
}

#[test]
fn every_context_warns_and_blocks_even_explicitly_enabled_displays() {
    let cli = Fixture::new("contexts");
    for mode in ["both", "fps", "keys", "off"] {
        cli.run(&["displays", ROOT, mode], true);
        let before = cli.snapshot();
        for (name, reason) in [
            ("unknown", "Unknown destination"),
            ("proxy", "Proxy destination"),
            ("changed", "Changed destination"),
            ("hypixel", "Hypixel"),
            ("minemen", "Minemen Club"),
            ("bedwars-practice", "Bedwars Practice"),
            ("unsupported", "Unsupported destination"),
            ("expired", "Expired server policy"),
        ] {
            let (out, err) = cli.run(&[COMMAND, ROOT, name], true);
            assert!(err.is_empty());
            let selected = format!("Profile displays: {mode}");
            assert!(out.lines().any(|line| line == selected), "{name} / {mode}");
            let eligible: Vec<_> = out
                .lines()
                .filter(|line| line.starts_with("Eligible displays:"))
                .collect();
            assert_eq!(eligible, ["Eligible displays: off"], "{name} / {mode}");
            assert!(
                out.lines().any(|line| {
                    line.contains(reason) && line.contains("Optional displays are disabled.")
                }),
                "{name} / {mode}"
            );
            assert_eq!(cli.snapshot(), before, "{name} / {mode}");
        }
        assert_eq!(
            cli.run(&["displays", ROOT], true).0,
            format!("Displays: {mode}\n")
        );
    }
}

#[test]
fn rejects_addresses_and_bad_arguments_without_echo_or_side_effects() {
    let cli = Fixture::new("invalid");
    let before = cli.snapshot();
    for args in [
        &[COMMAND][..],
        &[COMMAND, ROOT],
        &[COMMAND, ROOT, ""],
        &[COMMAND, ROOT, "PRIVATE_ADDRESS.invalid:25565"],
        &[COMMAND, ROOT, "192.0.2.1"],
        &[COMMAND, ROOT, "[2001:db8::1]:25565"],
        &[COMMAND, ROOT, "hypixel.invalid"],
        &[COMMAND, ROOT, "hypixel", "PRIVATE_EXTRA"],
        &[COMMAND, "PRIVATE_MISSING", "unknown"],
    ] {
        cli.run(args, false);
        assert_eq!(cli.snapshot(), before);
    }
}
