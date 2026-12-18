// SPDX-License-Identifier: GPL-3.0-only
//! Every operation reopens the same portable store in a new CLI process.

use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

const ROOT: &str = "portable profiles";

struct Fixture(PathBuf);

impl Fixture {
    fn new(case: &str) -> Self {
        let base = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/cli-tests");
        fs::create_dir_all(&base).unwrap();
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = base.join(format!("rename-{case}-{}-{stamp}", std::process::id()));
        fs::create_dir(&path).unwrap();
        let cli = Self(path);
        cli.run(&["init", ROOT], true);
        cli
    }

    fn run(&self, args: &[&str], success: bool) -> String {
        let out = Command::new(env!("CARGO_BIN_EXE_kestrel"))
            .current_dir(&self.0)
            .args(args)
            .output()
            .unwrap();
        assert_eq!(
            out.status.code(),
            Some(if success { 0 } else { 1 }),
            "{args:?} returned {out:?}"
        );
        if !success {
            assert!(out.stdout.is_empty());
            assert!(!out.stderr.is_empty());
            assert!(!String::from_utf8_lossy(&out.stderr).contains("PRIVATE_MARKER"));
        }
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
fn renaming_a_parent_preserves_links_and_selected_sibling_after_restart() {
    let cli = Fixture::new("links");
    cli.run(&["create", ROOT, "Practice", "1"], true);
    cli.run(&["create", ROOT, "Tournament", "1"], true);
    cli.run(&["create", ROOT, "Warmup", "2"], true);
    cli.run(&["select", ROOT, "3"], true);
    cli.run(&["set", ROOT, "fps", "color", "#f3aa19"], true);
    let sibling = cli.run(&["show", ROOT], true);

    cli.run(&["rename", ROOT, "2", "Practice EU"], true);
    let list = cli.run(&["list", ROOT], true);
    let rows: Vec<_> = list.lines().map(str::trim).collect();
    assert_eq!(
        rows,
        [
            "1  Default",
            "2  Practice EU (parent 1)",
            "* 3  Tournament (parent 1)",
            "4  Warmup (parent 2)",
        ]
    );
    assert_eq!(cli.run(&["show", ROOT], true), sibling);

    // Verify the live link through the renamed profile, not only its label.
    cli.run(&["select", ROOT, "1"], true);
    cli.run(&["set", ROOT, "fps", "color", "#326bc7"], true);
    let changed = cli.run(&["show", ROOT], true);
    assert_ne!(changed, sibling);
    cli.run(&["select", ROOT, "4"], true);
    assert_eq!(cli.run(&["show", ROOT], true), changed);
    cli.run(&["select", ROOT, "3"], true);
    let limit = "鳥".repeat(64);
    cli.run(&["rename", ROOT, "3", &limit], true);
    assert!(
        cli.run(&["list", ROOT], true)
            .contains(&format!("* 3  {limit} (parent 1)"))
    );
    assert_eq!(cli.run(&["show", ROOT], true), sibling);
}

#[test]
fn invalid_names_conflicts_and_unknown_ids_never_rewrite_the_store() {
    let cli = Fixture::new("conflicts");
    cli.run(&["create", ROOT, "Café", "1"], true);
    let manifest = cli.0.join(ROOT).join("manifest.json");
    let before = fs::read(&manifest).unwrap();
    for name in [
        "",
        ".",
        "..",
        " ",
        " leading",
        "trailing ",
        "a/b",
        "a\\b",
        "PRIVATE_MARKER\n",
        "a\u{202e}b",
        "Café",
        "CAFÉ",
        &"鳥".repeat(65),
    ] {
        cli.run(&["rename", ROOT, "1", name], false);
        assert_eq!(fs::read(&manifest).unwrap(), before);
    }
    for id in ["0", "3", "-1", "name", "18446744073709551616"] {
        cli.run(&["rename", ROOT, id, "PRIVATE_MARKER"], false);
        assert_eq!(fs::read(&manifest).unwrap(), before);
    }
}
