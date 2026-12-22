// SPDX-License-Identifier: GPL-3.0-only

use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

const STYLE: &str = "#fps { color: #123456; }\n";

// Each operation starts a new process with a private working directory. An
// unexpected fallback to a relative data root is visible beside the fixture.
struct Sandbox(PathBuf);

impl Sandbox {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let base = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/cli-tests");
        fs::create_dir_all(&base).unwrap();
        let time = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let case = NEXT.fetch_add(1, Ordering::Relaxed);
        let path = base.join(format!("profiles-{}-{time}-{case}", std::process::id()));
        fs::create_dir(&path).unwrap();
        Self(path)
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
        assert!(
            output.status.code().is_some(),
            "{args:?} terminated abnormally"
        );
        assert_eq!(output.status.success(), success, "{args:?}: {output:?}");
        String::from_utf8(output.stdout).unwrap()
    }

    fn ok(&self, args: &[&str]) -> String {
        self.run(args, b"", true)
    }

    fn entries(&self) -> Vec<String> {
        let mut names: Vec<_> = fs::read_dir(&self.0)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }
}

impl Drop for Sandbox {
    fn drop(&mut self) {
        if std::thread::panicking() {
            return; // Keep failed fixtures for diagnosis.
        }
        // Only remove the directory created exclusively for this test.
        let base = self.0.parent().unwrap().canonicalize().unwrap();
        let expected = base.join(self.0.file_name().unwrap());
        if self.0.canonicalize().is_ok_and(|actual| actual == expected) {
            fs::remove_dir_all(expected).unwrap();
        }
    }
}

#[test]
fn status_and_failed_reads_do_not_initialize_a_store() {
    let cli = Sandbox::new();
    assert!(cli.ok(&["status"]).to_lowercase().contains("unavailable"));
    cli.run(&["show", "missing"], b"", false);
    assert!(cli.entries().is_empty());
}

#[test]
fn selection_and_edits_survive_restart_and_duplicates_are_independent() {
    let cli = Sandbox::new();
    let root = "portable profiles";
    cli.ok(&["init", root]);
    cli.run(&["apply", root], STYLE.as_bytes(), true);
    assert_eq!(cli.ok(&["show", root]), STYLE);

    cli.ok(&["create", root, "Practice", "1"]);
    cli.ok(&["duplicate", root, "1", "Saved copy"]);
    let profiles = cli.ok(&["list", root]);
    assert!(profiles.contains("Practice") && profiles.contains("Saved copy"));

    cli.ok(&["select", root, "1"]);
    cli.ok(&["set", root, "fps", "color", "#987654"]);
    let edited = cli.ok(&["show", root]);
    assert!(edited.contains("#987654"));
    cli.ok(&["select", root, "3"]);
    assert_eq!(cli.ok(&["show", root]), STYLE);
    cli.ok(&["select", root, "1"]);
    assert_eq!(cli.ok(&["show", root]), edited);
    assert_eq!(cli.entries(), [root]);
}

#[test]
fn inherit_style_restores_live_parent_updates_only_for_the_selected_child() {
    let cli = Sandbox::new();
    let root = "style reset";
    cli.ok(&["init", root]);
    cli.run(&["apply", root], STYLE.as_bytes(), true);
    cli.ok(&["create", root, "Practice", "1"]);
    cli.ok(&["create", root, "Tournament", "1"]);
    cli.ok(&["select", root, "2"]);
    cli.ok(&["set", root, "fps", "color", "#abcdef"]);
    let practice = cli.ok(&["show", root]);
    cli.ok(&["select", root, "3"]);
    cli.ok(&["set", root, "fps", "color", "#fedcba"]);
    assert_ne!(cli.ok(&["show", root]), STYLE);

    // A failed selection must leave Tournament as the only reset target.
    cli.run(&["select", root, "99"], b"", false);
    cli.ok(&["inherit-style", root]);
    assert_eq!(cli.ok(&["show", root]), STYLE);
    assert!(
        cli.ok(&["list", root])
            .lines()
            .any(|l| l.starts_with("* 3 "))
    );

    // A value copied at reset time would pass the first check but fail here.
    cli.ok(&["select", root, "1"]);
    cli.ok(&["set", root, "fps", "color", "#987654"]);
    let changed = cli.ok(&["show", root]);
    assert_ne!(changed, STYLE);
    cli.ok(&["select", root, "3"]);
    assert_eq!(cli.ok(&["show", root]), changed);
    cli.ok(&["select", root, "2"]);
    assert_eq!(cli.ok(&["show", root]), practice);
}

#[test]
fn inherit_style_rejects_parentless_or_stale_selections_without_rewriting() {
    let cli = Sandbox::new();
    let root = "local";
    let manifest = cli.0.join(root).join("manifest.json");
    cli.ok(&["init", root]);
    cli.run(&["apply", root], STYLE.as_bytes(), true);
    cli.ok(&["create", root, "Child", "1"]);
    cli.ok(&["duplicate", root, "2", "Detached"]);
    for id in ["1", "3"] {
        cli.ok(&["select", root, id]);
        let before = fs::read(&manifest).unwrap();
        cli.run(&["inherit-style", root], b"", false);
        assert_eq!(fs::read(&manifest).unwrap(), before);
        assert_eq!(cli.ok(&["show", root]), STYLE);
    }

    // Simulate an externally damaged selection in this test's private store.
    // Reset must fail closed instead of falling back to the last valid child.
    cli.ok(&["select", root, "2"]);
    let valid = fs::read_to_string(&manifest).unwrap();
    let stale = valid.replacen(r#""selected_profile":2"#, r#""selected_profile":99"#, 1);
    assert_ne!(stale, valid);
    fs::write(&manifest, &stale).unwrap();
    cli.run(&["inherit-style", root], b"", false);
    assert_eq!(fs::read_to_string(&manifest).unwrap(), stale);
}

#[test]
fn empty_pipe_cannot_clear_a_selected_override_or_break_inheritance() {
    let cli = Sandbox::new();
    let root = "local";
    let manifest = cli.0.join(root).join("manifest.json");
    cli.ok(&["init", root]);
    cli.run(&["apply", root], STYLE.as_bytes(), true);
    cli.ok(&["create", root, "Child", "1"]);
    cli.ok(&["select", root, "2"]);
    cli.ok(&["set", root, "fps", "color", "#abcdef"]);

    let failed_output = cli.run(&["show", "missing"], b"", false);
    assert!(failed_output.is_empty());
    let before = fs::read(&manifest).unwrap();
    let empty_inputs = [
        failed_output.as_bytes(),
        b" \t\r\n",
        "\u{2003}".as_bytes(),
        b"/* #fps { x: 8px; } */",
        b"#fps {} #keys {}",
        b"/* header */ #fps { /* x: 1px; */ }",
    ];
    for input in empty_inputs {
        assert!(cli.run(&["apply", root], input, false).is_empty());
        assert_eq!(fs::read(&manifest).unwrap(), before);
    }

    cli.ok(&["inherit-style", root]);
    assert_eq!(cli.ok(&["show", root]), STYLE);
    let inherited = fs::read(&manifest).unwrap();
    for input in empty_inputs {
        cli.run(&["apply", root], input, false);
        assert_eq!(fs::read(&manifest).unwrap(), inherited);
    }
}

#[test]
fn apply_keeps_comments_and_explicit_defaults_even_without_a_visible_change() {
    let cli = Sandbox::new();
    let root = "local";
    cli.ok(&["init", root]);
    for source in [
        "/* chosen defaults */ #fps { x: 0px; } #keys {}\n",
        "#custom { opacity: 1; /* retained */ }\n",
    ] {
        cli.run(&["apply", root], source.as_bytes(), true);
        assert_eq!(cli.ok(&["show", root]), source);
    }
}

#[test]
fn rejected_edits_leave_the_last_valid_profile_intact() {
    let cli = Sandbox::new();
    cli.ok(&["init", "local"]);
    cli.run(&["apply", "local"], STYLE.as_bytes(), true);
    for args in [
        &["select", "local", "2"][..],
        &["select", "local", "-1"],
        &["duplicate", "local", "99", "Unexpected"],
        &["create", "local", "Unexpected", "99"],
        &["set", "local", "fps", "color", "#invalid"],
        &["set", "local", "fps", "opacity", "broken"],
    ] {
        cli.run(args, b"", false);
        assert_eq!(cli.ok(&["show", "local"]), STYLE);
    }
    for input in [b"#fps { color: #000000;".as_slice(), b"\xff"] {
        cli.run(&["apply", "local"], input, false);
        assert_eq!(cli.ok(&["show", "local"]), STYLE);
    }
    assert!(!cli.ok(&["list", "local"]).contains("Unexpected"));
    assert_eq!(cli.entries(), ["local"]);
}

#[test]
fn portable_roots_do_not_share_profile_data() {
    let cli = Sandbox::new();
    cli.ok(&["init", "first"]);
    cli.ok(&["init", "second"]);
    let untouched = cli.ok(&["show", "second"]);
    cli.ok(&["create", "first", "First only"]);
    cli.run(&["apply", "first"], STYLE.as_bytes(), true);
    assert!(cli.ok(&["list", "first"]).contains("First only"));
    assert!(!cli.ok(&["list", "second"]).contains("First only"));
    assert_eq!(cli.ok(&["show", "second"]), untouched);
    assert_eq!(cli.entries(), ["first", "second"]);
}
