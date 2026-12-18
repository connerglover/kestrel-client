// SPDX-License-Identifier: GPL-3.0-only
//! Exercise parent links in persisted manifests independently of the move API.
#![forbid(unsafe_code)]

use kestrel_core::profile::{DisplaySet, ProfileStore};
use serde_json::{Value, json};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

const INITIAL: &str = "#fps { x: 7px; }";
const UPDATED: &str = "#fps { x: 9px; }";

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
            "profile-graph-{case}-{}-{stamp}",
            std::process::id()
        ));
        ProfileStore::init(&root)?;
        let document = json!({
            "schema": 1, "revision": 5, "selected_profile": 1,
            "profiles": [
                {"id": 1, "name": "Child", "parent": 42, "kss": null},
                {"id": 8, "name": "Source", "parent": null, "kss": INITIAL},
                {"id": 15, "name": "Independent", "parent": null, "kss": UPDATED},
                {"id": 42, "name": "Bridge", "parent": 8, "kss": null}
            ]
        });
        fs::write(root.join("manifest.json"), serde_json::to_vec(&document)?)?;
        Ok(Self(root))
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
fn inheritance_across_sparse_ids_survives_display_schema_upgrade() -> io::Result<()> {
    let fixture = Fixture::new("upgrade")?;
    let mut store = ProfileStore::open(&fixture.0)?;
    assert_eq!(store.kss(), INITIAL);
    let graph = store.list();
    let choices = DisplaySet {
        fps: false,
        keys: true,
    };
    store.set_displays(choices)?;

    let mut reopened = ProfileStore::open(&fixture.0)?;
    assert_eq!(reopened.list(), graph);
    reopened.select(8)?;
    assert_eq!(reopened.displays(), DisplaySet::default());
    reopened.set_kss(UPDATED)?;
    reopened.select(1)?;
    assert_eq!(reopened.create("Descendant", Some(1))?, 43);
    let lease = ProfileStore::begin_display(&fixture.0)?;
    assert_eq!(lease.kss(), UPDATED);
    assert_eq!(lease.displays(), choices);
    lease.finish()
}

#[test]
fn disconnected_cycle_rejected_even_when_overrides_hide_every_link() -> io::Result<()> {
    let fixture = Fixture::new("cycle")?;
    let manifest = fixture.0.join("manifest.json");
    let safety = fixture.0.join("safety");
    let mut document: Value = serde_json::from_slice(&fs::read(&manifest)?)?;
    document["selected_profile"] = json!(15);
    document["profiles"][0]["kss"] = json!(INITIAL);
    document["profiles"][3]["kss"] = json!(INITIAL);
    let good = serde_json::to_vec(&document)?;
    fs::write(&manifest, &good)?;
    assert_eq!(ProfileStore::open(&fixture.0)?.selected(), 15);
    ProfileStore::begin_display(&fixture.0)?.finish()?;
    let closed = fs::read(&safety)?;

    // Close the independent 1 -> 42 -> 8 -> 1 chain without touching profile 15.
    document["profiles"][1]["parent"] = json!(1);
    let corrupt = serde_json::to_vec(&document)?;
    fs::write(&manifest, &corrupt)?;
    assert!(ProfileStore::open(&fixture.0).is_err());
    assert!(ProfileStore::begin_display(&fixture.0).is_err());
    assert_eq!(fs::read(&manifest)?, corrupt);
    assert_eq!(fs::read(&safety)?, closed);

    fs::write(&manifest, good)?;
    ProfileStore::begin_display(&fixture.0)?.finish()
}
