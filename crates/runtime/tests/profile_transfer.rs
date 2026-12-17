use kestrel_store::{PersonalOptions, References, SharedProfile, Sources, Store};
use std::{
    fs,
    io::ErrorKind,
    path::PathBuf,
    process::{Command, Output},
    sync::atomic::{AtomicUsize, Ordering},
};

static NEXT_DIR: AtomicUsize = AtomicUsize::new(0);

struct Fixture(PathBuf);

impl Fixture {
    fn new() -> Self {
        let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
        fs::create_dir_all(&root).unwrap();
        loop {
            let id = NEXT_DIR.fetch_add(1, Ordering::Relaxed);
            let path = root.join(format!("kestrel-transfer-{}-{id}", std::process::id()));
            match fs::create_dir(&path) {
                Ok(()) => return Self(path),
                Err(error) if error.kind() == ErrorKind::AlreadyExists => continue,
                Err(error) => panic!("create transfer fixture directory: {error}"),
            }
        }
    }

    fn store(&self) -> Store {
        Store::open(self.0.join("local data")).unwrap()
    }

    fn saved(&self) -> Vec<u8> {
        fs::read(self.0.join("local data/profiles.json")).unwrap()
    }

    fn profile(&self, args: &[&str]) -> Output {
        self.profile_at("local data", args)
    }

    fn profile_at(&self, data: &str, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_kestrel"))
            .current_dir(&self.0)
            .arg("profile")
            .args(args)
            .args(["--data", data])
            .output()
            .unwrap()
    }

    fn transfer(
        &self,
        operation: &str,
        file: &str,
        name: &str,
        parts: &str,
        extra: &[&str],
    ) -> Output {
        Command::new(env!("CARGO_BIN_EXE_kestrel"))
            .current_dir(&self.0)
            .args([
                "profile",
                operation,
                "1",
                file,
                "--name",
                name,
                "--parts",
                parts,
                "--data",
                "local data",
            ])
            .args(extra)
            .output()
            .unwrap()
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn success(output: Output) -> String {
    assert!(output.status.success(), "{output:?}");
    String::from_utf8(output.stdout).unwrap()
}

fn failure(output: Output) {
    assert!(!output.status.success(), "{output:?}");
}

fn digest(preview: &str) -> &str {
    let value = preview
        .lines()
        .find_map(|line| line.strip_prefix("Confirmation SHA-256 "))
        .unwrap_or_else(|| panic!("missing confirmation digest: {preview}"));
    assert_eq!(value.len(), 64);
    assert!(
        value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
    );
    value
}

#[test]
fn export_and_confirmed_import_resolve_links_and_preserve_selection() {
    let fixture = Fixture::new();
    let mut store = fixture.store();
    let source = store
        .create("Private source label", "/* private style */")
        .unwrap();
    store
        .set_sources(
            1,
            Sources {
                style: Some(source),
                controls: Some(source),
                references: Some(source),
            },
        )
        .unwrap();
    store
        .set_references(
            source,
            References {
                plugins: vec!["private.widget".into()],
                resources: vec!["shareable.pack".into()],
                shader: Some("private.shader".into()),
            },
        )
        .unwrap();
    store
        .apply_options(
            source,
            &PersonalOptions {
                sensitivity: Some(0.625),
                keys: [("jump".into(), 42)].into(),
                ..Default::default()
            },
        )
        .unwrap();
    store.save().unwrap();
    let original = fixture.saved();
    let package = "test output.kprofile";
    let path = fixture.0.join(package);
    success(fixture.transfer("export", package, "Public", "bindings,resources", &[]));
    let exported = fs::read(&path).unwrap();
    let shared = SharedProfile::preview_file(&path).unwrap();
    assert_eq!(shared.name, "Public");
    assert_eq!(shared.options.keys["jump"], 42);
    assert_eq!(shared.references.resources, ["shareable.pack"]);
    for omitted in [
        "Private source label",
        "private style",
        "private.widget",
        "private.shader",
        "0.625",
    ] {
        assert!(
            !String::from_utf8_lossy(&exported).contains(omitted),
            "{omitted}"
        );
    }
    failure(fixture.transfer("export", package, "Different", "preferences", &[]));
    assert_eq!(fs::read(&path).unwrap(), exported);
    assert_eq!(fixture.saved(), original);

    let mut incoming = shared;
    incoming.options.keys.insert("jump".into(), 33);
    incoming.references.resources = vec!["ignored.pack".into()];
    fs::write(&path, incoming.encode().unwrap()).unwrap();
    let preview = success(fixture.transfer("import", package, "Imported copy", "bindings", &[]));
    assert_eq!(fixture.saved(), original);
    let confirmed = ["--confirm", digest(&preview)];
    success(fixture.transfer("import", package, "Imported copy", "bindings", &confirmed));
    let reopened = fixture.store();
    assert_eq!(reopened.selected(), store.selected());
    assert_eq!(&reopened.profiles()[..2], store.profiles());
    let copy = reopened
        .profiles()
        .iter()
        .find(|profile| profile.name == "Imported copy")
        .unwrap();
    let mut expected = store.resolved(1).unwrap();
    expected.id = copy.id;
    expected.name = "Imported copy".into();
    expected.sources = Sources::default();
    expected.options.keys.insert("jump".into(), 33);
    assert_eq!(reopened.resolved(copy.id).unwrap(), expected);
    let saved = fixture.saved();
    failure(fixture.transfer("import", package, "Imported copy", "bindings", &confirmed));
    assert_eq!(fixture.saved(), saved);
}

#[test]
fn stale_import_confirmations_cannot_mutate_the_store() {
    let fixture = Fixture::new();
    let mut store = fixture.store();
    store.save().unwrap();
    let mut shared = store.share(1).unwrap();
    shared.options.keys.insert("jump".into(), 33);
    let package = "input.kprofile";
    let path = fixture.0.join(package);
    fs::write(&path, shared.encode().unwrap()).unwrap();
    let preview = success(fixture.transfer("import", package, "Reviewed", "bindings", &[]));
    let before = fixture.saved();
    shared.options.keys.insert("jump".into(), 34);
    fs::write(&path, shared.encode().unwrap()).unwrap();
    let old_confirmation = ["--confirm", digest(&preview)];
    failure(fixture.transfer("import", package, "Reviewed", "bindings", &old_confirmation));
    assert_eq!(fixture.saved(), before);

    let preview = success(fixture.transfer("import", package, "Reviewed", "bindings", &[]));
    store
        .apply_options(
            1,
            &PersonalOptions {
                gui_scale: Some(2),
                ..Default::default()
            },
        )
        .unwrap();
    store.save().unwrap();
    let edited = fixture.saved();
    failure(fixture.transfer(
        "import",
        package,
        "Reviewed",
        "bindings",
        &["--confirm", digest(&preview)],
    ));
    assert_eq!(fixture.saved(), edited);
    fs::write(path, b"broken").unwrap();
    failure(fixture.transfer("import", package, "Reviewed", "bindings", &[]));
    assert_eq!(fixture.saved(), edited);
}

#[test]
fn migrate_only_selected_options_and_leave_source_bytes_intact() {
    let fixture = Fixture::new();
    let mut store = fixture.store();
    store.save().unwrap();
    let before = fixture.saved();
    let path = fixture.0.join("options.txt");
    let input =
        b"fov:0.5\r\nkey_key.forward:17\r\nlastServer:private.invalid\r\ntoken:private-token\r\n";
    fs::write(&path, input).unwrap();
    failure(fixture.transfer("migrate", "options.txt", "Migrated", "style", &[]));
    let preview =
        success(fixture.transfer("migrate", "options.txt", "Migrated", "preferences", &[]));
    assert_eq!(fixture.saved(), before);
    for secret in ["private.invalid", "private-token"] {
        assert!(!preview.contains(secret), "{preview}");
    }
    success(fixture.transfer(
        "migrate",
        "options.txt",
        "Migrated",
        "preferences",
        &["--confirm", digest(&preview)],
    ));
    let reopened = fixture.store();
    assert_eq!(reopened.selected(), store.selected());
    let copy = reopened
        .profiles()
        .iter()
        .find(|profile| profile.name == "Migrated")
        .unwrap();
    assert_eq!(copy.options.fov_degrees, Some(90.0));
    assert_eq!(copy.options.keys, store.selected().options.keys);
    assert_eq!(fs::read(&path).unwrap(), input);
    for secret in ["private.invalid", "private-token"] {
        assert!(!String::from_utf8_lossy(&fixture.saved()).contains(secret));
    }

    let before = fixture.saved();
    fs::write(path, b"fov:NaN").unwrap();
    failure(fixture.transfer("migrate", "options.txt", "Invalid", "preferences", &[]));
    assert_eq!(fixture.saved(), before);
}

#[test]
fn style_exchange_strips_private_notes_and_validates_both_directions() {
    let fixture = Fixture::new();
    let mut store = fixture.store();
    let style = "/* personal */#fps { border: 1px/* device */solid #fff; }";
    store.set_kss(1, style).unwrap();
    let broken = store.create("Broken", "#fps {").unwrap();
    store.save().unwrap();
    let package = "style.kprofile";
    let path = fixture.0.join(package);
    let before = fixture.saved();
    success(fixture.transfer("export", package, "Neutral", "style", &[]));
    let mut shared = SharedProfile::preview_file(&path).unwrap();
    assert_eq!(shared.kss, " #fps { border: 1px solid #fff; }");
    shared.kss = "/* hidden note */ #fps { padding: 9px; }".into();
    fs::write(&path, shared.encode().unwrap()).unwrap();
    let preview = success(fixture.transfer("import", package, "Look", "style", &[]));
    assert!(preview.contains("9px"));
    assert!(!preview.contains("hidden note"));
    shared.kss = "@import 'bad';".into();
    fs::write(&path, shared.encode().unwrap()).unwrap();
    failure(fixture.transfer("import", package, "Look", "style", &[]));
    failure(fixture.profile(&["select", &broken.to_string()]));
    failure(fixture.profile(&[
        "export",
        &broken.to_string(),
        "bad.kprofile",
        "--name",
        "Broken",
        "--parts",
        "style",
    ]));
    assert!(!fixture.0.join("bad.kprofile").exists());
    assert_eq!(fixture.saved(), before);
}

#[test]
fn confirmation_binds_scope_and_undo_expires_on_the_next_save() {
    let fixture = Fixture::new();
    let mut store = fixture.store();
    store.save().unwrap();
    let src = fixture.0.join("options.txt");
    fs::write(&src, "token:ignore").unwrap();
    let migrate = |name, parts, extra: &[&str]| {
        fixture.transfer("migrate", "options.txt", name, parts, extra)
    };
    failure(migrate("New", "preferences", &[]));
    fs::write(&src, "guiScale:3").unwrap();
    for bad in [
        "",
        "preferences,",
        "preferences,preferences",
        "expert",
        "bindings",
    ] {
        failure(migrate("New", bad, &[]));
    }
    let preview = success(migrate("New", "preferences", &[]));
    let confirm = ["--confirm", digest(&preview)];
    failure(migrate("Other", "preferences", &confirm));
    failure(migrate("New", "preferences,bindings", &confirm));
    failure(migrate(
        "New",
        "preferences",
        &["--confirm", confirm[1], "unexpected"],
    ));
    fs::write(&src, "guiScale:2").unwrap();
    failure(migrate("New", "preferences", &confirm));
    fs::write(&src, "guiScale:3").unwrap();
    let save = success(migrate("New", "preferences", &confirm));
    let receipt = |s: &str| {
        s.lines()
            .find_map(|l| l.strip_prefix("Undo receipt "))
            .unwrap()
            .to_owned()
    };
    let token = receipt(&save);
    let undo = |id, token| fixture.profile(&["undo-copy", id, "--receipt", token]);
    failure(undo("1", &token));
    failure(undo("2", "wrong"));
    success(undo("2", &token));
    assert_eq!(fixture.store().profiles(), store.profiles());
    failure(undo("2", &token));
    failure(migrate("New", "preferences", &confirm));
    let preview = success(migrate("New", "preferences", &[]));
    let token = receipt(&success(migrate(
        "New",
        "preferences",
        &["--confirm", digest(&preview)],
    )));
    let saved = fixture.store();
    assert_eq!(saved.profiles()[1].id, 3);
    success(fixture.profile(&["select", "3"]));
    assert_eq!(fixture.store().selected().options.gui_scale, Some(3));
    success(fixture.profile(&["select", "1"]));
    failure(undo("3", &token));
    assert_eq!(fixture.store().profiles(), saved.profiles());
}

#[test]
fn refuse_extra_fields_even_if_the_rest_of_the_shared_file_is_valid() {
    let fixture = Fixture::new();
    let mut store = fixture.store();
    store.save().unwrap();
    let original = fixture.saved();
    let shared = serde_json::to_value(store.share(1).unwrap()).unwrap();
    for key in ["grants", "expert", "account", "paths", "sources", "module"] {
        let mut untrusted = shared.clone();
        untrusted[key] = serde_json::json!("not portable");
        fs::write(fixture.0.join("file.kprofile"), untrusted.to_string()).unwrap();
        failure(fixture.transfer("import", "file.kprofile", "Local", "style", &[]));
    }
    assert_eq!(fixture.saved(), original);
}

#[test]
fn private_backup_recovers_the_complete_profile_tree_into_an_empty_directory() {
    let fixture = Fixture::new();
    let mut store = fixture.store();
    store.set_kss(1, "#fps { x: 42px; }").unwrap();
    let parent = store.create_folder(None, "Practice").unwrap();
    let nested = store.create_folder(Some(parent), "Duels").unwrap();
    let linked = store
        .create_in(Some(nested), "Private profile", "#fps { x: 75px; }")
        .unwrap();
    store
        .set_sources(
            linked,
            Sources {
                style: Some(1),
                ..Default::default()
            },
        )
        .unwrap();
    store
        .apply_options(
            linked,
            &PersonalOptions {
                gui_scale: Some(3),
                keys: [("jump".into(), 42)].into(),
                ..Default::default()
            },
        )
        .unwrap();
    store.select(linked).unwrap();
    store.save().unwrap();
    let source = fixture.saved();
    let backup = "private snapshot.kbackup";
    let archive = fixture.0.join(backup);

    success(fixture.profile(&["backup", backup]));
    let archived = fs::read(&archive).unwrap();
    failure(fixture.profile(&["backup", backup]));
    assert_eq!(fs::read(&archive).unwrap(), archived);
    assert_eq!(fixture.saved(), source);

    let destination = "recovered data";
    let recovered_path = fixture.0.join(destination);
    fs::create_dir(&recovered_path).unwrap();
    let preview = success(fixture.profile_at(destination, &["recover", backup]));
    assert_eq!(fs::read_dir(&recovered_path).unwrap().count(), 0);
    let receipt = digest(&preview);
    fs::create_dir(fixture.0.join("other")).unwrap();
    failure(fixture.profile_at("other", &["recover", backup, "--confirm", receipt]));
    assert_eq!(fs::read_dir(fixture.0.join("other")).unwrap().count(), 0);
    let mut wrong = receipt.to_owned();
    wrong.replace_range(..1, if receipt.starts_with('0') { "1" } else { "0" });
    failure(fixture.profile_at(destination, &["recover", backup, "--confirm", &wrong]));
    assert_eq!(fs::read_dir(&recovered_path).unwrap().count(), 0);

    let marker = recovered_path.join("unrelated.txt");
    fs::write(&marker, b"keep this").unwrap();
    failure(fixture.profile_at(destination, &["recover", backup, "--confirm", receipt]));
    assert_eq!(fs::read(&marker).unwrap(), b"keep this");
    assert_eq!(fs::read_dir(&recovered_path).unwrap().count(), 1);
    fs::remove_file(marker).unwrap();

    // A different valid backup at the same name must invalidate this preview.
    let other = "other data";
    Store::open(fixture.0.join(other)).unwrap().save().unwrap();
    success(fixture.profile_at(other, &["backup", "other.kbackup"]));
    fs::copy(fixture.0.join("other.kbackup"), &archive).unwrap();
    failure(fixture.profile_at(destination, &["recover", backup, "--confirm", receipt]));
    assert_eq!(fs::read_dir(&recovered_path).unwrap().count(), 0);
    fs::write(&archive, &archived).unwrap();

    let preview = success(fixture.profile_at(destination, &["recover", backup]));
    let receipt = digest(&preview);
    success(fixture.profile_at(destination, &["recover", backup, "--confirm", receipt]));
    let profile_path = recovered_path.join("profiles.json");
    let recovered_bytes = fs::read(&profile_path).unwrap();
    assert_eq!(fs::read_dir(&recovered_path).unwrap().count(), 1);
    let recovered = Store::open(&recovered_path).unwrap();
    assert_eq!(recovered.folders(), store.folders());
    assert_eq!(recovered.profiles(), store.profiles());
    assert_eq!(recovered.selected(), store.selected());
    assert_eq!(
        recovered.resolved(linked).unwrap(),
        store.resolved(linked).unwrap()
    );
    failure(fixture.profile_at(destination, &["recover", backup, "--confirm", receipt]));
    assert_eq!(fs::read(profile_path).unwrap(), recovered_bytes);
    assert_eq!(fs::read(archive).unwrap(), archived);
    assert_eq!(fixture.saved(), source);
}

#[test]
fn backup_rejects_invalid_styles_and_recovery_preserves_damaged_stores() {
    let fixture = Fixture::new();
    let mut store = fixture.store();
    store.create("Unused", "#fps { x: 90px; }").unwrap();
    store.save().unwrap();
    let backup = "validation.kbackup";
    success(fixture.profile(&["backup", backup]));

    let destination = "existing";
    let recovered_path = fixture.0.join(destination);
    fs::create_dir(&recovered_path).unwrap();
    let preview = success(fixture.profile_at(destination, &["recover", backup]));
    let receipt = digest(&preview);
    let damaged = recovered_path.join("profiles.json");
    fs::write(&damaged, b"damaged store").unwrap();
    failure(fixture.profile_at(destination, &["recover", backup]));
    failure(fixture.profile_at(destination, &["recover", backup, "--confirm", receipt]));
    assert_eq!(fs::read(&damaged).unwrap(), b"damaged store");
    assert_eq!(fs::read_dir(&recovered_path).unwrap().count(), 1);

    let archive = fixture.0.join(backup);
    fs::write(&archive, b"malformed archive").unwrap();
    fs::remove_file(damaged).unwrap();
    failure(fixture.profile_at(destination, &["recover", backup]));
    failure(fixture.profile_at(destination, &["recover", backup, "--confirm", receipt]));
    assert_eq!(fs::read_dir(&recovered_path).unwrap().count(), 0);
    assert_eq!(fs::read(archive).unwrap(), b"malformed archive");

    let stored = fixture.0.join("local data/profiles.json");
    let mut data: serde_json::Value = serde_json::from_slice(&fixture.saved()).unwrap();
    data["profiles"][1]["kss"] = "not valid KSS".into();
    data["profiles"][1]["sources"]["style"] = 1.into();
    let invalid = serde_json::to_vec(&data).unwrap();
    fs::write(&stored, &invalid).unwrap();
    failure(fixture.profile(&["backup", "invalid.kbackup"]));
    assert!(!fixture.0.join("invalid.kbackup").exists());
    assert_eq!(fixture.saved(), invalid);

    fs::write(stored, b"damaged source").unwrap();
    failure(fixture.profile(&["backup", "damaged.kbackup"]));
    assert!(!fixture.0.join("damaged.kbackup").exists());
    assert_eq!(fixture.saved(), b"damaged source");
}
