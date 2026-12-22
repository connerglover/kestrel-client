// SPDX-License-Identifier: GPL-3.0-only
//! Drive the packaged CLI protocol with a real stdin pipe and a fresh local store.

use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use kestrel_core::share::{Selection, preview_selected};

const ROOT: &str = "private profiles";
const SOURCE: &str = "local style.json";
const PROMPT: &str = "Type import to create this profile, or press Enter to cancel.";
const LIMIT: Duration = Duration::from_secs(10);

struct Fixture(PathBuf);

impl Fixture {
    fn new(case: &str) -> Self {
        let base = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/cli-tests");
        fs::create_dir_all(&base).unwrap();
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = base.join(format!("review-{case}-{}-{stamp}", std::process::id()));
        fs::create_dir(&path).unwrap();
        let cli = Self(path);
        cli.ok(&["init", ROOT]);
        cli.ok(&["set", ROOT, "fps", "color", "#115599"]);
        cli.ok(&["set", ROOT, "keys", "color", "#99aa22"]);
        let source = cli.ok(&["export-style", ROOT]);
        let mut options = fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        options
            .open(cli.0.join(SOURCE))
            .unwrap()
            .write_all(source.as_bytes())
            .unwrap();
        cli
    }

    fn command(&self) -> Command {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_kestrel"));
        cmd.current_dir(&self.0);
        cmd
    }

    fn ok(&self, args: &[&str]) -> String {
        let output = self.command().args(args).output().unwrap();
        assert!(output.status.success(), "{args:?}: {output:?}");
        String::from_utf8(output.stdout).unwrap()
    }

    fn manifest(&self) -> Vec<u8> {
        fs::read(self.0.join(ROOT).join("manifest.json")).unwrap()
    }

    fn review(&self, selection: Selection) -> Pending {
        let source = fs::read(self.0.join(SOURCE)).unwrap();
        let expected = preview_selected(&source, selection).unwrap();
        let before = self.manifest();
        let mut cmd = self.command();
        cmd.args(["review-style", ROOT, "Snapshot", SOURCE]);
        match selection {
            Selection::Both => {}
            Selection::Fps => {
                cmd.arg("fps");
            }
            Selection::Keys => {
                cmd.arg("keys");
            }
        }
        let mut pending = Pending(
            cmd.stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .unwrap(),
        );

        // Do not write or close stdin until the prompt arrives. A buffered
        // prompt must fail the test instead of deadlocking the suite.
        let stdout = pending.0.stdout.take().unwrap();
        let (tx, rx) = mpsc::channel();
        thread::spawn(move || {
            let mut reader = BufReader::new(stdout);
            let mut preview = String::new();
            loop {
                let mut line = String::new();
                if reader.read_line(&mut line).unwrap() == 0 {
                    return;
                }
                if line.trim_end_matches(['\r', '\n']) == PROMPT {
                    let _ = tx.send(preview);
                    // Keep the pipe open for any completion message.
                    let _ = std::io::copy(&mut reader, &mut std::io::sink());
                    return;
                }
                preview.push_str(&line);
            }
        });
        let shown = rx
            .recv_timeout(LIMIT)
            .expect("review prompt missing or not flushed");
        assert!(
            shown.contains(&expected),
            "expected {expected:?} in {shown:?}"
        );
        match selection {
            Selection::Fps => assert!(!shown.contains("#keys")),
            Selection::Keys => assert!(!shown.contains("#fps")),
            Selection::Both => {}
        }
        assert_eq!(self.manifest(), before);
        assert!(pending.0.try_wait().unwrap().is_none());
        pending
    }
}

struct Pending(Child);

impl Pending {
    fn answer(mut self, line: &[u8], success: bool) {
        let mut input = self.0.stdin.take().unwrap();
        input.write_all(line).unwrap();
        // A full line must complete without waiting for EOF.
        if !line.ends_with(b"\n") {
            drop(input);
        }
        let start = std::time::Instant::now();
        let status = loop {
            if let Some(status) = self.0.try_wait().unwrap() {
                break status;
            }
            assert!(start.elapsed() < LIMIT, "timed out after review answer");
            thread::sleep(Duration::from_millis(10));
        };
        let mut error = String::new();
        self.0
            .stderr
            .take()
            .unwrap()
            .read_to_string(&mut error)
            .unwrap();
        assert_eq!(status.code(), Some(if success { 0 } else { 1 }), "{error}");
        if !success {
            assert!(!error.is_empty());
        }
    }
}

impl Drop for Pending {
    fn drop(&mut self) {
        if !matches!(self.0.try_wait(), Ok(Some(_))) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        if !thread::panicking() {
            let parent = self.0.parent().unwrap().canonicalize().unwrap();
            let expected = parent.join(self.0.file_name().unwrap());
            assert_eq!(self.0.canonicalize().unwrap(), expected);
            fs::remove_dir_all(expected).unwrap();
        }
    }
}

#[test]
fn only_exact_confirmation_creates_a_profile() {
    let cli = Fixture::new("cancel");
    let before = cli.manifest();
    for answer in [
        "",
        "import",
        "\n",
        "Import\n",
        " import\n",
        "import \n",
        "no\nimport\n",
    ] {
        cli.review(Selection::Both).answer(answer.as_bytes(), true);
        assert_eq!(cli.manifest(), before, "{answer:?}");
    }
    let full = cli.ok(&["export-style", ROOT]);
    cli.review(Selection::Both).answer(b"import\n", true);
    let list = cli.ok(&["list", ROOT]);
    assert!(list.contains("* 1  Default"));
    assert!(list.lines().any(|line| line.trim() == "2  Snapshot"));
    cli.ok(&["select", ROOT, "2"]);
    assert_eq!(cli.ok(&["export-style", ROOT]), full);
}

#[test]
fn selected_review_uses_builtin_defaults_and_remains_independent() {
    for (selection, chosen, omitted) in [
        (Selection::Fps, "fps", "keys"),
        (Selection::Keys, "keys", "fps"),
    ] {
        let cli = Fixture::new(chosen);
        let source = cli.ok(&["export-style", ROOT, chosen]);
        let original = cli.ok(&["show", ROOT]);
        cli.ok(&["create", ROOT, "Fresh"]);
        cli.ok(&["select", ROOT, "2"]);
        let builtin = cli.ok(&["export-style", ROOT, omitted]);
        cli.ok(&["select", ROOT, "1"]);
        assert_ne!(cli.ok(&["export-style", ROOT, omitted]), builtin);
        cli.review(selection).answer(b"import\r\n", true);
        let list = cli.ok(&["list", ROOT]);
        assert!(list.contains("* 1  Default"));
        assert!(list.lines().any(|line| line.trim() == "3  Snapshot"));
        assert_eq!(cli.ok(&["show", ROOT]), original);
        cli.ok(&["set", ROOT, chosen, "color", "#555555"]);
        cli.ok(&["select", ROOT, "3"]);
        assert_eq!(cli.ok(&["export-style", ROOT, chosen]), source);
        assert_eq!(cli.ok(&["export-style", ROOT, omitted]), builtin);
    }
}

#[test]
fn changing_valid_source_bytes_after_preview_refuses_import() {
    let cli = Fixture::new("changed-source");
    let before = cli.manifest();
    let review = cli.review(Selection::Fps);
    let path = cli.0.join(SOURCE);
    let original = fs::read_to_string(&path).unwrap();
    let changed = original.replace("#115599", "#225588");
    assert_ne!(changed, original);
    preview_selected(changed.as_bytes(), Selection::Fps).unwrap();
    fs::write(&path, &changed).unwrap();
    review.answer(b"import\n", false);
    assert_eq!(cli.manifest(), before);
    assert_eq!(fs::read_to_string(path).unwrap(), changed);
}

#[test]
fn competing_process_commit_survives_stale_review() {
    let cli = Fixture::new("changed-store");
    let before = cli.manifest();
    let review = cli.review(Selection::Keys);
    cli.ok(&["create", ROOT, "Concurrent"]);
    let committed = cli.manifest();
    assert_ne!(committed, before);
    review.answer(b"import\n", false);
    assert_eq!(cli.manifest(), committed);
    let list = cli.ok(&["list", ROOT]);
    assert!(list.contains("Concurrent"));
    assert!(!list.contains("Snapshot"));
}
