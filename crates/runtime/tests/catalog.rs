use sha2::{Digest, Sha256};
use std::{
    fs,
    io::ErrorKind,
    path::PathBuf,
    process::{Command, Output},
    sync::atomic::{AtomicUsize, Ordering},
};

const CATALOG: &str = "catalog data";
const LIBRARY: &str = "library";
static NEXT_DIR: AtomicUsize = AtomicUsize::new(0);

struct Fixture(PathBuf);

impl Fixture {
    fn new() -> Self {
        let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
        fs::create_dir_all(&root).unwrap();
        loop {
            let id = NEXT_DIR.fetch_add(1, Ordering::Relaxed);
            let path = root.join(format!("kestrel-catalog-{}-{id}", std::process::id()));
            match fs::create_dir(&path) {
                Ok(()) => return Self(path),
                Err(error) if error.kind() == ErrorKind::AlreadyExists => continue,
                Err(error) => panic!("create catalog fixture directory: {error}"),
            }
        }
    }

    fn run(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_kestrel"))
            .current_dir(&self.0)
            .args(args)
            .output()
            .unwrap()
    }

    fn init(&self) {
        fs::create_dir(self.0.join(CATALOG)).unwrap();
        success(self.run(&["catalog", "init", "--dir", CATALOG]));
    }

    fn catalog_bytes(&self) -> Vec<u8> {
        fs::read(self.0.join(CATALOG).join("catalog.json")).unwrap()
    }

    fn create(&self, path: &str, id: &str, revision: &str, packages: &[&str]) -> String {
        let mut args = vec![
            "catalog",
            "create",
            path,
            "--id",
            id,
            "--revision",
            revision,
        ];
        args.extend_from_slice(packages);
        success(self.run(&args));
        self.inspect(path)
    }

    fn inspect(&self, path: &str) -> String {
        let report = success(self.run(&["catalog", "inspect", path]));
        let digest = report
            .lines()
            .find_map(|line| line.strip_prefix("Source SHA-256 "))
            .unwrap_or_else(|| panic!("missing source digest: {report}"));
        assert_eq!(digest, sha(&fs::read(self.0.join(path)).unwrap()));
        digest.into()
    }

    fn source(&self, operation: &str, file: &str, digest: &str) -> Output {
        self.run(&[
            "catalog", operation, file, "--dir", CATALOG, "--sha256", digest,
        ])
    }

    fn install(&self, source: &str, file: &str, digest: &str) -> Output {
        self.run(&[
            "catalog",
            "install",
            source,
            file,
            "--dir",
            CATALOG,
            "--library",
            LIBRARY,
            "--sha256",
            digest,
        ])
    }

    fn package(&self, file: &str, version: &str, implementation: &str) -> (String, Vec<u8>) {
        use kestrel_runtime::package::{self, HOST_VERSION, Metadata, SDK_VERSION};

        let module = wat::parse_str(format!(
            r#"(module (func (export "kestrel_fps_v1") (param i32) (result i32) {implementation}))"#
        ))
        .unwrap();
        let bytes = package::encode(
            &Metadata {
                id: "fixture.counter".into(),
                version: version.into(),
                name: "Fixture counter".into(),
                publisher: "Local test author".into(),
                sdk_version: SDK_VERSION.into(),
                host_requirement: format!("={HOST_VERSION}"),
            },
            &module,
        )
        .unwrap();
        fs::write(self.0.join(file), &bytes).unwrap();
        (sha(&bytes), bytes)
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn sha(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn success(output: Output) -> String {
    assert!(output.status.success(), "{output:?}");
    String::from_utf8(output.stdout).unwrap()
}

fn failure(output: Output) {
    assert!(!output.status.success(), "{output:?}");
}

#[test]
fn official_removal_persists_and_requires_an_explicit_reviewed_add() {
    let f = Fixture::new();
    failure(f.run(&["catalog", "init", "--dir", CATALOG]));
    assert!(!f.0.join(CATALOG).exists());
    f.init();
    let initial = f.catalog_bytes();
    failure(f.run(&["catalog", "init", "--dir", CATALOG]));
    assert_eq!(f.catalog_bytes(), initial);
    let list = || success(f.run(&["catalog", "list", "--dir", CATALOG]));
    assert!(list().contains("Official source enabled"));
    success(f.run(&["catalog", "remove", "official", "--dir", CATALOG]));
    assert!(list().contains("Official source removed"));

    let official = success(f.run(&["restore", "--list"]));
    let path = f.0.join("official.json");
    fs::write(&path, official.as_bytes()).unwrap();
    let pin = sha(official.as_bytes());
    let removed = f.catalog_bytes();
    failure(f.source("add", "official.json", &"0".repeat(64)));
    let changed = format!("{official} ");
    fs::write(&path, changed.as_bytes()).unwrap();
    failure(f.source("add", "official.json", &pin));
    failure(f.source("add", "official.json", &sha(changed.as_bytes())));
    assert_eq!(f.catalog_bytes(), removed);
    assert!(list().contains("Official source removed"));

    fs::write(&path, official.as_bytes()).unwrap();
    success(f.source("add", "official.json", &pin));
    assert!(list().contains("Official source enabled"));
    assert_eq!(fs::read(path).unwrap(), official.as_bytes());
}

#[test]
fn community_refresh_is_monotonic_pinned_and_does_not_reinstate_official() {
    let f = Fixture::new();
    f.init();
    let (first_hash, _) = f.package("first.kplugin", "1.0.0", "local.get 0");
    let (second_hash, _) = f.package("second.kplugin", "1.1.0", "i32.const 5");
    f.package("mutant.kplugin", "1.0.0", "i32.const 42");
    let rev1 = f.create("first.json", "local.demo", "1", &["first.kplugin"]);
    let generated = fs::read(f.0.join("first.json")).unwrap();
    let manifest: serde_json::Value = serde_json::from_slice(&generated).unwrap();
    assert_eq!(manifest["id"], "local.demo");
    assert_eq!(manifest["revision"], 1);
    assert_eq!(manifest["packages"][0]["sha256"], first_hash);
    let rev2 = f.create(
        "second.json",
        "local.demo",
        "2",
        &["first.kplugin", "second.kplugin"],
    );
    let rev3 = f.create(
        "mutant.json",
        "local.demo",
        "3",
        &["mutant.kplugin", "second.kplugin"],
    );

    let initial = f.catalog_bytes();
    failure(f.source("refresh", "second.json", &rev2));
    failure(f.source("add", "first.json", &rev2));
    assert_eq!(f.catalog_bytes(), initial);
    success(f.source("add", "first.json", &rev1));
    success(f.run(&["catalog", "remove", "official", "--dir", CATALOG]));
    let added = f.catalog_bytes();
    failure(f.source("refresh", "first.json", &rev1));
    failure(f.source("refresh", "second.json", &rev1));
    assert_eq!(f.catalog_bytes(), added);
    success(f.source("refresh", "second.json", &rev2));
    let refreshed = f.catalog_bytes();
    failure(f.source("refresh", "mutant.json", &rev3));
    failure(f.source("refresh", "first.json", &rev1));
    assert_eq!(f.catalog_bytes(), refreshed);
    let list = success(f.run(&["catalog", "list", "--dir", CATALOG]));
    assert!(list.contains("Official source removed"), "{list}");
    assert!(list.contains("local.demo"), "{list}");
    let manifest: serde_json::Value =
        serde_json::from_slice(&fs::read(f.0.join("second.json")).unwrap()).unwrap();
    assert!(
        manifest["packages"]
            .as_array()
            .unwrap()
            .iter()
            .any(|package| package["version"] == "1.1.0" && package["sha256"] == second_hash)
    );
    assert_eq!(fs::read(f.0.join("first.json")).unwrap(), generated);
}

#[test]
fn install_uses_reviewed_source_and_package_bytes_and_leaves_library_inert() {
    let f = Fixture::new();
    f.init();
    let library = f.0.join(LIBRARY);
    fs::create_dir(&library).unwrap();
    let unknown = library.join("unrelated.kplugin");
    fs::write(&unknown, b"unrelated").unwrap();
    // A guest that would trap if update were executed during catalog operations.
    let (pin, package) = f.package("counter.kplugin", "1.0.0", "unreachable");
    let (other_pin, substitute) = f.package("unreviewed.kplugin", "1.0.1", "local.get 0");
    let source_pin = f.create("reviewed.json", "local.demo", "1", &["counter.kplugin"]);
    let path = f.0.join("reviewed.json");
    let original = fs::read(&path).unwrap();
    let mut malformed: serde_json::Value = serde_json::from_slice(&original).unwrap();
    malformed["packages"][0]["sha256"] = "not-a-hash".into();
    let altered = serde_json::to_vec(&malformed).unwrap();
    fs::write(&path, &altered).unwrap();
    failure(f.run(&["catalog", "inspect", "reviewed.json"]));
    failure(f.source("add", "reviewed.json", &sha(&altered)));
    fs::write(&path, &original).unwrap();

    failure(f.install("local.demo", "counter.kplugin", &pin));
    success(f.source("add", "reviewed.json", &source_pin));
    let saved = f.catalog_bytes();
    failure(f.install("local.other", "counter.kplugin", &pin));
    failure(f.install("local.demo", "unreviewed.kplugin", &other_pin));
    let candidate = f.0.join("counter.kplugin");
    fs::write(&candidate, substitute).unwrap();
    failure(f.install("local.demo", "counter.kplugin", &pin));
    assert_eq!(fs::read_dir(&library).unwrap().count(), 1);
    fs::write(&candidate, &package).unwrap();
    success(f.install("local.demo", "counter.kplugin", &pin));
    let entry = library.join(format!("kestrel-{pin}.kplugin"));
    assert_eq!(fs::read(&entry).unwrap(), package);
    assert_eq!(f.catalog_bytes(), saved);
    assert_eq!(fs::read(&unknown).unwrap(), b"unrelated");
    assert_eq!(fs::read_dir(&library).unwrap().count(), 2);
    assert!(!f.0.join("data").exists());
    assert!(!f.0.join("profiles.json").exists());

    success(f.run(&["catalog", "remove", "local.demo", "--dir", CATALOG]));
    let removed = f.catalog_bytes();
    let revision2 = f.create("newer.json", "local.demo", "2", &["counter.kplugin"]);
    failure(f.source("refresh", "newer.json", &revision2));
    failure(f.install("local.demo", "counter.kplugin", &pin));
    assert_eq!(f.catalog_bytes(), removed);
    assert_eq!(fs::read(entry).unwrap(), package);
    assert_eq!(fs::read(unknown).unwrap(), b"unrelated");
}

#[test]
fn hostile_source_documents_are_rejected_without_changing_the_catalog() {
    let f = Fixture::new();
    f.init();
    f.package("fixture.kplugin", "1.0.0", "local.get 0");
    f.create("valid.json", "local.demo", "1", &["fixture.kplugin"]);
    let original = fs::read_to_string(f.0.join("valid.json")).unwrap();
    let manifest: serde_json::Value = serde_json::from_str(&original).unwrap();
    let entry = &manifest["packages"][0];

    let mut cases = vec![
        ("invalid JSON", b"{broken".to_vec()),
        ("invalid UTF-8", vec![0xff]),
        (
            "oversize",
            format!("{original}{}", " ".repeat(65_536)).into_bytes(),
        ),
        (
            "duplicate source field",
            original.replacen('{', r#"{"format":1,"#, 1).into_bytes(),
        ),
        (
            "duplicate package field",
            original
                .replacen(
                    &format!("\"id\": {}", entry["id"]),
                    &format!("\"id\": {}, \"id\": {}", entry["id"], entry["id"]),
                    1,
                )
                .into_bytes(),
        ),
        (
            "top-level positional array",
            serde_json::to_vec(&serde_json::json!([
                manifest["format"],
                manifest["id"],
                manifest["revision"],
                manifest["packages"]
            ]))
            .unwrap(),
        ),
    ];
    let mut positional = manifest.clone();
    positional["packages"][0] = serde_json::json!([
        entry["id"],
        entry["name"],
        entry["publisher"],
        entry["version"],
        entry["sha256"],
        entry["permission"],
        entry["builder"],
        entry["source"]
    ]);
    cases.push((
        "package positional array",
        serde_json::to_vec(&positional).unwrap(),
    ));
    for (label, field, value) in [
        ("bidi", "name", "Counter\u{202e}text"),
        ("control", "publisher", "Author\u{001b}text"),
    ] {
        let mut edited = manifest.clone();
        edited["packages"][0][field] = value.into();
        cases.push((label, serde_json::to_vec(&edited).unwrap()));
    }
    for id in ["official", "official.mirror", "kestrel.mirror"] {
        let mut edited = manifest.clone();
        edited["id"] = id.into();
        cases.push((id, serde_json::to_vec(&edited).unwrap()));
    }

    let saved = f.catalog_bytes();
    for (label, bytes) in cases {
        assert_ne!(bytes, original.as_bytes(), "{label}");
        let path = f.0.join("hostile.json");
        fs::write(&path, &bytes).unwrap();
        for output in [
            f.run(&["catalog", "inspect", "hostile.json"]),
            f.source("add", "hostile.json", &sha(&bytes)),
        ] {
            assert!(!output.status.success(), "{label}: {output:?}");
        }
        assert_eq!(fs::read(path).unwrap(), bytes, "{label}");
        assert_eq!(f.catalog_bytes(), saved, "{label}");
    }
}

#[test]
fn real_package_digest_cannot_authorize_a_catalog_listing_with_false_metadata() {
    let f = Fixture::new();
    f.init();
    fs::create_dir(f.0.join(LIBRARY)).unwrap();
    let (pin, bytes) = f.package("counter.kplugin", "1.0.0", "local.get 0");
    f.create("source.json", "local.demo", "1", &["counter.kplugin"]);
    let path = f.0.join("source.json");
    let mut document: serde_json::Value =
        serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    document["packages"][0]["publisher"] = "Different claimed author".into();
    fs::write(&path, serde_json::to_vec(&document).unwrap()).unwrap();
    let altered_pin = f.inspect("source.json");
    success(f.source("add", "source.json", &altered_pin));
    let saved = f.catalog_bytes();

    let result = f.install("local.demo", "counter.kplugin", &pin);
    assert!(!result.status.success(), "{result:?}");
    assert!(String::from_utf8_lossy(&result.stderr).contains("differs from the catalog listing"));
    assert_eq!(fs::read(f.0.join("counter.kplugin")).unwrap(), bytes);
    assert_eq!(fs::read_dir(f.0.join(LIBRARY)).unwrap().count(), 0);
    assert_eq!(f.catalog_bytes(), saved);
}

#[test]
fn diff_never_writes_and_withdrawn_versions_keep_their_original_pins() {
    let f = Fixture::new();
    f.init();
    let (first, _) = f.package("first.kplugin", "1.0.0", "local.get 0");
    let (replacement, _) = f.package("replacement.kplugin", "1.1.0", "i32.const 5");
    f.package("changed.kplugin", "1.0.0", "i32.const 42");
    let initial = f.create("initial.json", "local.demo", "1", &["first.kplugin"]);
    let withdrawal = f.create(
        "withdrawal.json",
        "local.demo",
        "2",
        &["replacement.kplugin"],
    );
    let changed = f.create("changed.json", "local.demo", "3", &["changed.kplugin"]);
    let returned = f.create("returned.json", "local.demo", "3", &["first.kplugin"]);
    success(f.source("add", "initial.json", &initial));
    let saved = f.catalog_bytes();
    let directory_contents = || {
        fs::read_dir(f.0.join(CATALOG))
            .unwrap()
            .map(|entry| {
                let entry = entry.unwrap();
                (entry.file_name(), fs::read(entry.path()).unwrap())
            })
            .collect::<std::collections::BTreeMap<_, _>>()
    };
    let before_diff = directory_contents();
    let diff = success(f.run(&["catalog", "diff", "withdrawal.json", "--dir", CATALOG]));
    for evidence in [first.as_str(), replacement.as_str(), withdrawal.as_str()] {
        assert!(diff.contains(evidence), "{diff}");
    }
    assert_eq!(f.catalog_bytes(), saved);
    assert_eq!(directory_contents(), before_diff);

    success(f.source("refresh", "withdrawal.json", &withdrawal));
    let withdrawn = f.catalog_bytes();
    failure(f.run(&["catalog", "diff", "changed.json", "--dir", CATALOG]));
    failure(f.source("refresh", "changed.json", &changed));
    assert_eq!(f.catalog_bytes(), withdrawn);
    success(f.source("refresh", "returned.json", &returned));

    success(f.run(&["catalog", "remove", "official", "--dir", CATALOG]));
    let official = success(f.run(&["restore", "--list"]));
    fs::write(f.0.join("official.json"), &official).unwrap();
    let removed = f.catalog_bytes();
    let diff = success(f.run(&["catalog", "diff", "official.json", "--dir", CATALOG]));
    assert!(
        diff.contains("would enable the official inventory"),
        "{diff}"
    );
    failure(f.source("refresh", "official.json", &sha(official.as_bytes())));
    assert_eq!(f.catalog_bytes(), removed);
}

#[test]
fn corrupted_local_catalog_is_never_reseeded_or_overwritten() {
    let f = Fixture::new();
    f.init();
    f.package("fixture.kplugin", "1.0.0", "local.get 0");
    let source = f.create("source.json", "local.demo", "1", &["fixture.kplugin"]);
    let path = f.0.join(CATALOG).join("catalog.json");
    let corrupt = b"corrupted catalog registry";
    fs::write(&path, corrupt).unwrap();
    for operation in ["init", "list"] {
        failure(f.run(&["catalog", operation, "--dir", CATALOG]));
    }
    failure(f.run(&["catalog", "remove", "official", "--dir", CATALOG]));
    failure(f.run(&["catalog", "diff", "source.json", "--dir", CATALOG]));
    for operation in ["add", "refresh"] {
        failure(f.source(operation, "source.json", &source));
    }
    assert_eq!(fs::read(path).unwrap(), corrupt);
    assert_eq!(fs::read_dir(f.0.join(CATALOG)).unwrap().count(), 1);
}

#[test]
fn local_updates_respect_exact_history_and_semver_without_activating() {
    let f = Fixture::new();
    f.init();
    fs::create_dir(f.0.join(LIBRARY)).unwrap();
    let (installed, bytes) = f.package("old.kplugin", "1.0.0", "local.get 0");
    f.package("other.kplugin", "1.0.0", "i32.const 1");
    f.package("next.kplugin", "1.10.0", "i32.const 2");
    f.package("minor.kplugin", "1.9.0", "i32.const 3");
    f.package("beta.kplugin", "2.0.0-beta.1", "i32.const 4");
    let pin = f.create("local.json", "test.local", "1", &["old.kplugin"]);
    success(f.source("add", "local.json", &pin));
    success(f.install("test.local", "old.kplugin", &installed));
    let updates = |id: &str| {
        success(f.run(&[
            "catalog",
            "updates",
            id,
            "--dir",
            CATALOG,
            "--library",
            LIBRARY,
        ]))
    };
    assert!(updates("test.local").starts_with("0 newer"));
    let shadow = f.create(
        "other.json",
        "test.shadow",
        "1",
        &["other.kplugin", "next.kplugin"],
    );
    success(f.source("add", "other.json", &shadow));
    assert!(updates("test.shadow").starts_with("0 newer"));
    let next = f.create(
        "refresh.json",
        "test.local",
        "2",
        &["minor.kplugin", "next.kplugin", "beta.kplugin"],
    );
    success(f.source("refresh", "refresh.json", &next));
    let saved = f.catalog_bytes();
    let output = updates("test.local");
    assert!(
        output.contains("Candidate fixture.counter 1.10.0 "),
        "{output}"
    );
    assert_eq!(output.matches("Candidate ").count(), 1);
    assert_eq!(saved, f.catalog_bytes());
    let library = f.0.join(LIBRARY);
    assert_eq!(fs::read_dir(&library).unwrap().count(), 1);
    let file = library.join(format!("kestrel-{installed}.kplugin"));
    assert_eq!(fs::read(&file).unwrap(), bytes);
    fs::write(file, b"damaged").unwrap();
    assert!(updates("test.local").starts_with("0 newer"));
}
