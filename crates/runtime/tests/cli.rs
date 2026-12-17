use kestrel_runtime::{MAX_MODULE_BYTES, package::MAX_PACKAGE_BYTES};
use kestrel_store::{PersonalOptions, References, Sources, Store};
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

    fn duplicate(&self, id: &str, name: &str, root: &str) -> Output {
        self.run(&["profile", "duplicate", id, "--name", name, "--data", root])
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
fn list_and_duplicate_saved_profiles_without_switching_or_sharing_changes() {
    let dir = Fixture::new();
    let root = dir.0.join("local data");
    let mut original = Store::open(&root).unwrap();
    let style = "#fps { x: 42px; }";
    original.set_kss(1, style).unwrap();
    original
        .apply_options(
            1,
            &PersonalOptions {
                gui_scale: Some(2),
                ..Default::default()
            },
        )
        .unwrap();
    original
        .set_references(
            1,
            References {
                plugins: vec!["fps".into(), "another.widget".into()],
                ..Default::default()
            },
        )
        .unwrap();
    let folder = original.create_folder(None, "PvP").unwrap();
    let base = original
        .create_in(Some(folder), "Linked", "hidden")
        .unwrap();
    original
        .set_sources(
            base,
            Sources {
                style: Some(1),
                controls: Some(1),
                references: Some(1),
            },
        )
        .unwrap();
    original.save().unwrap();
    let path = root.join("profiles.json");
    let before = fs::read(&path).unwrap();
    let list = ["profile", "list", "--data", "local data"];
    assert_eq!(
        success(dir.run(&list)).lines().collect::<Vec<_>>(),
        ["1 \"Default\" (selected)", "3 \"Linked\" [folder 2]"]
    );
    assert_eq!(fs::read(&path).unwrap(), before);
    let result = success(dir.duplicate("3", "My copy", "local data"));
    assert_eq!(
        result.trim(),
        "Created profile 4 \"My copy\". Selection unchanged."
    );
    assert!(success(dir.run(&list)).contains("4 \"My copy\" [folder 2]"));
    assert!(matches!(
        original.save(),
        Err(kestrel_store::Error::Conflict)
    ));
    let mut store = Store::open(&root).unwrap();
    assert_eq!(store.selected(), original.selected());
    assert_eq!(&store.profiles()[..2], original.profiles());
    let mut expected = original.resolved(base).unwrap();
    expected.name = "My copy".into();
    expected.id = 4;
    expected.sources = Sources::default();
    assert_eq!(store.resolved(4).unwrap(), expected);

    // Exercise the same save and switch transaction as Studio, after reopening.
    store
        .save_presentation(style, &[("fps", true)], 4, |_| Ok(()))
        .unwrap();
    assert_eq!(store.selected(), &expected);
    store
        .save_presentation("#fps { x: 80px; }", &[("fps", false)], 1, |_| Ok(()))
        .unwrap();
    let reopened = Store::open(&root).unwrap();
    assert_eq!(
        reopened.resolved(base).unwrap(),
        original.resolved(base).unwrap()
    );
    let edited = reopened.resolved(4).unwrap();
    assert_eq!(edited.kss, "#fps { x: 80px; }");
    assert_eq!(edited.references.plugins, ["another.widget"]);
    assert_eq!(fs::read_dir(&root).unwrap().count(), 2);
}

#[test]
fn profile_commands_reject_missing_ambiguous_or_damaged_stores_without_seeding() {
    let dir = Fixture::new();
    let root = dir.0.join("data");
    fs::create_dir(&root).unwrap();
    for data in ["", "missing", "data"] {
        failure(dir.run(&["profile", "list", "--data", data]));
        failure(dir.duplicate("1", "Copy", data));
    }
    assert!(!dir.0.join("missing").exists());
    assert_eq!(fs::read_dir(&root).unwrap().count(), 0);
    let path = root.join("profiles.json");
    fs::write(&path, b"broken").unwrap();
    failure(dir.run(&["profile", "list", "--data", "data"]));
    failure(dir.duplicate("1", "Copy", "data"));
    assert_eq!(fs::read(&path).unwrap(), b"broken");
    assert_eq!(fs::read_dir(&root).unwrap().count(), 1);
}

#[test]
fn profile_copy_refuses_collision_bad_id_path_or_unexpected_fields() {
    let dir = Fixture::new();
    let root = dir.0.join("data");
    Store::open(&root).unwrap().save().unwrap();
    let path = root.join("profiles.json");
    let before = fs::read(&path).unwrap();
    for (id, name) in [
        ("1", "defAULT"),
        ("1", "../path"),
        ("1", "bad\nname"),
        ("1", ""),
        ("0", "Copy"),
        ("2", "Copy"),
        ("invalid", "Copy"),
    ] {
        failure(dir.duplicate(id, name, "data"));
    }
    failure(dir.duplicate("1", "Copy", "data/../data"));
    #[cfg(windows)]
    for ambiguous in ["data.", "data ", "data:alternate"] {
        failure(dir.duplicate("1", "Copy", ambiguous));
    }
    failure(dir.run(&[
        "profile",
        "duplicate",
        "1",
        "--name",
        "Copy",
        "--data",
        "data",
        "--select",
    ]));
    assert_eq!(fs::read(&path).unwrap(), before);
    let mut data: serde_json::Value = serde_json::from_slice(&before).unwrap();
    data["profiles"][0]["grants"] = true.into();
    let bytes = serde_json::to_vec(&data).unwrap();
    fs::write(&path, &bytes).unwrap();
    failure(dir.duplicate("1", "Copy", "data"));
    assert_eq!(fs::read(&path).unwrap(), bytes);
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

const LIBRARY: &str = "offline plugins";

#[test]
fn offline_library_never_instantiates_and_can_remove_unparseable_bytes() {
    let dir = Fixture::new();
    fs::create_dir(dir.0.join(LIBRARY)).unwrap();
    // An active data segment outside the one-page memory traps at instantiation.
    // Static validation may accept it, but no management action may instantiate it.
    let (id, _) = library_package(
        &dir,
        PACKAGE,
        "1.0.0",
        r#"(memory 1 1) (data (i32.const 65536) "x")"#,
    );
    failure(dir.run(&["test", PACKAGE]));
    success(install_plugin(&dir, PACKAGE, &id));
    let managed = dir.0.join(LIBRARY).join(format!("kestrel-{id}.kplugin"));
    let broken = b"bad header, private text";
    fs::write(&managed, broken).unwrap();
    let current = kestrel_runtime::package::sha256_hex(broken);
    let listing = success(dir.run(&["plugin", "list", "--dir", LIBRARY]));
    assert!(listing.contains(&current));
    assert!(!listing.contains("private text"));
    failure(remove_plugin(&dir, &id, &[]));
    success(remove_plugin(&dir, &id, &["--sha256", &current]));
    assert!(!managed.exists());
}

#[test]
fn offline_library_stops_before_exceeding_its_package_limit() {
    let dir = Fixture::new();
    let folder = dir.0.join(LIBRARY);
    fs::create_dir(&folder).unwrap();
    for i in 0..256 {
        fs::write(folder.join(format!("kestrel-{i:064x}.kplugin")), []).unwrap();
    }
    let (pin, _) = library_package(&dir, PACKAGE, "1.0.0", "");
    assert!(failure(install_plugin(&dir, PACKAGE, &pin)).contains("256"));
    assert_eq!(fs::read_dir(folder).unwrap().count(), 256);
}

fn library_package(
    dir: &Fixture,
    filename: &str,
    version: &str,
    declarations: &str,
) -> (String, Vec<u8>) {
    use kestrel_runtime::package::{self, HOST_VERSION, Metadata, SDK_VERSION};
    dir.guest(declarations, "kestrel_fps_v1", "unreachable");
    let module = fs::read(dir.0.join(GUEST)).unwrap();
    let bytes = package::encode(
        &Metadata {
            id: "fixture.fps-counter".into(),
            name: "Offline fixture".into(),
            publisher: "Test author".into(),
            version: version.into(),
            sdk_version: SDK_VERSION.into(),
            host_requirement: format!("={HOST_VERSION}"),
        },
        &module,
    )
    .unwrap();
    fs::write(dir.0.join(filename), &bytes).unwrap();
    (format!("{:x}", Sha256::digest(&bytes)), bytes)
}

fn install_plugin(dir: &Fixture, file: &str, digest: &str) -> Output {
    dir.run(&[
        "plugin", "install", file, "--dir", LIBRARY, "--sha256", digest,
    ])
}

fn remove_plugin(dir: &Fixture, digest: &str, extra: &[&str]) -> Output {
    let mut args = vec!["plugin", "remove", digest, "--dir", LIBRARY];
    args.extend_from_slice(extra);
    dir.run(&args)
}

#[test]
fn offline_library_keeps_multiple_versions_inert_and_removes_only_the_selected_digest() {
    let dir = Fixture::new();
    let library = dir.0.join(LIBRARY);
    fs::create_dir(&library).unwrap();
    let unknown = library.join("private.kplugin");
    fs::write(&unknown, b"keep unknown files").unwrap();

    let (old_digest, old_bytes) = library_package(&dir, "old.kplugin", "1.2.3", "");
    let (new_digest, new_bytes) = library_package(&dir, "new.kplugin", "1.2.4", "");
    let old_path = library.join(format!("kestrel-{old_digest}.kplugin"));
    let new_path = library.join(format!("kestrel-{new_digest}.kplugin"));
    failure(install_plugin(&dir, "old.kplugin", &new_digest));
    assert!(!old_path.exists());
    assert!(!new_path.exists());

    // Loading either guest's update function would trap.
    success(install_plugin(&dir, "old.kplugin", &old_digest));
    success(install_plugin(&dir, "new.kplugin", &new_digest));
    failure(install_plugin(&dir, "old.kplugin", &old_digest));
    assert_eq!(fs::read(&old_path).unwrap(), old_bytes);
    assert_eq!(fs::read(&new_path).unwrap(), new_bytes);
    let list = success(dir.run(&["plugin", "list", "--dir", LIBRARY]));
    for (version, digest) in [("1.2.3", &old_digest), ("1.2.4", &new_digest)] {
        for expected in ["fixture.fps-counter", version, digest] {
            assert!(list.contains(expected), "{list}");
        }
    }

    success(remove_plugin(&dir, &old_digest, &[]));
    assert!(!old_path.exists());
    assert_eq!(fs::read(&new_path).unwrap(), new_bytes);
    assert_eq!(fs::read(&unknown).unwrap(), b"keep unknown files");
    success(install_plugin(&dir, "old.kplugin", &old_digest));
    assert_eq!(fs::read(old_path).unwrap(), old_bytes);
    assert_eq!(fs::read_dir(library).unwrap().count(), 3);
    let names: Vec<_> = fs::read_dir(&dir.0)
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect();
    assert_eq!(names.len(), 4, "{names:?}");
}

#[test]
fn offline_library_requires_the_current_digest_before_removing_damaged_content() {
    let dir = Fixture::new();
    let library = dir.0.join(LIBRARY);
    fs::create_dir(&library).unwrap();
    let (installed, _) = library_package(&dir, "original.kplugin", "1.2.3", "");
    let (replacement, altered) = library_package(&dir, "substitution.kplugin", "1.2.4", "");
    success(install_plugin(&dir, "original.kplugin", &installed));
    let entry = library.join(format!("kestrel-{installed}.kplugin"));
    fs::write(&entry, &altered).unwrap();
    let list = success(dir.run(&["plugin", "list", "--dir", LIBRARY]));
    assert!(list.to_ascii_lowercase().contains("damaged"), "{list}");
    assert!(list.contains(&installed), "{list}");
    assert!(list.contains(&replacement), "{list}");

    failure(install_plugin(&dir, "original.kplugin", &installed));
    failure(remove_plugin(&dir, &installed, &[]));
    failure(remove_plugin(&dir, &installed, &["--sha256", &installed]));
    assert_eq!(fs::read(&entry).unwrap(), altered);
    success(remove_plugin(&dir, &installed, &["--sha256", &replacement]));
    assert!(!entry.exists());

    let forbidden = r#"(import "fixture" "authority" (func))"#;
    let (hash, _) = library_package(&dir, "forbidden.kplugin", "1.2.3", forbidden);
    failure(install_plugin(&dir, "forbidden.kplugin", &hash));
    assert_eq!(fs::read_dir(library).unwrap().count(), 0);
}

#[test]
fn offline_library_rejects_path_aliases_and_never_creates_a_directory() {
    let dir = Fixture::new();
    let library = dir.0.join(LIBRARY);
    let (hash, bytes) = library_package(&dir, "original.kplugin", "1.2.3", "");
    failure(install_plugin(&dir, "original.kplugin", &hash));
    assert!(!library.exists());
    fs::create_dir(&library).unwrap();

    failure(dir.run(&[
        "plugin",
        "install",
        "original.kplugin",
        "--dir",
        "offline plugins/../offline plugins",
        "--sha256",
        &hash,
    ]));
    failure(install_plugin(
        &dir,
        "offline plugins/../original.kplugin",
        &hash,
    ));
    let attempted_escape = format!("../{hash}");
    failure(remove_plugin(&dir, &attempted_escape, &[]));
    assert_eq!(fs::read(dir.0.join("original.kplugin")).unwrap(), bytes);
    assert_eq!(fs::read_dir(&library).unwrap().count(), 0);

    #[cfg(unix)]
    {
        let path = library.join(format!("kestrel-{hash}.kplugin"));
        std::os::unix::fs::symlink(dir.0.join("original.kplugin"), &path).unwrap();
        failure(install_plugin(&dir, "original.kplugin", &hash));
        failure(remove_plugin(&dir, &hash, &[]));
        assert!(fs::symlink_metadata(path).unwrap().is_symlink());
        assert_eq!(fs::read(dir.0.join("original.kplugin")).unwrap(), bytes);
    }
}

#[test]
fn fps_author_scaffold_creates_an_isolated_project_and_refuses_collisions() {
    let dir = Fixture::new();
    let root = dir.0.join("my project");
    for invalid_id in ["local", "../example", "Local.Example", "local..example"] {
        failure(dir.run(&["new", "my project", "--id", invalid_id]));
        assert!(!root.exists());
    }
    failure(dir.run(&["new", "missing/../my project", "--id", "local.example"]));
    failure(dir.run(&["new", "my project", "--id", "local.example", "--extra"]));
    assert!(!root.exists());

    success(dir.run(&["new", "my project", "--id", "local.example"]));
    let metadata_path = root.join("kestrel.json");
    let original = fs::read(&metadata_path).unwrap();
    let manifest: serde_json::Value = serde_json::from_slice(&original).unwrap();
    assert_eq!(manifest["id"], "local.example");
    assert_eq!(manifest["version"], "0.1.0");
    assert_eq!(
        manifest["sdk_version"],
        kestrel_runtime::package::SDK_VERSION
    );
    assert!(manifest.get("host_requirement").is_none());
    let source_path = root.join("src/lib.rs");
    let source = fs::read_to_string(&source_path).unwrap();
    assert!(source.contains("kestrel_sdk::fps!"), "{source}");
    let cargo = fs::read_to_string(root.join("Cargo.toml")).unwrap();
    assert!(cargo.contains("[workspace]"), "{cargo}");
    assert!(cargo.contains("path = \"sdk\""), "{cargo}");
    assert!(root.join("sdk/src/lib.rs").is_file());
    assert!(root.join("LICENSE.txt").is_file());
    assert!(root.join("sdk/LICENSE-MIT.txt").is_file());
    assert!(root.join("sdk/LICENSE-APACHE.txt").is_file());

    fs::write(&source_path, b"local edit").unwrap();
    failure(dir.run(&["new", "my project", "--id", "another.name"]));
    assert_eq!(fs::read(source_path).unwrap(), b"local edit");
    assert_eq!(fs::read(metadata_path).unwrap(), original);
}

#[test]
fn fps_author_commands_require_consent_and_reject_project_metadata_and_source_changes() {
    let dir = Fixture::new();
    success(dir.run(&["new", "project", "--id", "local.example"]));
    for args in [
        &["dev", "project"][..],
        &["compile", "project", "output.kplugin"][..],
        &["dev", "project", "--trusted-local", "--bogus"][..],
        &[
            "compile",
            "project",
            "output.kplugin",
            "--trusted-local",
            "--watch",
        ][..],
        &["dev", "project", "--trusted-local", "--sysroot"][..],
    ] {
        failure(dir.run(args));
    }
    assert!(!dir.0.join("output.kplugin").exists());

    let metadata_path = dir.0.join("project/kestrel.json");
    let original = fs::read(&metadata_path).unwrap();
    let metadata: serde_json::Value = serde_json::from_slice(&original).unwrap();
    for (key, value) in [
        ("id", "not-dotted"),
        ("version", "not-semver"),
        ("sdk_version", "99.0.0"),
        ("source", "../outside.rs"),
        ("host_requirement", "*"),
    ] {
        let mut edited = metadata.clone();
        edited[key] = value.into();
        fs::write(&metadata_path, serde_json::to_vec(&edited).unwrap()).unwrap();
        failure(dir.run(&["dev", "project", "--trusted-local"]));
        failure(dir.run(&["compile", "project", "output.kplugin", "--trusted-local"]));
        assert!(!dir.0.join("output.kplugin").exists());
    }

    fs::write(metadata_path, original).unwrap();
    let source_path = dir.0.join("project/src/lib.rs");
    for source in [vec![b' '; 64 * 1024 + 1], vec![0xff]] {
        fs::write(&source_path, source).unwrap();
        failure(dir.run(&["dev", "project", "--trusted-local"]));
        failure(dir.run(&["compile", "project", "output.kplugin", "--trusted-local"]));
        assert!(!dir.0.join("output.kplugin").exists());
    }
}

#[test]
fn fps_author_watch_eof_preserves_the_last_invalid_result() {
    let dir = Fixture::new();
    success(dir.run(&["new", "project", "--id", "local.bad"]));
    fs::write(dir.0.join("project/kestrel.json"), b"{}").unwrap();
    let out = dir
        .command(&["dev", "project", "--watch", "--trusted-local"])
        .stdin(Stdio::null())
        .output()
        .unwrap();
    let diagnostic = failure(out);
    assert!(diagnostic.contains("Project unavailable"));
    assert!(diagnostic.contains("last preview failed"));
}

#[test]
fn fps_author_compile_preserves_existing_output() {
    let dir = Fixture::new();
    success(dir.run(&["new", "project", "--id", "local.example"]));
    let output = dir.0.join("output.kplugin");
    fs::write(&output, b"existing destination").unwrap();
    let error = failure(dir.run(&["compile", "project", "output.kplugin", "--trusted-local"]));
    assert!(error.contains("already exists"), "{error}");
    assert_eq!(fs::read(output).unwrap(), b"existing destination");
}
