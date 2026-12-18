// SPDX-License-Identifier: GPL-3.0-only
//! Verify selective HUD exchange through a fresh CLI process for each operation.

use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

const ROOT: &str = "local profiles";
const SOURCE: &str = concat!(
    "/* PRIVATE_MARKER */ #private { x: 899px; }\r\n",
    "#fps { color: #115599; } #keys { color: #99aa22; }\r\n",
);

struct Fixture(PathBuf);

impl Fixture {
    fn new(case: &str) -> Self {
        let base = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/cli-tests");
        fs::create_dir_all(&base).unwrap();
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = base.join(format!("select-{case}-{}-{stamp}", std::process::id()));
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
        let result = child.wait_with_output().unwrap();
        assert_eq!(
            result.status.code(),
            Some(if success { 0 } else { 1 }),
            "{args:?}"
        );
        if !success {
            assert!(result.stdout.is_empty());
            assert!(!result.stderr.is_empty());
        }
        assert!(!String::from_utf8_lossy(&result.stderr).contains("PRIVATE_MARKER"));
        String::from_utf8(result.stdout).unwrap()
    }

    fn ok(&self, args: &[&str]) -> String {
        self.run(args, "", true)
    }

    fn manifest(&self) -> Vec<u8> {
        fs::read(self.0.join(ROOT).join("manifest.json")).unwrap()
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
fn previews_are_read_only_and_cannot_select_an_omitted_display() {
    let cli = Fixture::new("preview");
    cli.run(&["apply", ROOT], SOURCE, true);
    let before = cli.manifest();
    let full = cli.ok(&["export-style", ROOT]);
    assert!(full.contains("kestrel.style.v1"));
    let all = cli.run(&["preview-style"], &full, true);
    assert!(all.contains("#fps") && all.contains("#keys"));
    for (id, other, included, omitted) in [
        ("fps", "keys", "#115599", "#99aa22"),
        ("keys", "fps", "#99aa22", "#115599"),
    ] {
        let single = cli.ok(&["export-style", ROOT, id]);
        assert!(single.contains("kestrel.style.v2"));
        assert!(single.contains(&format!(r#""selection": "{id}""#)));
        let preview = cli.run(&["preview-style"], &single, true);
        assert_eq!(cli.run(&["preview-style", id], &full, true), preview);
        assert_eq!(cli.run(&["preview-style", id], &single, true), preview);
        for text in [&single, &preview] {
            assert!(text.contains(&format!("#{id}")) && text.contains(included));
            assert!(!text.contains(&format!("#{other}")) && !text.contains(omitted));
            assert!(!text.to_lowercase().contains("private") && !text.contains("899px"));
        }
        cli.run(&["preview-style", other], &single, false);
        cli.run(
            &["import-style", ROOT, "Unavailable", other],
            &single,
            false,
        );
        assert_eq!(cli.manifest(), before);
    }
    cli.run(&["export-style", ROOT, "private"], "", false);
    assert_eq!(cli.manifest(), before);
}

#[test]
fn imports_use_builtin_defaults_and_preserve_live_source_and_unrelated_profiles() {
    let cli = Fixture::new("import");
    // Capture built-in styles before changing the installation's Default profile.
    let default_fps = cli.ok(&["export-style", ROOT, "fps"]);
    let default_keys = cli.ok(&["export-style", ROOT, "keys"]);
    cli.run(&["apply", ROOT], SOURCE, true);
    cli.ok(&["create", ROOT, "Inherited", "1"]);
    cli.ok(&["duplicate", ROOT, "1", "Unrelated"]);
    cli.ok(&["select", ROOT, "2"]);
    let full = cli.ok(&["export-style", ROOT]);
    let fps = cli.ok(&["export-style", ROOT, "fps"]);
    let keys = cli.ok(&["export-style", ROOT, "keys"]);
    assert_ne!(fps, default_fps);
    assert_ne!(keys, default_keys);

    cli.run(&["import-style", ROOT, "From full", "fps"], &full, true);
    cli.run(&["import-style", ROOT, "From single"], &keys, true);
    cli.run(&["import-style", ROOT, "Explicit", "keys"], &keys, true);
    let list = cli.ok(&["list", ROOT]);
    for line in [
        "* 2  Inherited (parent 1)",
        "4  From full",
        "5  From single",
        "6  Explicit",
    ] {
        assert!(list.lines().any(|row| row.trim() == line), "{list}");
    }
    assert_eq!(cli.ok(&["show", ROOT]), SOURCE);
    cli.ok(&["select", ROOT, "1"]);
    assert_eq!(cli.ok(&["show", ROOT]), SOURCE);
    cli.ok(&["set", ROOT, "fps", "color", "#345678"]);
    cli.ok(&["set", ROOT, "keys", "color", "#987654"]);
    let updated = cli.ok(&["show", ROOT]);
    assert_ne!(updated, SOURCE);
    cli.ok(&["select", ROOT, "2"]);
    assert_eq!(cli.ok(&["show", ROOT]), updated);
    cli.ok(&["select", ROOT, "3"]);
    assert_eq!(cli.ok(&["show", ROOT]), SOURCE);

    for (id, expected_fps, expected_keys) in [
        ("4", &fps, &default_keys),
        ("5", &default_fps, &keys),
        ("6", &default_fps, &keys),
    ] {
        cli.ok(&["select", ROOT, id]);
        assert_eq!(cli.ok(&["export-style", ROOT, "fps"]), *expected_fps);
        assert_eq!(cli.ok(&["export-style", ROOT, "keys"]), *expected_keys);
        assert!(!cli.ok(&["show", ROOT]).to_lowercase().contains("private"));
    }
}
