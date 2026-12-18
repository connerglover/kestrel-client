// SPDX-License-Identifier: GPL-3.0-only
//! Display preferences without a GPU. Each command reopens the portable store.

use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

const ROOT: &str = "local profiles";

struct Fixture(PathBuf);

impl Fixture {
    fn new(case: &str) -> Self {
        let base = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/cli-tests");
        fs::create_dir_all(&base).unwrap();
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = base.join(format!("displays-{case}-{}-{stamp}", std::process::id()));
        fs::create_dir(&path).unwrap();
        let cli = Self(path);
        cli.ok(&["init", ROOT]);
        cli
    }

    fn run(&self, args: &[&str], input: &str, success: bool) -> String {
        let mut child = Command::new(env!("CARGO_BIN_EXE_kestrel"))
            .current_dir(&self.0)
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(input.as_bytes())
            .unwrap();
        let out = child.wait_with_output().unwrap();
        assert_eq!(
            out.status.code(),
            Some(if success { 0 } else { 1 }),
            "{args:?}"
        );
        if !success {
            assert!(out.stdout.is_empty());
            assert!(!out.stderr.is_empty());
            assert!(!String::from_utf8_lossy(&out.stderr).contains("PRIVATE_MARKER"));
        }
        String::from_utf8(out.stdout).unwrap()
    }

    fn ok(&self, args: &[&str]) -> String {
        self.run(args, "", true)
    }

    fn manifest(&self) -> Vec<u8> {
        fs::read(self.0.join(ROOT).join("manifest.json")).unwrap()
    }

    fn expect(&self, mode: &str) {
        let before = self.manifest();
        assert_eq!(self.ok(&["displays", ROOT]), format!("Displays: {mode}\n"));
        assert_eq!(self.manifest(), before, "query changed the store");
    }

    fn set(&self, mode: &str) {
        assert_eq!(
            self.ok(&["displays", ROOT, mode]),
            format!("Displays: {mode}\n")
        );
        self.expect(mode);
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
fn mode_changes_are_local_and_duplicates_snapshot_the_named_source() {
    let cli = Fixture::new("selection");
    cli.expect("both");
    cli.ok(&["create", ROOT, "Child", "1"]);
    cli.set("fps");
    cli.ok(&["select", ROOT, "2"]);
    cli.set("keys");
    cli.ok(&["duplicate", ROOT, "1", "Snapshot"]);
    cli.expect("keys");
    cli.ok(&["select", ROOT, "1"]);
    cli.expect("fps");
    cli.set("off");
    cli.ok(&["select", ROOT, "3"]);
    cli.expect("fps");
    cli.set("both");
    cli.ok(&["select", ROOT, "2"]);
    cli.expect("keys");
    cli.ok(&["select", ROOT, "1"]);
    cli.expect("off");
}

#[test]
fn activation_never_travels_with_portable_styles() {
    let cli = Fixture::new("exchange");
    cli.ok(&["set", ROOT, "fps", "color", "#9ca210"]);
    let source = cli.ok(&["show", ROOT]);
    let full = cli.ok(&["export-style", ROOT]);
    let single = cli.ok(&["export-style", ROOT, "fps"]);
    cli.set("off");
    assert_eq!(cli.ok(&["show", ROOT]), source);
    assert_eq!(cli.ok(&["export-style", ROOT]), full);
    assert_eq!(cli.ok(&["export-style", ROOT, "fps"]), single);
    cli.run(&["import-style", ROOT, "Full"], &full, true);
    cli.run(&["import-style", ROOT, "Single"], &single, true);
    cli.expect("off");
    cli.ok(&["select", ROOT, "2"]);
    cli.expect("both");
    assert_eq!(cli.ok(&["export-style", ROOT]), full);
    cli.ok(&["select", ROOT, "3"]);
    cli.expect("both");
    assert_eq!(cli.ok(&["export-style", ROOT, "fps"]), single);
}

#[test]
fn invalid_arguments_do_not_fall_back_to_a_query_or_default() {
    let cli = Fixture::new("invalid");
    cli.set("keys");
    let before = cli.manifest();
    for args in [
        &["displays"][..],
        &["displays", ROOT, ""],
        &["displays", ROOT, "FPS"],
        &["displays", ROOT, "off "],
        &["displays", ROOT, "fps", "keys"],
        &["displays", ROOT, "PRIVATE_MARKER"],
        &["displays", "missing", "both"],
    ] {
        cli.run(args, "", false);
        assert_eq!(cli.manifest(), before);
    }
    assert!(!cli.0.join("missing").exists());
    cli.expect("keys");
}
