use kestrel_runtime::{MAX_MODULE_BYTES, package::MAX_PACKAGE_BYTES};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::ErrorKind,
    path::PathBuf,
    process::{Command, Output, Stdio},
    sync::atomic::{AtomicUsize, Ordering},
};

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
