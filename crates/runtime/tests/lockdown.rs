use kestrel_runtime::{package, safety::Session};
use kestrel_store::Store;
use std::{fs, path::PathBuf, process::Command};
use tempfile::TempDir;

#[path = "support/bundled.rs"]
mod bundled;

const MARKER: &str = "kestrel-lockdown.json";

struct Install {
    root: TempDir,
    cli: PathBuf,
}

impl Install {
    fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        let bin = root.path().join("private install");
        fs::create_dir(&bin).unwrap();
        let cli = bin.join(format!("kestrel{}", std::env::consts::EXE_SUFFIX));
        fs::copy(env!("CARGO_BIN_EXE_kestrel"), &cli).unwrap();
        Self { root, cli }
    }

    // Use a different working directory to detect accidental CWD-based policy.
    fn run(&self, args: &[&str], success: bool) -> String {
        let output = Command::new(&self.cli)
            .current_dir(self.root.path())
            .args(args)
            .output()
            .unwrap();
        assert_eq!(output.status.success(), success, "{args:?} {output:?}");
        String::from_utf8(if success {
            output.stdout
        } else {
            output.stderr
        })
        .unwrap()
    }

    fn denied(&self, args: &[&str]) {
        let error = self.run(args, false);
        assert!(error.contains("Lockdown"), "{args:?} {error}");
    }

    fn release(&self, generation: &str, phrase: &str, success: bool) {
        self.run(
            &[
                "lockdown",
                "release",
                "--generation",
                generation,
                "--confirm",
                phrase,
            ],
            success,
        );
    }
}

#[test]
fn exact_confirmation_reopens_only_new_sessions_in_the_selected_install() {
    let app = Install::new();
    let bin = app.cli.parent().unwrap();
    let old = Session::at(bin);
    assert!(!old.blocked());
    assert!(
        app.run(&["lockdown"], true)
            .contains("Lockdown generation 1")
    );
    assert!(!app.root.path().join(MARKER).exists());
    assert!(
        Install::new()
            .run(&["lockdown", "status"], true)
            .contains("Lockdown off")
    );
    let during = Session::at(bin);
    app.release("1", "resume", false);
    app.run(&["lockdown", "release", "--generation", "1"], false);
    assert!(
        app.run(&["lockdown"], true)
            .contains("Lockdown generation 2")
    );
    app.release("1", "RESUME", false);
    assert!(
        app.run(&["lockdown", "status"], true)
            .contains("Lockdown active")
    );
    app.release("2", "RESUME", true);
    app.release("2", "RESUME", false);
    // The original process missed both transitions between polls.
    assert!(old.blocked());
    assert!(during.blocked());
    assert!(!Session::at(bin).blocked());
}

#[test]
fn lockdown_does_not_prevent_offline_cleanup_or_profile_backup() {
    let app = Install::new();
    let work = app.root.path();
    for dir in ["library", "sources", "profiles"] {
        fs::create_dir(work.join(dir)).unwrap();
    }
    Store::open(work.join("profiles")).unwrap().save().unwrap();
    let profiles = work.join("profiles/profiles.json");
    let before = fs::read(&profiles).unwrap();
    let guest = package::encode(
        &package::Metadata {
            id: "test.counter".into(),
            name: "Counter".into(),
            publisher: "Fixture".into(),
            version: "1.0.0".into(),
            sdk_version: package::SDK_VERSION.into(),
            host_requirement: format!("={}", package::HOST_VERSION),
        },
        &bundled::fixture(0),
    )
    .unwrap();
    let hash = package::sha256_hex(&guest);
    fs::write(work.join("fps.kplugin"), &guest).unwrap();
    let install = [
        "plugin",
        "install",
        "fps.kplugin",
        "--dir",
        "library",
        "--sha256",
        &hash,
    ];
    let test = ["test", "fps.kplugin"];
    app.run(&install, true);
    app.run(&test, true);
    app.run(&["catalog", "init", "--dir", "sources"], true);
    app.run(&["lockdown"], true);
    app.denied(&test);
    app.run(
        &["profile", "backup", "copy.kbackup", "--data", "profiles"],
        true,
    );
    assert!(work.join("copy.kbackup").is_file());
    assert!(
        app.run(&["plugin", "list", "--dir", "library"], true)
            .contains(&hash)
    );
    app.run(&["plugin", "remove", &hash, "--dir", "library"], true);
    app.denied(&install);
    assert_eq!(fs::read_dir(work.join("library")).unwrap().count(), 0);
    app.run(&["catalog", "remove", "official", "--dir", "sources"], true);
    let list = ["catalog", "list", "--dir", "sources"];
    assert!(app.run(&list, true).contains("Official source removed"));
    app.release("1", "RESUME", true);
    assert!(app.run(&list, true).contains("Official source removed"));
    app.run(&test, true);
    assert_eq!(fs::read(&profiles).unwrap(), before);
    assert_eq!(fs::read(work.join("fps.kplugin")).unwrap(), guest);
}

#[test]
fn malformed_state_blocks_work_before_argument_or_file_processing() {
    let app = Install::new();
    let marker = app.cli.parent().unwrap().join(MARKER);
    fs::write(&marker, b"{broken").unwrap();
    app.denied(&["lockdown", "status"]);
    app.run(&["lockdown"], false);
    app.release("1", "RESUME", false);
    for cmd in ["dev", "compile", "package", "test"] {
        app.denied(&[cmd, "missing"]);
    }
    for op in [
        "init", "inspect", "create", "diff", "add", "refresh", "install", "updates",
    ] {
        app.denied(&["catalog", op, "missing"]);
    }
    app.denied(&["plugin", "install", "missing"]);
    app.run(&["restore", "--list"], true);
    assert_eq!(fs::read(marker).unwrap(), b"{broken");
}
