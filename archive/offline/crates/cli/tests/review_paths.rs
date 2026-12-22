// SPDX-License-Identifier: GPL-3.0-only
//! Rejected file reviews must stop before displaying a preview or writing a profile.
use kestrel_core::share::{self, Selection};
use std::collections::BTreeMap;
use std::fs::{self, OpenOptions};
use std::io::Write;
#[cfg(unix)]
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

const CLI: &str = env!("CARGO_BIN_EXE_kestrel");
const ROOT: &str = "PRIVATE_profiles";
const FILE: &str = "PRIVATE_style.json";
const NAME: &str = "PRIVATE_import";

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
        #[cfg(unix)]
        fs::DirBuilder::new().mode(0o700).create(&path).unwrap();
        #[cfg(not(unix))]
        fs::create_dir(&path).unwrap();
        let init = Command::new(CLI)
            .current_dir(&path)
            .args(["init", ROOT])
            .output()
            .unwrap();
        assert!(init.status.success());
        let cli = Self(path);
        let valid = share::export_selected("#fps { color: #a19c37; }", Selection::Fps).unwrap();
        cli.write(FILE, valid.as_bytes());
        // Even an affirmative response must not let a bad review proceed.
        cli.write("answer", b"import\n");
        cli
    }

    fn write(&self, name: &str, bytes: &[u8]) {
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        options.mode(0o600);
        options
            .open(self.0.join(name))
            .unwrap()
            .write_all(bytes)
            .unwrap();
    }

    // Include the selected file and all store records. Don't follow fixture links.
    fn snapshot(&self) -> BTreeMap<PathBuf, (SystemTime, Vec<u8>)> {
        let mut files = BTreeMap::new();
        for directory in [self.0.clone(), self.0.join(ROOT)] {
            for entry in fs::read_dir(directory).unwrap() {
                let path = entry.unwrap().path();
                let metadata = fs::symlink_metadata(&path).unwrap();
                let contents = if metadata.is_file() {
                    fs::read(&path).unwrap()
                } else {
                    Vec::new()
                };
                files.insert(path, (metadata.modified().unwrap(), contents));
            }
        }
        files
    }

    #[track_caller]
    fn reject(&self, name: &str, file: &str, selection: &[&str]) {
        let before = self.snapshot();
        let result = Command::new(CLI)
            .current_dir(&self.0)
            .args(["review-style", ROOT, name, file])
            .args(selection)
            .stdin(Stdio::from(fs::File::open(self.0.join("answer")).unwrap()))
            .output()
            .unwrap();
        assert_eq!(result.status.code(), Some(1));
        assert!(result.stdout.is_empty(), "unexpected preview");
        let diagnostic = String::from_utf8(result.stderr).unwrap();
        assert!(!diagnostic.trim().is_empty());
        assert!(
            !diagnostic.contains("kestrel init ROOT"),
            "unexpected help fallback"
        );
        for marker in ["PRIVATE", "#fps", "a19c37", "kestrel.style.v2"] {
            assert!(!diagnostic.contains(marker), "private review data in error");
        }
        assert_eq!(self.snapshot(), before);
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
fn missing_non_file_and_traversal_paths_cannot_reach_preview() {
    let cli = Fixture::new("paths");
    cli.reject(NAME, "PRIVATE_missing.json", &[]);
    cli.reject(NAME, ROOT, &[]);
    // Resolves to a real, valid document if '..' gets normalized too early.
    cli.reject(NAME, &format!("{ROOT}/../{FILE}"), &["fps"]);
    #[cfg(windows)]
    for alias in [
        format!("{FILE}."),
        format!("{FILE} "),
        format!("{FILE}::$DATA"),
    ] {
        cli.reject(NAME, &alias, &["fps"]);
    }
}

#[test]
fn malformed_unauthorized_and_oversized_documents_do_not_leak() {
    let cli = Fixture::new("content");
    let valid = fs::read_to_string(cli.0.join(FILE)).unwrap();
    let extra = valid.replacen('{', r#"{"grants":["PRIVATE_secret"],"#, 1);
    // Truncation at the byte limit would leave a valid document.
    let mut oversized = valid.into_bytes();
    oversized.resize(share::MAX_BYTES + 1, b' ');
    for bytes in [
        b"PRIVATE_secret\xff".as_slice(),
        extra.as_bytes(),
        &oversized,
    ] {
        let name = format!("PRIVATE_{}.json", bytes.len());
        cli.write(&name, bytes);
        cli.reject(NAME, &name, &["fps"]);
    }
}

#[test]
fn unavailable_display_and_unsafe_or_duplicate_names_are_rejected_before_preview() {
    let cli = Fixture::new("selection");
    cli.reject(NAME, FILE, &["keys"]);
    cli.reject(NAME, FILE, &["PRIVATE_unknown"]);
    for name in [
        "../PRIVATE_escape",
        "PRIVATE\\nested",
        "PRIVATE\nprompt",
        "PRIVATE\u{202e}spoof",
        " PRIVATE",
        "dEfAuLt",
    ] {
        cli.reject(name, FILE, &["fps"]);
    }
}

#[cfg(unix)]
#[test]
fn links_and_nonprivate_files_cannot_supply_a_review() {
    use std::os::unix::fs::{PermissionsExt, symlink};

    let cli = Fixture::new("links");
    let file = cli.0.join(FILE);
    symlink(FILE, cli.0.join("PRIVATE_link")).unwrap();
    symlink(".", cli.0.join("PRIVATE_parent")).unwrap();
    cli.reject(NAME, "PRIVATE_link", &[]);
    cli.reject(NAME, &format!("PRIVATE_parent/{FILE}"), &[]);
    fs::set_permissions(&file, fs::Permissions::from_mode(0o644)).unwrap();
    cli.reject(NAME, FILE, &[]);
    fs::set_permissions(&file, fs::Permissions::from_mode(0o600)).unwrap();
    fs::hard_link(&file, cli.0.join("PRIVATE_alias")).unwrap();
    cli.reject(NAME, FILE, &[]);
}
