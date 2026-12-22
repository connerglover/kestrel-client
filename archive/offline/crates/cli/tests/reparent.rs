// SPDX-License-Identifier: GPL-3.0-only
//! Reopen the store for each operation to check persisted inheritance and selection.

use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output};
use std::time::{SystemTime, UNIX_EPOCH};

const ROOT: &str = "PRIVATE_ROOT profiles";

struct Fixture(PathBuf);

impl Fixture {
    fn new(case: &str) -> Self {
        let base = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/cli-tests");
        fs::create_dir_all(&base).unwrap();
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = base.join(format!("reparent-{case}-{}-{stamp}", std::process::id()));
        fs::create_dir(&path).unwrap();
        let cli = Self(path);
        cli.ok("init", &[]);
        cli.ok("create", &["Branch", "1"]);
        cli.ok("create", &["Practice"]);
        cli.ok("create", &["Leaf", "2"]);
        cli.ok("select", &["3"]);
        cli.ok("set", &["fps", "color", "#4a9dc5"]);
        cli.ok("displays", &["off"]);
        cli.ok("select", &["2"]);
        cli.ok("displays", &["keys"]);
        cli
    }

    fn run(&self, command: &str, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_kestrel"))
            .current_dir(&self.0)
            .args([command, ROOT])
            .args(args)
            .output()
            .unwrap()
    }

    fn ok(&self, command: &str, args: &[&str]) -> String {
        let out = self.run(command, args);
        assert!(out.status.success() && out.stderr.is_empty(), "{out:?}");
        String::from_utf8(out.stdout).unwrap()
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
fn moving_a_branch_updates_descendants_and_detaching_freezes_the_resolved_style() {
    let cli = Fixture::new("branch");
    let old = cli.ok("show", &[]);
    cli.ok("select", &["3"]);
    let practice = cli.ok("show", &[]);
    assert_ne!(practice, old);
    cli.ok("select", &["4"]);
    assert_eq!(cli.ok("show", &[]), old);

    cli.ok("reparent", &["2", "3"]);
    let list = cli.ok("list", &[]);
    assert!(list.contains("2  Branch (parent 3)"));
    assert!(list.contains("* 4  Leaf (parent 2)"));
    assert_eq!(cli.ok("show", &[]), practice);
    assert_eq!(cli.ok("displays", &[]), "Displays: both\n");

    cli.ok("select", &["3"]);
    assert_eq!(cli.ok("displays", &[]), "Displays: off\n");
    cli.ok("set", &["keys", "x", "42px"]);
    let updated = cli.ok("show", &[]);
    assert_ne!(updated, practice);
    cli.ok("select", &["2"]);
    assert_eq!(cli.ok("show", &[]), updated);
    cli.ok("reparent", &["2", "none"]);
    assert!(
        cli.ok("list", &[])
            .lines()
            .any(|line| line == "* 2  Branch")
    );
    assert_eq!(cli.ok("displays", &[]), "Displays: keys\n");

    cli.ok("select", &["3"]);
    cli.ok("set", &["keys", "x", "73px"]);
    assert_ne!(cli.ok("show", &[]), updated);
    cli.ok("select", &["4"]);
    assert_eq!(cli.ok("show", &[]), updated);
    cli.ok("select", &["1"]);
    assert_eq!(cli.ok("show", &[]), old);
}

#[test]
fn moving_an_override_keeps_it_until_explicitly_reset() {
    let cli = Fixture::new("override");
    cli.ok("set", &["fps", "color", "#ef7120"]);
    let local = cli.ok("show", &[]);
    cli.ok("reparent", &["2", "3"]);
    assert!(cli.ok("list", &[]).contains("* 2  Branch (parent 3)"));
    assert_eq!(cli.ok("show", &[]), local);
    cli.ok("select", &["3"]);
    let parent = cli.ok("show", &[]);
    assert_ne!(parent, local);
    cli.ok("select", &["4"]);
    assert_eq!(cli.ok("show", &[]), local);
    cli.ok("select", &["2"]);
    cli.ok("inherit-style", &[]);
    assert_eq!(cli.ok("show", &[]), parent);
    assert_eq!(cli.ok("displays", &[]), "Displays: keys\n");
}

#[test]
fn cycles_unknown_ids_and_bad_arguments_are_private_and_atomic() {
    let cli = Fixture::new("invalid");
    let list = cli.ok("list", &[]);
    assert!(list.contains("* 2  Branch (parent 1)"));
    let root = cli.0.join(ROOT);
    let manifest = fs::read(root.join("manifest.json")).unwrap();
    let marker = fs::read(root.join("safety")).unwrap();
    for args in [
        &["1", "4"][..],
        &["2", "2"],
        &["2", "4"],
        &["0", "none"],
        &["2", "0"],
        &["99", "1"],
        &["2", "99"],
        &["18446744073709551616", "1"],
        &["2", "-1"],
        &["2", ""],
        &["PRIVATE_ID", "none"],
        &["2", "PRIVATE_PARENT"],
        &["2", "none", "PRIVATE_EXTRA"],
        &["2"],
        &[],
    ] {
        let output = cli.run("reparent", args);
        assert_eq!(output.status.code(), Some(1), "{args:?}");
        assert!(output.stdout.is_empty());
        let error = String::from_utf8(output.stderr).unwrap();
        assert!(!error.is_empty() && !error.contains("PRIVATE_"));
        assert_eq!(fs::read(root.join("manifest.json")).unwrap(), manifest);
        assert_eq!(fs::read(root.join("safety")).unwrap(), marker);
        assert_eq!(cli.ok("list", &[]), list);
    }
}
