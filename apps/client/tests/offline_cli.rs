//! Exercise portable offline accounts in fresh installs, across separate processes.
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
};
use tempfile::TempDir;

struct Install {
    home: TempDir,
    cwd: TempDir,
    exe: PathBuf,
}

impl Install {
    fn new() -> Self {
        let home = tempfile::Builder::new()
            .prefix("offline client ")
            .tempdir()
            .unwrap();
        let cwd = tempfile::tempdir().unwrap();
        let binary = Path::new(env!("CARGO_BIN_EXE_kestrel-client"));
        let exe = home.path().join(binary.file_name().unwrap());
        fs::copy(binary, &exe).unwrap();
        Self { home, cwd, exe }
    }

    fn store(&self) -> PathBuf {
        self.home.path().join("offline-accounts.json")
    }

    fn accounts(&self, args: &[&str]) -> Output {
        let output = Command::new(&self.exe)
            .current_dir(self.cwd.path())
            .arg("accounts")
            .args(args)
            .output()
            .unwrap();
        assert_eq!(fs::read_dir(self.cwd.path()).unwrap().count(), 0);
        output
    }

    fn ok(&self, args: &[&str]) -> String {
        let output = self.accounts(args);
        assert!(output.status.success(), "{args:?} failed: {output:?}");
        String::from_utf8(output.stdout).unwrap()
    }

    fn reject(&self, args: &[&str]) {
        let output = self.accounts(args);
        assert!(!output.status.success(), "accepted {args:?}");
        assert!(!output.stderr.is_empty());
        for stream in [output.stdout, output.stderr] {
            let text = String::from_utf8_lossy(&stream).to_ascii_lowercase();
            assert!(!text.contains("qzmarker"), "echoed rejected input");
        }
    }

    fn selected(&self, expected: &str) -> String {
        let listing = self.ok(&["list"]);
        let mut active = listing
            .lines()
            .filter_map(|line| line.trim_start().strip_prefix("* "));
        let row = active.next().expect("missing selected player");
        assert!(active.next().is_none(), "multiple selected players");
        let details = row.strip_prefix(expected).expect("wrong selected player");
        assert!(details.starts_with(|c: char| !c.is_ascii_alphanumeric() && c != '_'));
        assert!(!details.trim().is_empty(), "missing field of view");
        details.to_owned()
    }
}

#[test]
fn concurrent_player_edit_points_to_the_account_list_and_can_be_retried() {
    let client = Install::new();
    client.ok(&["add", "Birch"]);
    let lock = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(client.home.path().join("offline-accounts.lock"))
        .unwrap();
    lock.try_lock().unwrap();
    let failed = client.accounts(&["add", "Fern"]);
    assert!(!failed.status.success());
    let message = String::from_utf8(failed.stderr).unwrap();
    assert!(message.contains("accounts list"), "{message}");
    assert!(!message.contains("profiles"));
    client.selected("Birch");
    drop(lock);
    client.ok(&["add", "Fern"]);
    client.selected("Fern");
}

#[test]
fn list_is_read_only_and_edits_persist_beside_the_executable() {
    let client = Install::new();
    let guest = client.selected("Guest");
    assert!(!client.store().try_exists().unwrap());
    client.reject(&["remove", "gUeSt"]);
    client.reject(&["add", "GUEST"]);
    client.reject(&["fov", "80"]);
    assert!(!client.store().try_exists().unwrap());

    client.ok(&["add", "Pilot_0123456789"]);
    assert!(client.store().is_file());
    client.selected("Pilot_0123456789");
    client.ok(&["add", "x"]);
    client.selected("x");
    client.ok(&["use", "pILOT_0123456789"]);
    client.selected("Pilot_0123456789");
    client.ok(&["remove", "X"]);
    client.selected("Pilot_0123456789");
    client.ok(&["remove", "pilot_0123456789"]);
    assert_eq!(client.selected("Guest"), guest);
    client.reject(&["use", "x"]);
    client.reject(&["use", "Pilot_0123456789"]);
}

#[test]
fn fov_is_per_player_and_default_restores_the_original_setting() {
    let client = Install::new();
    client.ok(&["add", "Avery"]);
    let default = client.selected("Avery");
    client.ok(&["fov", "30"]);
    let low = client.selected("Avery");
    assert!(low.contains("30"));
    client.ok(&["add", "Blair"]);
    client.ok(&["fov", "100"]);
    let high = client.selected("Blair");
    assert!(high.contains("100"));
    assert_ne!(low, high);
    client.ok(&["use", "avery"]);
    assert_eq!(client.selected("Avery"), low);
    client.ok(&["fov", "default"]);
    assert_eq!(client.selected("Avery"), default);
    client.ok(&["use", "BLAIR"]);
    assert_eq!(client.selected("Blair"), high);
}

#[test]
fn rejected_names_and_values_do_not_create_or_modify_accounts() {
    let client = Install::new();
    for name in [
        "",
        "QzMarker!",
        "QzMarker A",
        "QzMarkeré",
        "QzMarker123456789",
    ] {
        client.reject(&["add", name]);
        assert!(!client.store().try_exists().unwrap());
    }
    client.ok(&["add", "Pilot"]);
    let original = fs::read(client.store()).unwrap();
    for args in [
        ["add", "pILOT"],
        ["use", "QzMarker"],
        ["remove", "QzMarker"],
        ["remove", "Guest"],
        ["fov", "29"],
        ["fov", "101"],
        ["fov", "NaN"],
        ["fov", "QzMarker"],
    ] {
        client.reject(&args);
        assert_eq!(fs::read(client.store()).unwrap(), original);
    }
    client.selected("Pilot");
}
