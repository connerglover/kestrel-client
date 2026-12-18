// SPDX-License-Identifier: GPL-3.0-only
//! Exercise the recovery CLI against actual abandoned display leases, without
//! initializing a renderer or starting display workers.

use kestrel_core::profile::ProfileStore;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

const ROOT: &str = "portable profiles";
const OFF: &[&str] = &["recover-display", ROOT, "off"];
const NORMAL: &[&str] = &["recover-display", ROOT];

struct Fixture(PathBuf);

impl Fixture {
    fn new(case: &str) -> Self {
        let base = Path::new(env!("CARGO_MANIFEST_DIR"))
            .ancestors()
            .nth(2)
            .unwrap()
            .join("target/cli-tests");
        fs::create_dir_all(&base).unwrap();
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = base.join(format!("disabled-{case}-{}-{stamp}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let cli = Self(dir);
        cli.ok(&["init", ROOT]);
        cli
    }

    fn root(&self) -> PathBuf {
        self.0.join(ROOT)
    }

    fn interrupt(&self) {
        drop(ProfileStore::begin_display(&self.root()).unwrap());
        assert!(ProfileStore::open(&self.root()).is_err());
    }

    fn ok(&self, args: &[&str]) -> String {
        let out = Command::new(env!("CARGO_BIN_EXE_kestrel"))
            .current_dir(&self.0)
            .args(args)
            .output()
            .unwrap();
        assert!(out.status.success(), "{args:?}: {out:?}");
        String::from_utf8(out.stdout).unwrap()
    }

    fn read(&self, name: &str) -> Vec<u8> {
        fs::read(self.root().join(name)).unwrap()
    }

    fn reject_unchanged(&self, args: &[&str]) {
        let before = self.read("manifest.json");
        let marker = self.read("safety");
        let out = Command::new(env!("CARGO_BIN_EXE_kestrel"))
            .current_dir(&self.0)
            .args(args)
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(1), "{args:?}");
        assert!(out.stdout.is_empty() && !out.stderr.is_empty());
        assert!(!String::from_utf8_lossy(&out.stderr).contains("PRIVATE_MARKER"));
        assert_eq!(self.read("manifest.json"), before);
        assert_eq!(self.read("safety"), marker);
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
fn recover_off_covers_every_profile_and_preserves_live_inheritance() {
    let cli = Fixture::new("mixed");
    let closed = cli.read("safety");
    cli.ok(&["set", ROOT, "fps", "color", "#123456"]);
    let parent = cli.ok(&["show", ROOT]);
    cli.ok(&["create", ROOT, "Child", "1"]);
    cli.ok(&["create", ROOT, "Local", "1"]);
    cli.ok(&["create", ROOT, "Disabled"]);
    cli.ok(&["select", ROOT, "4"]);
    cli.ok(&["displays", ROOT, "off"]);
    let disabled = cli.ok(&["show", ROOT]);
    cli.ok(&["select", ROOT, "3"]);
    cli.ok(&["set", ROOT, "keys", "x", "51px"]);
    cli.ok(&["displays", ROOT, "keys"]);
    let local = cli.ok(&["show", ROOT]);
    assert_ne!(local, parent);
    cli.ok(&["select", ROOT, "2"]);
    cli.ok(&["displays", ROOT, "fps"]);
    let list = cli.ok(&["list", ROOT]);
    cli.interrupt();
    cli.ok(OFF);
    assert_eq!(cli.read("safety"), closed);
    assert_eq!(cli.ok(&["list", ROOT]), list);
    assert_eq!(cli.ok(&["displays", ROOT]), "Displays: off\n");
    for (id, style) in [
        ("1", &parent),
        ("2", &parent),
        ("3", &local),
        ("4", &disabled),
    ] {
        cli.ok(&["select", ROOT, id]);
        assert_eq!(cli.ok(&["show", ROOT]), *style);
        let lease = ProfileStore::begin_display(&cli.root()).unwrap();
        assert!(!lease.displays().fps && !lease.displays().keys);
        lease.finish().unwrap();
        assert_eq!(cli.ok(&["displays", ROOT]), "Displays: off\n");
    }
    cli.ok(&["select", ROOT, "1"]);
    cli.ok(&["set", ROOT, "fps", "color", "#abcdef"]);
    let changed = cli.ok(&["show", ROOT]);
    assert_ne!(changed, parent);
    cli.ok(&["select", ROOT, "2"]);
    assert_eq!(cli.ok(&["show", ROOT]), changed);
    cli.ok(&["select", ROOT, "3"]);
    assert_eq!(cli.ok(&["show", ROOT]), local);
    assert_eq!(cli.ok(&["displays", ROOT]), "Displays: off\n");
}

#[test]
fn legacy_profiles_disable_together_without_prior_display_configuration() {
    let cli = Fixture::new("legacy");
    cli.ok(&["create", ROOT, "Second"]);
    cli.interrupt();
    cli.ok(OFF);
    assert_eq!(cli.ok(&["displays", ROOT]), "Displays: off\n");
    cli.ok(&["select", ROOT, "2"]);
    assert_eq!(cli.ok(&["displays", ROOT]), "Displays: off\n");
    cli.reject_unchanged(OFF);
}

#[test]
fn only_interrupted_recovery_with_exact_off_argument_can_disable_displays() {
    let cli = Fixture::new("locked");
    cli.ok(&["displays", ROOT, "keys"]);
    cli.reject_unchanged(OFF);
    let lease = ProfileStore::begin_display(&cli.root()).unwrap();
    cli.reject_unchanged(OFF);
    drop(lease);
    for args in [
        &["recover-display", ROOT, "fps"][..],
        &["recover-display", ROOT, "keys"],
        &["recover-display", ROOT, "both"],
        &["recover-display", ROOT, "OFF"],
        &["recover-display", ROOT, "off", "extra"],
    ] {
        cli.reject_unchanged(args);
    }
    let before = cli.read("manifest.json");
    cli.ok(NORMAL);
    assert_eq!(cli.read("manifest.json"), before);
    assert_eq!(cli.ok(&["displays", ROOT]), "Displays: keys\n");
}

#[test]
fn damaged_profile_or_safety_record_cannot_be_silently_replaced() {
    for file in ["manifest.json", "safety"] {
        let cli = Fixture::new(file);
        cli.interrupt();
        fs::write(cli.root().join(file), b"PRIVATE_MARKER").unwrap();
        cli.reject_unchanged(OFF);
        assert!(ProfileStore::open(&cli.root()).is_err());
    }
}
