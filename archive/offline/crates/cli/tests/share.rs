// SPDX-License-Identifier: GPL-3.0-only
//! Exercise sharing solely through the shipped command line and on-disk files.

use std::collections::BTreeMap;
use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

const ROOT: &str = "private root";
const PREVIEW: &[&str] = &["preview-style"];
const IMPORT: &[&str] = &["import-style", ROOT, "Snapshot"];

struct Fixture(PathBuf);

impl Fixture {
    fn new(case: &str) -> Self {
        let base = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/cli-tests");
        fs::create_dir_all(&base).unwrap();
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = base.join(format!("share-{case}-{}-{stamp}", std::process::id()));
        fs::create_dir(&path).unwrap();
        let cli = Self(path);
        cli.ok(&["init", ROOT]);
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
        let out = child.wait_with_output().unwrap();
        assert_eq!(
            out.status.code(),
            Some(if success { 0 } else { 1 }),
            "{args:?}: {out:?}"
        );
        if !success {
            assert!(out.stdout.is_empty(), "partial output for {args:?}");
            assert!(!out.stderr.is_empty());
        }
        assert!(!String::from_utf8_lossy(&out.stderr).contains("PRIVATE_MARKER"));
        String::from_utf8(out.stdout).unwrap()
    }

    fn ok(&self, args: &[&str]) -> String {
        self.run(args, b"", true)
    }

    // Catch stray files, partial profiles and rewrites of identical contents.
    fn snapshot(&self) -> BTreeMap<PathBuf, (SystemTime, Vec<u8>)> {
        assert_eq!(fs::read_dir(&self.0).unwrap().count(), 1);
        fs::read_dir(self.0.join(ROOT))
            .unwrap()
            .map(|entry| {
                let file = entry.unwrap();
                assert!(file.file_type().unwrap().is_file());
                let modified = file.metadata().unwrap().modified().unwrap();
                (file.path(), (modified, fs::read(file.path()).unwrap()))
            })
            .collect()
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
fn inherited_export_reveals_only_effective_hud_values() {
    let cli = Fixture::new("inherit");
    let source = concat!(
        "/* PRIVATE_MARKER C:/users/example */\r\n",
        "#private_id { x: 157px; } #fps { color:#feefaa; }\r\n",
        "#keys { background: #141b20ac; } #fps { color: #123456; }\r\n",
    );
    cli.run(&["apply", ROOT], source.as_bytes(), true);
    cli.ok(&["create", ROOT, "PRIVATE_MARKER", "1"]);
    cli.ok(&["select", ROOT, "2"]);
    let before = cli.snapshot();
    let json = cli.ok(&["export-style", ROOT]);
    let preview = cli.run(PREVIEW, json.as_bytes(), true);
    assert_eq!(before, cli.snapshot());
    assert!(preview.is_ascii());
    let lower = preview.to_ascii_lowercase();
    for required in ["#fps", "#keys", "#123456", "#141b20ac"] {
        assert!(lower.contains(required), "{preview}");
    }
    for private in ["private", "feefaa", "157px", "users", "/*"] {
        assert!(!lower.contains(private), "{preview}");
    }
    // The canonical alphabet uses only printable ASCII and newlines, so
    // Debug escaping and JSON string escaping agree for this fixture.
    assert_eq!(
        json.trim_end(),
        format!("{{\n  \"format\": \"kestrel.style.v1\",\n  \"kss\": {preview:?}\n}}")
    );

    let result = cli.run(IMPORT, json.as_bytes(), true);
    assert_eq!(result.trim_end(), "Created 3");
    // Init, apply, create, select and import each publish one revision.
    let manifest = fs::read_to_string(cli.0.join(ROOT).join("manifest.json")).unwrap();
    assert!(manifest.contains(r#""revision":5,"#));
    assert_eq!(cli.ok(&["show", ROOT]), source);
    let list = cli.ok(&["list", ROOT]);
    assert!(list.lines().any(|line| line.starts_with("* 2 ")));
    assert!(list.lines().any(|line| line.trim() == "3  Snapshot"));

    // Every call reopens the store. Editing the parent must change the
    // inheriting child but leave the imported snapshot untouched.
    cli.ok(&["select", ROOT, "1"]);
    cli.ok(&["set", ROOT, "fps", "color", "#987654"]);
    cli.ok(&["select", ROOT, "2"]);
    assert_ne!(cli.ok(&["export-style", ROOT]), json);
    cli.ok(&["select", ROOT, "3"]);
    assert_eq!(cli.ok(&["show", ROOT]), preview);
    assert_eq!(cli.ok(&["export-style", ROOT]), json);
}

#[test]
fn rejection_never_publishes_a_profile_or_changes_local_files() {
    let cli = Fixture::new("reject");
    let before = cli.snapshot();
    let json = cli.ok(&["export-style", ROOT]);
    // Oversize input is otherwise valid. Truncating at 8192 would accept it.
    let mut padded = json.as_bytes().to_vec();
    padded.resize(8192, b' ');
    cli.run(PREVIEW, &padded, true);
    padded.push(b' ');
    let cases = [
        padded,
        vec![0xff],
        b"{".to_vec(),
        format!("{json}{{}}").into_bytes(),
        json.replace("kestrel.style.v1", "kestrel.style.v2")
            .into_bytes(),
        json.replacen('{', r#"{"grants":["PRIVATE_MARKER"],"#, 1)
            .into_bytes(),
        json.replacen('{', r#"{"kss":"","#, 1).into_bytes(),
        json.replacen("#fps", "/*PRIVATE_MARKER*/#fps", 1)
            .into_bytes(),
        json.replacen("#fps", "#other{}#fps", 1).into_bytes(),
    ];
    for invalid in cases {
        for command in [PREVIEW, IMPORT] {
            cli.run(command, &invalid, false);
            assert_eq!(cli.snapshot(), before);
        }
    }
    for name in ["Default", "dEfAuLt", "../escape"] {
        cli.run(&["import-style", ROOT, name], json.as_bytes(), false);
        assert_eq!(cli.snapshot(), before);
    }
    assert_eq!(
        cli.run(IMPORT, json.as_bytes(), true).trim_end(),
        "Created 2"
    );
}
