// SPDX-License-Identifier: GPL-3.0-only
//! Fault injection against disposable persisted profiles, using the public API.
#![forbid(unsafe_code)]

use kestrel_core::profile::ProfileStore;
use serde_json::{Value, json};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

const BASE: &str = "#fps { x: 5px; }\r\n";
const CUSTOM: &str = "#keys { y: 19px; }\n";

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
        let path = target.join(format!("profile-{case}-{}-{stamp}", std::process::id()));
        fs::create_dir(&path)?;
        let fixture = Self(path);
        let mut store = ProfileStore::init(&fixture.root())?;
        store.set_kss(BASE)?;
        let parent = store.create("Practice", Some(store.selected()))?;
        let leaf = store.create("Duels", Some(parent))?;
        store.select(leaf)?;
        Ok(fixture)
    }

    fn root(&self) -> PathBuf {
        self.0.join("data")
    }

    fn manifest(&self) -> PathBuf {
        self.root().join("manifest.json")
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
fn malformed_profiles_cannot_be_displayed_or_repaired_by_a_stale_rename() -> io::Result<()> {
    let dir = Fixture::new("corrupt")?;
    let mut stale = ProfileStore::open(&dir.root())?;
    let saved = fs::read(dir.manifest())?;
    let good: Value = serde_json::from_slice(&saved)?;
    for (index, key, value) in [
        (2_usize, "name", json!("Practice")),
        (2, "name", json!("pRACtice")),
        (1, "parent", json!(2)), // self-reference
        (1, "parent", json!(3)), // Practice → Duels → Practice
        (2, "id", json!(2)),
        (2, "parent", json!(88)),
        (0, "kss", json!("#fps { opacity: 2; }")),
    ] {
        let mut damaged = good.clone();
        damaged["profiles"][index][key] = value;
        let bytes = serde_json::to_vec(&damaged)?;
        fs::write(dir.manifest(), &bytes)?;
        assert!(ProfileStore::open(&dir.root()).is_err());
        assert!(ProfileStore::begin_display(&dir.root()).is_err());
        assert!(stale.rename(stale.selected(), "Overwrite").is_err());
        assert_eq!(stale.selected_name(), "Duels");
        assert_eq!(stale.kss(), BASE);
        assert_eq!(fs::read(dir.manifest())?, bytes);
    }
    fs::write(dir.manifest(), saved)?;
    ProfileStore::begin_display(&dir.root())?.finish()?;
    Ok(())
}

#[test]
fn external_selection_change_with_same_revision_rejects_stale_rename() -> io::Result<()> {
    let dir = Fixture::new("selection")?;
    let mut stale = ProfileStore::open(&dir.root())?;
    let leaf = stale.selected();
    let mut external: Value = serde_json::from_slice(&fs::read(dir.manifest())?)?;
    external["selected_profile"] = json!(2);
    external["profiles"][1]["kss"] = json!(CUSTOM);
    let replacement = serde_json::to_vec(&external)?;
    fs::write(dir.manifest(), &replacement)?;

    assert!(stale.rename(leaf, "Old edit").is_err());
    assert_eq!(stale.selected(), leaf);
    assert_eq!(stale.selected_name(), "Duels");
    assert_eq!(fs::read(dir.manifest())?, replacement);
    let mut current = ProfileStore::open(&dir.root())?;
    current.rename(leaf, "Ranked")?;
    let mut reopened = ProfileStore::open(&dir.root())?;
    assert_eq!(reopened.selected_name(), "Practice");
    assert_eq!(reopened.kss(), CUSTOM);
    reopened.select(leaf)?;
    assert_eq!(reopened.selected_name(), "Ranked");
    assert_eq!(reopened.kss(), CUSTOM);
    Ok(())
}

#[test]
fn rollback_and_id_reuse_cannot_redirect_an_old_rename() -> io::Result<()> {
    let dir = Fixture::new("rollback")?;
    let saved = fs::read(dir.manifest())?;
    let mut previous = ProfileStore::open(&dir.root())?;
    let old_id = previous.import_style("Original", CUSTOM)?;
    fs::write(dir.manifest(), &saved)?;
    assert!(previous.rename(old_id, "After rollback").is_err());
    assert_eq!(fs::read(dir.manifest())?, saved);

    // Both branches now have identical numeric IDs, revision and selection.
    let mut restored = ProfileStore::open(&dir.root())?;
    assert_eq!(restored.import_style("Replacement", BASE)?, old_id);
    let before = fs::read(dir.manifest())?;
    assert!(previous.rename(old_id, "Wrong branch").is_err());
    assert_eq!(fs::read(dir.manifest())?, before);
    let mut current = ProfileStore::open(&dir.root())?;
    current.select(old_id)?;
    assert_eq!(current.selected_name(), "Replacement");
    assert_eq!(current.kss(), BASE);
    Ok(())
}
