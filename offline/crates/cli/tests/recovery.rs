// SPDX-License-Identifier: GPL-3.0-only
//! CLI recovery must work without running a display worker or rendering a frame.

use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

const ROOT: &str = "private profiles";
const RECOVER: &[&str] = &["recover-display", ROOT];
const PRIVATE: &str = "PRIVATE-recovery-817";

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
        let path = base.join(format!("recovery-{case}-{}-{stamp}", std::process::id()));
        fs::create_dir(&path).unwrap();
        let fixture = Self(path);
        fixture.run(&["init", ROOT], true);
        fixture
    }

    #[track_caller]
    fn run(&self, args: &[&str], success: bool) -> String {
        let output = Command::new(env!("CARGO_BIN_EXE_kestrel"))
            .current_dir(&self.0)
            .args(args)
            .stdin(Stdio::null())
            .output()
            .unwrap();
        let stdout = String::from_utf8(output.stdout).unwrap();
        let stderr = String::from_utf8(output.stderr).unwrap();
        assert!(!stdout.contains(PRIVATE) && !stderr.contains(PRIVATE));
        assert_eq!(
            output.status.code(),
            Some(if success { 0 } else { 1 }),
            "{args:?}: {stderr}"
        );
        if !success {
            assert!(stdout.is_empty() && !stderr.is_empty());
        }
        stderr
    }

    fn file(&self, name: &str) -> PathBuf {
        self.0.join(ROOT).join(name)
    }

    fn manifest(&self) -> (SystemTime, Vec<u8>) {
        let path = self.file("manifest.json");
        (
            path.metadata().unwrap().modified().unwrap(),
            fs::read(path).unwrap(),
        )
    }

    fn safety(&self) -> Vec<u8> {
        fs::read(self.file("safety")).unwrap()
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
fn fresh_root_rejects_recovery_and_invalid_invocations() {
    let cli = Fixture::new("fresh");
    let manifest = cli.manifest();
    let safety = cli.safety();
    assert_eq!(
        safety,
        b"Kestrel offline v1\nworkers=off\nsources=off\ngrants=none\n"
    );
    for args in [
        RECOVER,
        &["recover-display"],
        &["recover-display", ROOT, "extra"],
        &["recover-display", "missing"],
        &["probe"],
        &["probe", ROOT],
        &["probe", ROOT, "never.bmp", "extra"],
    ] {
        cli.run(args, false);
        assert_eq!(cli.manifest(), manifest);
        assert_eq!(cli.safety(), safety);
        assert_eq!(fs::read_dir(&cli.0).unwrap().count(), 1);
    }
}

#[test]
fn output_preflight_preserves_existing_files_and_rejects_directories() {
    let cli = Fixture::new("output");
    let manifest = cli.manifest();
    let safety = cli.safety();
    let sentinel = cli.0.join("kept.bmp");
    fs::write(&sentinel, PRIVATE).unwrap();
    fs::create_dir(cli.0.join("folder.bmp")).unwrap();
    for dest in ["kept.bmp", "folder.bmp"] {
        for root in [ROOT, "missing"] {
            let error = cli.run(&["probe", root, dest], false);
            assert!(error.contains("choose a fresh output name"));
        }
    }
    let error = cli.run(&["probe", ROOT, "never.txt"], false);
    assert!(error.contains(".bmp"));
    assert_eq!(fs::read_to_string(sentinel).unwrap(), PRIVATE);
    assert!(cli.0.join("folder.bmp").is_dir());
    assert_eq!(fs::read_dir(&cli.0).unwrap().count(), 3);
    assert_eq!(cli.manifest(), manifest);
    assert_eq!(cli.safety(), safety);
}

#[test]
fn interrupted_probe_requires_exclusive_recovery_and_preserves_profiles() {
    let cli = Fixture::new("interrupted");
    cli.run(&["create", ROOT, PRIVATE], true);
    cli.run(&["select", ROOT, "2"], true);
    let manifest = cli.manifest();
    let closed = cli.safety();
    // Simulate an interrupted probe using the v1 record, without a GPU or worker.
    let dirty = [closed.as_slice(), b"display=unclean\n"].concat();
    fs::write(cli.file("safety"), &dirty).unwrap();
    cli.run(&["show", ROOT], false);
    cli.run(&["select", ROOT, "1"], false);
    let writer = File::options()
        .read(true)
        .write(true)
        .open(cli.file("writer.lock"))
        .unwrap();
    writer.try_lock().unwrap();
    cli.run(RECOVER, false);
    assert_eq!(cli.safety(), dirty);
    assert_eq!(cli.manifest(), manifest);
    drop(writer);
    cli.run(RECOVER, true);
    assert_eq!(cli.safety(), closed);
    cli.run(&["show", ROOT], true);
    cli.run(RECOVER, false);
    assert_eq!(cli.manifest(), manifest);
}

#[test]
fn recovery_never_normalizes_an_unknown_safety_record() {
    let cli = Fixture::new("unknown");
    let manifest = cli.manifest();
    let unknown = [
        cli.safety().as_slice(),
        b"display=unclean\n",
        PRIVATE.as_bytes(),
    ]
    .concat();
    fs::write(cli.file("safety"), &unknown).unwrap();
    cli.run(RECOVER, false);
    assert_eq!(cli.safety(), unknown);
    assert_eq!(cli.manifest(), manifest);
}
