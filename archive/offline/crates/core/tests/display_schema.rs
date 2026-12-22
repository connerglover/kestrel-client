// SPDX-License-Identifier: GPL-3.0-only
//! Exercise the persisted schema at both profile-open and display-lease boundaries.
#![forbid(unsafe_code)]

use kestrel_core::profile::{DisplaySet, ProfileStore};
use serde_json::{Value, json};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

struct Fixture(PathBuf);

impl Fixture {
    fn new(case: &str) -> io::Result<Self> {
        let target = Path::new(env!("CARGO_MANIFEST_DIR"))
            .ancestors()
            .nth(2)
            .unwrap()
            .join("target");
        fs::create_dir_all(&target)?;
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = target.join(format!(
            "display-schema-{case}-{}-{stamp}",
            std::process::id()
        ));
        ProfileStore::init(&root)?;
        Ok(Self(root))
    }

    fn manifest(&self) -> PathBuf {
        self.0.join("manifest.json")
    }

    #[track_caller]
    fn reject(&self, document: &str) -> io::Result<()> {
        let safety = self.0.join("safety");
        let closed = fs::read(&safety)?;
        fs::write(self.manifest(), document)?;
        let Err(error) = ProfileStore::open(&self.0) else {
            panic!("opened malformed profile manifest: {document}");
        };
        assert!(!error.to_string().contains("PRIVATE"));
        assert!(ProfileStore::begin_display(&self.0).is_err(), "{document}");
        assert_eq!(fs::read(&safety)?, closed);
        assert_eq!(fs::read(self.manifest())?, document.as_bytes());
        Ok(())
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

fn v1() -> Value {
    json!({
        "schema": 1, "revision": 5, "selected_profile": 1,
        "profiles": [
            {"id": 1, "name": "Default", "parent": null, "kss": "#fps { x: 8px; }"},
            {"id": 2, "name": "Other", "parent": 1, "kss": null}
        ]
    })
}

fn v2() -> Value {
    let mut document = v1();
    document["schema"] = json!(2);
    document["profiles"][0]["displays"] = json!({"fps": false, "keys": true});
    document["profiles"][1]["displays"] = json!({"fps": true, "keys": false});
    document
}

#[test]
fn schema_one_cannot_smuggle_flags_even_on_an_unselected_profile() -> io::Result<()> {
    let fixture = Fixture::new("legacy")?;
    let legacy = v1().to_string();
    fs::write(fixture.manifest(), &legacy)?;
    ProfileStore::open(&fixture.0)?;
    ProfileStore::begin_display(&fixture.0)?.finish()?;
    assert_eq!(fs::read_to_string(fixture.manifest())?, legacy);

    let mut downgraded = v2();
    downgraded["schema"] = json!(1);
    fixture.reject(&downgraded.to_string())?;
    for flags in [json!(null), json!({"fps": true, "keys": true})] {
        let mut mixed = v1();
        mixed["profiles"][1]["displays"] = flags;
        fixture.reject(&mixed.to_string())?;
    }
    Ok(())
}

#[test]
fn schema_two_requires_complete_typed_flags_on_every_profile() -> io::Result<()> {
    let fixture = Fixture::new("fields")?;
    for index in [0_usize, 1] {
        let mut missing = v2();
        missing["profiles"][index]
            .as_object_mut()
            .unwrap()
            .remove("displays")
            .unwrap();
        fixture.reject(&missing.to_string())?;
        for flags in [
            json!(null),
            json!([false, true]),
            json!({"fps": false}),
            json!({"keys": true}),
            json!({"fps": null, "keys": true}),
            json!({"fps": false, "keys": 1}),
            json!({"fps": "false", "keys": true}),
            json!({"fps": false, "keys": true, "grants": ["PRIVATE"]}),
        ] {
            let mut malformed = v2();
            malformed["profiles"][index]["displays"] = flags;
            fixture.reject(&malformed.to_string())?;
        }
    }
    Ok(())
}

#[test]
fn positional_manifests_and_profile_rows_are_never_valid_objects() -> io::Result<()> {
    let fixture = Fixture::new("arrays")?;
    for mut document in [v1(), v2()] {
        // Serde's derived struct visitors also accept fields in positional order.
        let positional = json!([document["schema"], 5, 1, document["profiles"]]);
        fixture.reject(&positional.to_string())?;
        let profile = &document["profiles"][1];
        let mut row = vec![json!(2), json!("Other"), json!(1), Value::Null];
        if let Some(flags) = profile.get("displays") {
            row.push(flags.clone());
        }
        document["profiles"][1] = Value::Array(row);
        fixture.reject(&document.to_string())?;
    }
    Ok(())
}

#[test]
fn duplicate_fields_cannot_override_display_preferences() -> io::Result<()> {
    let fixture = Fixture::new("duplicates")?;
    // Insert keys into the raw JSON. A Value would collapse duplicate fields.
    let valid = v2().to_string();
    for (key, value) in [
        ("schema", "1"),
        ("displays", r#"{"fps":true,"keys":false}"#),
        ("fps", "true"),
        ("keys", "false"),
    ] {
        let field = format!(r#""{key}":"#);
        let malformed = valid.replacen(&field, &format!("{field}{value},{field}"), 1);
        assert_ne!(malformed, valid);
        fixture.reject(&malformed)?;
    }
    Ok(())
}

#[test]
fn recovery_clears_only_the_interruption_and_never_defaults_missing_flags() -> io::Result<()> {
    let fixture = Fixture::new("recovery")?;
    let valid = v2().to_string();
    fs::write(fixture.manifest(), &valid)?;
    let lease = ProfileStore::begin_display(&fixture.0)?;
    let expected = DisplaySet {
        fps: false,
        keys: true,
    };
    assert_eq!(lease.displays(), expected);
    drop(lease);
    let mut corrupt = v2();
    corrupt["profiles"][0]["displays"] = json!({"keys": true});
    let damaged = corrupt.to_string();
    fs::write(fixture.manifest(), &damaged)?;
    ProfileStore::recover_display(&fixture.0)?;
    assert_eq!(fs::read_to_string(fixture.manifest())?, damaged);
    assert!(ProfileStore::open(&fixture.0).is_err());
    assert!(ProfileStore::begin_display(&fixture.0).is_err());
    assert!(ProfileStore::recover_display(&fixture.0).is_err());
    assert_eq!(fs::read_to_string(fixture.manifest())?, damaged);

    fs::write(fixture.manifest(), &valid)?;
    assert_eq!(ProfileStore::open(&fixture.0)?.displays(), expected);
    let restored = ProfileStore::begin_display(&fixture.0)?;
    assert_eq!(restored.displays(), expected);
    restored.finish()?;
    assert_eq!(fs::read_to_string(fixture.manifest())?, valid);
    Ok(())
}
