// SPDX-License-Identifier: GPL-3.0-only
//! Server restrictions must reject the probe before it takes a display lease.

use kestrel_core::policy::{Destination, warning};
use kestrel_core::profile::{DisplaySet, ProfileStore};
use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const ROOT: &str = "PRIVATE_ROOT profiles";
const OUTPUT: &str = "PRIVATE_OUTPUT.bmp";

struct Fixture(PathBuf);

impl Fixture {
    fn new(case: &str) -> Self {
        let base = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .ancestors()
            .nth(2)
            .unwrap()
            .join("target/cli-tests");
        fs::create_dir_all(&base).unwrap();
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = base.join(format!(
            "probe-policy-{case}-{}-{stamp}",
            std::process::id()
        ));
        fs::create_dir(&dir).unwrap();
        let profile = ProfileStore::init(&dir.join(ROOT)).unwrap();
        assert!(profile.displays().fps && profile.displays().keys);
        Self(dir)
    }

    fn snapshot(&self, root: &str) -> BTreeMap<OsString, (SystemTime, Vec<u8>)> {
        assert!(!self.0.join(OUTPUT).try_exists().unwrap());
        assert_eq!(fs::read_dir(&self.0).unwrap().count(), 1);
        fs::read_dir(self.0.join(root))
            .unwrap()
            .map(|entry| {
                let file = entry.unwrap();
                assert!(file.file_type().unwrap().is_file());
                let modified = file.metadata().unwrap().modified().unwrap();
                (file.file_name(), (modified, fs::read(file.path()).unwrap()))
            })
            .collect()
    }

    fn reject_args(&self, root: &str, args: &[&str]) -> String {
        // A completed display lease would replace the marker with identical
        // bytes. Backdate it to detect that even on coarse file timestamps.
        fs::File::options()
            .write(true)
            .open(self.0.join(root).join("safety"))
            .unwrap()
            .set_modified(UNIX_EPOCH + Duration::from_secs(946_684_800))
            .unwrap();
        let before = self.snapshot(root);
        let output = Command::new(env!("CARGO_BIN_EXE_kestrel"))
            .current_dir(&self.0)
            .arg("probe")
            .args(args)
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(1));
        assert!(output.stdout.is_empty());
        let error = String::from_utf8(output.stderr).unwrap();
        assert!(!error.is_empty());
        assert!(!error.contains("PRIVATE_") && !error.contains("private.bmp"));
        assert_eq!(self.snapshot(root), before);
        error
    }

    fn reject(&self, context: &str, expected: Option<Destination>) {
        let error = self.reject_args(ROOT, &[ROOT, OUTPUT, "--server", context]);
        match expected {
            Some(destination) => assert!(error.contains(warning(destination)), "{context}"),
            None => assert_eq!(error, "Kestrel: invalid server policy context\n"),
        }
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
fn all_server_contexts_block_enabled_displays_before_a_lease() {
    let cli = Fixture::new("contexts");
    for (context, destination) in [
        ("unknown", Destination::Unknown),
        ("proxy", Destination::Proxy),
        ("changed", Destination::Changed),
        ("hypixel", Destination::Hypixel),
        ("minemen", Destination::Minemen),
        ("bedwars-practice", Destination::BedwarsPractice),
        ("unsupported", Destination::Unsupported),
        ("expired", Destination::Expired),
    ] {
        cli.reject(context, Some(destination));
    }
    let profile = ProfileStore::open(&cli.0.join(ROOT)).unwrap();
    assert!(profile.displays().fps && profile.displays().keys);
}

#[test]
fn invalid_contexts_never_echo_or_fall_back_to_an_offline_probe() {
    let cli = Fixture::new("invalid");
    for context in [
        "",
        "Hypixel",
        "proxy ",
        "PRIVATE_HOST.invalid:25565",
        "192.0.2.1",
    ] {
        cli.reject(context, None);
    }
}

#[test]
fn misplaced_server_options_cannot_be_used_as_probe_paths() {
    let cli = Fixture::new("misplaced");
    // A regression should still stop before GPU initialization and workers.
    ProfileStore::open(&cli.0.join(ROOT))
        .unwrap()
        .set_displays(DisplaySet {
            fps: false,
            keys: false,
        })
        .unwrap();
    for args in [
        &[ROOT, "--server=private.bmp"][..],
        &[ROOT, "--server"],
        &[ROOT, "--server", "PRIVATE_CONTEXT", OUTPUT],
        &["--server", "PRIVATE_CONTEXT", ROOT, OUTPUT],
        &[ROOT, OUTPUT, "--server"],
        &[ROOT, OUTPUT, "--server=private.bmp"],
    ] {
        cli.reject_args(ROOT, args);
    }
    // Ensure a misplaced flag in the root slot fails even if that directory
    // happens to contain a real, readable profile.
    fs::rename(cli.0.join(ROOT), cli.0.join("--server")).unwrap();
    cli.reject_args("--server", &["--server", OUTPUT]);
}

#[test]
fn policy_precedes_profile_checks_and_preserves_interrupted_probes() {
    let cli = Fixture::new("interrupted");
    let root = cli.0.join(ROOT);
    ProfileStore::open(&root)
        .unwrap()
        .set_displays(DisplaySet {
            fps: false,
            keys: false,
        })
        .unwrap();
    cli.reject("changed", Some(Destination::Changed));
    drop(ProfileStore::begin_display(&root).unwrap());
    assert!(ProfileStore::open(&root).is_err());
    cli.reject("proxy", Some(Destination::Proxy));
    cli.reject("PRIVATE_HOST", None);
    assert!(ProfileStore::open(&root).is_err());
}
