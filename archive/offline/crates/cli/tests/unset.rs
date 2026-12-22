// SPDX-License-Identifier: GPL-3.0-only
//! Check persisted edits via fresh CLI processes, including the resolved HUD export.

use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

const ROOT: &str = "portable profiles";
const EARLIER: &str = "/* PRIVATE_MARKER 鳥 */\r\n#fps { color: #125689; /* keep */ x: 16px; }\r\n";
const KEYS: &str = "#keys { color: #feac99; }\r\n";

struct Fixture(PathBuf);

impl Fixture {
    fn new(case: &str) -> Self {
        let base = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/cli-tests");
        fs::create_dir_all(&base).unwrap();
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = base.join(format!("unset-{case}-{}-{stamp}", std::process::id()));
        fs::create_dir(&path).unwrap();
        let cli = Self(path);
        cli.ok(&["init", ROOT]);
        let sheet = format!("{EARLIER}{KEYS}#fps {{ color: #abc123; color: #de4567; }}\r\n");
        cli.run(&["apply", ROOT], sheet.as_bytes(), true);
        assert_eq!(cli.ok(&["show", ROOT]), sheet);
        cli
    }

    fn run(&self, args: &[&str], input: &[u8], success: bool) -> String {
        let mut child = Command::new(env!("CARGO_BIN_EXE_kestrel"))
            .current_dir(&self.0)
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child.stdin.take().unwrap().write_all(input).unwrap();
        let output = child.wait_with_output().unwrap();
        assert_eq!(
            output.status.code(),
            Some(if success { 0 } else { 1 }),
            "{args:?}"
        );
        if !success {
            assert!(output.stdout.is_empty());
            assert!(!output.stderr.is_empty());
            assert!(!String::from_utf8_lossy(&output.stderr).contains("PRIVATE_MARKER"));
        }
        String::from_utf8(output.stdout).unwrap()
    }

    fn ok(&self, args: &[&str]) -> String {
        self.run(args, b"", true)
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        if !std::thread::panicking() {
            let parent = self.0.parent().unwrap().canonicalize().unwrap();
            let expected = parent.join(self.0.file_name().unwrap());
            assert_eq!(self.0.canonicalize().unwrap(), expected);
            fs::remove_dir_all(expected).unwrap();
        }
    }
}

#[test]
fn unset_reveals_one_earlier_winner_at_a_time_and_preserves_comments() {
    let cli = Fixture::new("cascade");
    assert!(cli.ok(&["export-style", ROOT]).contains("#de4567ff"));
    for (removed, winner) in [("#de4567", "#abc123"), ("#abc123", "#125689")] {
        cli.ok(&["unset", ROOT, "fps", "color"]);
        let saved = cli.ok(&["show", ROOT]);
        assert!(saved.starts_with(&format!("{EARLIER}{KEYS}")));
        assert!(!saved.contains(removed));
        let resolved = cli.ok(&["export-style", ROOT]);
        assert!(resolved.contains(&format!("{winner}ff")));
        assert!(resolved.contains("#feac99ff"));
    }
}

#[test]
fn unset_on_an_inheriting_child_is_local_until_explicit_reset() {
    let cli = Fixture::new("inherited");
    let original = cli.ok(&["show", ROOT]);
    cli.ok(&["create", ROOT, "Child", "1"]);
    cli.ok(&["create", ROOT, "Sibling", "1"]);
    cli.ok(&["select", ROOT, "2"]);
    cli.ok(&["unset", ROOT, "fps", "color"]);
    let local = cli.ok(&["show", ROOT]);
    assert!(local.contains("#abc123") && !local.contains("#de4567"));
    assert!(cli.ok(&["list", ROOT]).contains("* 2  Child (parent 1)"));
    cli.ok(&["select", ROOT, "1"]);
    assert_eq!(cli.ok(&["show", ROOT]), original);
    cli.ok(&["set", ROOT, "fps", "color", "#905211"]);
    let changed = cli.ok(&["show", ROOT]);
    assert!(changed.contains("#905211"));
    cli.ok(&["select", ROOT, "3"]);
    assert_eq!(cli.ok(&["show", ROOT]), changed);
    cli.ok(&["select", ROOT, "2"]);
    assert_eq!(cli.ok(&["show", ROOT]), local);
    cli.ok(&["inherit-style", ROOT]);
    assert_eq!(cli.ok(&["show", ROOT]), changed);
}

#[test]
fn missing_or_invalid_targets_never_materialize_a_child_override() {
    let cli = Fixture::new("reject");
    cli.ok(&["create", ROOT, "Child", "1"]);
    cli.ok(&["select", ROOT, "2"]);
    let manifest = cli.0.join(ROOT).join("manifest.json");
    let before = fs::read(&manifest).unwrap();
    for (id, property) in [
        ("fps", "padding"),
        ("keys", "x"),
        ("absent", "color"),
        ("#fps", "color"),
        ("fps", "PRIVATE_MARKER"),
        ("fps", "color; x"),
        ("fps", ""),
    ] {
        cli.run(&["unset", ROOT, id, property], b"", false);
        assert_eq!(fs::read(&manifest).unwrap(), before);
    }
}
