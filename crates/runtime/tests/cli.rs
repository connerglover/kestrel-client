use kestrel_runtime::{MAX_MODULE_BYTES, package::MAX_PACKAGE_BYTES};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::ErrorKind,
    path::PathBuf,
    process::{Command, Output, Stdio},
    sync::atomic::{AtomicUsize, Ordering},
};

#[path = "support/bundled.rs"]
mod bundled;

static NEXT_DIR: AtomicUsize = AtomicUsize::new(0);
const GUEST: &str = "sample input.wasm";
const PACKAGE: &str = "sample output.kplugin";

struct Fixture(PathBuf);

impl Fixture {
    fn new() -> Self {
        let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
        fs::create_dir_all(&root).unwrap();
        loop {
            let id = NEXT_DIR.fetch_add(1, Ordering::Relaxed);
            let path = root.join(format!("kestrel-cli-{}-{id}", std::process::id()));
            match fs::create_dir(&path) {
                Ok(()) => return Self(path),
                Err(error) if error.kind() == ErrorKind::AlreadyExists => continue,
                Err(error) => panic!("create CLI fixture directory: {error}"),
            }
        }
    }

    fn guest(&self, declarations: &str, export: &str, body: &str) {
        let bytes = wat::parse_str(format!(
            r#"(module {declarations} (func (export "{export}") (param i32) (result i32) {body}))"#,
        ))
        .unwrap();
        fs::write(self.0.join(GUEST), bytes).unwrap();
    }

    fn command(&self, args: &[&str]) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_kestrel"));
        command.current_dir(&self.0).args(args);
        command
    }

    fn run(&self, args: &[&str]) -> Output {
        self.command(args).output().unwrap()
    }

    fn distribution(&self) -> String {
        let inventory = success(self.run(&["restore", "--list"]));
        fs::create_dir_all(self.0.join("original/plugins")).unwrap();
        fs::write(self.0.join("original/official.json"), &inventory).unwrap();
        for (index, name) in ["fps.wasm", "keystrokes.wasm"].into_iter().enumerate() {
            fs::write(
                self.0.join("original/plugins").join(name),
                bundled::fixture(index),
            )
            .unwrap();
        }
        fs::create_dir(self.0.join("active plugins")).unwrap();
        inventory
    }

    fn restore(&self, id: &str) -> Output {
        self.run(&[
            "restore",
            id,
            "--from",
            "original",
            "--to",
            "active plugins",
        ])
    }

    fn package(&self, output: &str) -> Command {
        self.command(&[
            "package",
            GUEST,
            output,
            "--version",
            "1.2.3",
            "--name",
            "Sample counter",
            "--id",
            "fixture.fps-counter",
            "--publisher",
            "Test author",
        ])
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn success(output: Output) -> String {
    assert!(output.status.success(), "{output:?}");
    assert!(output.stderr.is_empty(), "{output:?}");
    String::from_utf8(output.stdout).unwrap()
}

fn failure(output: Output) -> String {
    assert!(!output.status.success(), "{output:?}");
    String::from_utf8(output.stderr).unwrap()
}

#[test]
fn list_offline_and_restore_only_the_selected_guest() {
    let dir = Fixture::new();
    let inventory = success(dir.run(&["restore", "--list"]));
    assert_eq!(fs::read_dir(&dir.0).unwrap().count(), 0);
    let parsed: serde_json::Value = serde_json::from_str(&inventory).unwrap();
    assert_eq!(parsed["format"], 1);
    assert_eq!(parsed["guests"].as_array().unwrap().len(), 2);
    assert_eq!(dir.distribution(), inventory);
    let dest = dir.0.join("active plugins");
    for (index, id) in ["fps", "keystrokes"].into_iter().enumerate() {
        let entry = &parsed["guests"][index];
        let name = format!("{id}.wasm");
        let bytes = bundled::fixture(index);
        assert_eq!(entry["id"], id);
        assert_eq!(entry["version"], env!("CARGO_PKG_VERSION"));
        assert_eq!(entry["file"], name);
        assert_eq!(entry["sha256"], format!("{:x}", Sha256::digest(&bytes)));
        success(dir.restore(id));
        assert_eq!(fs::read(dest.join(&name)).unwrap(), bytes);
        assert_eq!(fs::read_dir(&dest).unwrap().count(), 1);
        assert_eq!(
            fs::read(dir.0.join("original/plugins").join(&name)).unwrap(),
            bytes
        );
        fs::remove_file(dest.join(name)).unwrap();
        assert_eq!(success(dir.run(&["restore", "--list"])), inventory);
        assert_eq!(fs::read_dir(&dest).unwrap().count(), 0);
    }
}

#[test]
fn restore_requires_explicit_source_manifest_and_guest() {
    let dir = Fixture::new();
    let inventory = dir.distribution();
    let manifest = dir.0.join("original/official.json");
    fs::remove_file(&manifest).unwrap();
    assert!(failure(dir.restore("fps")).contains("official.json"));
    fs::write(&manifest, vec![0; 4097]).unwrap();
    failure(dir.restore("fps"));
    fs::write(&manifest, format!("{}\r\n", inventory.trim_end())).unwrap();
    let source = dir.0.join("original/plugins/fps.wasm");
    fs::remove_file(&source).unwrap();
    assert!(failure(dir.restore("fps")).contains("guest is missing"));
    fs::write(&source, vec![0; MAX_MODULE_BYTES + 1]).unwrap();
    failure(dir.restore("fps"));
    // A missing or broken sibling must not block the explicit selection.
    success(dir.restore("keystrokes"));
    assert!(!dir.0.join("active plugins/fps.wasm").exists());
}

#[test]
fn restore_rejects_substitution_even_with_a_matching_rewritten_inventory() {
    let dir = Fixture::new();
    let inventory = dir.distribution();
    let manifest = dir.0.join("original/official.json");
    let fps = bundled::fixture(0);
    let keys = bundled::fixture(1);
    let source = dir.0.join("original/plugins/keystrokes.wasm");
    fs::write(&source, &fps).unwrap();
    assert!(failure(dir.restore("keystrokes")).contains("SHA-256"));
    let forged = inventory.replace(
        &format!("{:x}", Sha256::digest(&keys)),
        &format!("{:x}", Sha256::digest(&fps)),
    );
    fs::write(&manifest, forged).unwrap();
    assert!(failure(dir.restore("keystrokes")).contains("manifest"));
    fs::write(&source, &keys).unwrap();
    for altered in [
        inventory.replace("keystrokes.wasm", "../other.wasm"),
        inventory.replace(env!("CARGO_PKG_VERSION"), "9.9.9"),
    ] {
        fs::write(&manifest, altered).unwrap();
        failure(dir.restore("keystrokes"));
    }
    assert_eq!(
        fs::read_dir(dir.0.join("active plugins")).unwrap().count(),
        0
    );
}

#[test]
fn restore_refuses_ambiguous_paths_unknown_ids_and_existing_files() {
    let dir = Fixture::new();
    dir.distribution();
    for (source, destination) in [
        ("", "active plugins"),
        ("original", ""),
        ("missing", "active plugins"),
        ("original", "missing"),
        ("original/plugins/..", "active plugins"),
        ("original", "original/../active plugins"),
    ] {
        failure(dir.run(&["restore", "fps", "--from", source, "--to", destination]));
    }
    for id in ["all", "../fps", "fps.wasm", ""] {
        failure(dir.restore(id));
    }
    assert!(!dir.0.join("missing").exists());
    let dest = dir.0.join("active plugins/fps.wasm");
    assert!(!dest.exists());
    fs::write(&dest, b"preserve me").unwrap();
    assert!(failure(dir.restore("fps")).contains("already exists"));
    assert_eq!(fs::read(dest).unwrap(), b"preserve me");
}

#[test]
fn package_inspect_and_run_compiled_fps_guest() {
    let dir = Fixture::new();
    dir.guest("", "kestrel_fps_v1", "local.get 0 i32.const 1 i32.shr_u");
    success(dir.package(PACKAGE).output().unwrap());
    success(dir.package("copy.kplugin").output().unwrap());
    let package_bytes = fs::read(dir.0.join(PACKAGE)).unwrap();
    assert_eq!(package_bytes, fs::read(dir.0.join("copy.kplugin")).unwrap());

    let inspected = success(dir.run(&["inspect", PACKAGE]));
    for expected in [
        "Package format 1",
        "ID fixture.fps-counter",
        "Name \"Sample counter\"",
        "Publisher (self-declared) \"Test author\"",
        "Version 1.2.3",
        "Requested permission read_fps",
    ] {
        assert!(
            inspected.lines().any(|line| line == expected),
            "{inspected}"
        );
    }
    let package_hash = inspected
        .lines()
        .find_map(|line| line.strip_prefix("Package SHA-256 "))
        .unwrap();
    let module_hash = inspected
        .lines()
        .find_map(|line| line.strip_prefix("Module SHA-256 "))
        .unwrap();
    let module_bytes = fs::read(dir.0.join(GUEST)).unwrap();
    assert_eq!(package_hash, format!("{:x}", Sha256::digest(package_bytes)));
    assert_eq!(module_hash, format!("{:x}", Sha256::digest(module_bytes)));
    assert!(inspected.contains(&format!(
        "kestrel-studio --fps-plugin FILE.kplugin --sha256 {package_hash}"
    )));
    assert!(!inspected.contains(PACKAGE));

    let tested = success(dir.run(&["test", PACKAGE]));
    assert_eq!(
        tested.lines().collect::<Vec<_>>(),
        [
            "Synthetic FPS 0 -> 0",
            "Synthetic FPS 60 -> 30",
            "Synthetic FPS 144 -> 72",
            "Synthetic FPS 65535 -> 32767",
            "FPS plugin passed 4 synthetic samples.",
        ],
    );
}

#[test]
fn preserve_existing_file_and_allow_only_one_concurrent_writer() {
    let dir = Fixture::new();
    dir.guest("", "kestrel_fps_v1", "local.get 0");
    let output = dir.0.join(PACKAGE);
    fs::write(&output, b"original output").unwrap();
    failure(dir.package(PACKAGE).output().unwrap());
    assert_eq!(fs::read(&output).unwrap(), b"original output");

    let mut race = dir.package("contended.kplugin");
    race.stdout(Stdio::piped()).stderr(Stdio::piped());
    let first = race.spawn().unwrap();
    let second = race.spawn().unwrap();
    let first = first.wait_with_output().unwrap();
    let second = second.wait_with_output().unwrap();
    assert_ne!(first.status.success(), second.status.success());
    success(dir.run(&["test", "contended.kplugin"]));
    assert_eq!(fs::read_dir(&dir.0).unwrap().count(), 3);
}

#[test]
fn reject_oversized_inputs_and_directories() {
    let dir = Fixture::new();
    fs::create_dir(dir.0.join(GUEST)).unwrap();
    failure(dir.package(PACKAGE).output().unwrap());
    fs::remove_dir(dir.0.join(GUEST)).unwrap();
    fs::write(dir.0.join(GUEST), vec![0; MAX_MODULE_BYTES + 1]).unwrap();
    failure(dir.package(PACKAGE).output().unwrap());
    assert!(!dir.0.join(PACKAGE).exists());

    fs::write(dir.0.join(PACKAGE), vec![0; MAX_PACKAGE_BYTES + 1]).unwrap();
    for command in ["inspect", "test"] {
        failure(dir.run(&[command, PACKAGE]));
    }
}

#[test]
fn both_package_readers_reject_a_tampered_module() {
    let dir = Fixture::new();
    dir.guest("", "kestrel_fps_v1", "local.get 0");
    success(dir.package(PACKAGE).output().unwrap());
    let path = dir.0.join(PACKAGE);
    let mut bytes = fs::read(&path).unwrap();
    *bytes.last_mut().unwrap() ^= 1;
    fs::write(path, bytes).unwrap();
    for command in ["inspect", "test"] {
        failure(dir.run(&[command, PACKAGE]));
    }
}

#[test]
fn inspection_does_not_invoke_the_guest_and_testing_reports_traps() {
    let dir = Fixture::new();
    dir.guest("", "kestrel_fps_v1", "unreachable");
    success(dir.package(PACKAGE).output().unwrap());
    success(dir.run(&["inspect", PACKAGE]));
    let error = failure(dir.run(&["test", PACKAGE]));
    assert!(
        error.contains("Synthetic FPS sample 0 failed. plugin execution trapped"),
        "{error}"
    );
}

#[test]
fn package_creation_requires_the_fps_grant_and_full_runtime_admission() {
    let dir = Fixture::new();
    dir.guest("", "kestrel_keys_v1", "local.get 0");
    let error = failure(dir.package(PACKAGE).output().unwrap());
    assert!(
        error.contains("plugin interface does not match its grant"),
        "{error}"
    );
    assert!(!dir.0.join(PACKAGE).exists());

    dir.guest(
        r#"(import "fixture" "authority" (func))"#,
        "kestrel_fps_v1",
        "local.get 0",
    );
    let error = failure(dir.package(PACKAGE).output().unwrap());
    assert!(
        error.contains("plugin requested an unsupported capability"),
        "{error}"
    );
    assert!(!dir.0.join(PACKAGE).exists());
}
