// SPDX-License-Identifier: GPL-3.0-only
//! Display switches are per-profile, independent of inherited style text.
#![forbid(unsafe_code)]

use kestrel_core::profile::{DisplaySet, ProfileStore};
use std::fs;
use std::io;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

const BOTH: DisplaySet = DisplaySet {
    fps: true,
    keys: true,
};
const FPS: DisplaySet = DisplaySet {
    fps: true,
    keys: false,
};
const KEYS: DisplaySet = DisplaySet {
    fps: false,
    keys: true,
};
const NEITHER: DisplaySet = DisplaySet {
    fps: false,
    keys: false,
};
const STYLE: &str = "#fps { x: 7px; }\r\n#keys { y: 57px; }\r\n";
const UPDATED: &str = "#fps { x: 19px; }\r\n#keys { y: 83px; }\r\n";

fn with_profiles(
    case: &str,
    run: impl FnOnce(&Path, ProfileStore) -> io::Result<()>,
) -> io::Result<()> {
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
    let parent = target.join(format!("displays-{case}-{}-{stamp}", std::process::id()));
    fs::create_dir(&parent)?;
    let root = parent.join("profiles");
    let mut store = ProfileStore::init(&root)?;
    store.set_kss(STYLE)?;
    run(&root, store)?;
    let expected = target.canonicalize()?.join(parent.file_name().unwrap());
    assert_eq!(parent.canonicalize()?, expected);
    fs::remove_dir_all(expected)
}

#[test]
fn all_modes_survive_reopen_and_are_frozen_for_the_display_lease() -> io::Result<()> {
    with_profiles("modes", |root, mut store| {
        assert_eq!(DisplaySet::default(), BOTH);
        assert_eq!(store.displays(), BOTH);
        let selected = store.selected();
        for mode in [FPS, KEYS, NEITHER, BOTH] {
            store.set_displays(mode)?;
            assert_eq!(store.displays(), mode);
            store = ProfileStore::open(root)?;
            assert_eq!(store.selected(), selected);
            assert_eq!(store.displays(), mode);
            assert_eq!(store.kss(), STYLE);

            let before = fs::read(root.join("manifest.json"))?;
            let lease = ProfileStore::begin_display(root)?;
            let changed = DisplaySet {
                fps: !mode.fps,
                keys: !mode.keys,
            };
            assert!(store.set_displays(changed).is_err());
            assert!(store.set_displays(mode).is_err());
            assert_eq!(store.displays(), mode);
            assert_eq!(lease.displays(), mode);
            assert_eq!(lease.kss(), STYLE);
            lease.finish()?;
            assert_eq!(fs::read(root.join("manifest.json"))?, before);
            assert_eq!(ProfileStore::open(root)?.displays(), mode);
        }
        Ok(())
    })
}

#[test]
fn nested_switches_stay_local_while_styles_follow_parents_and_copies_freeze() -> io::Result<()> {
    with_profiles("nested", |root, mut store| {
        let base = store.selected();
        store.set_displays(FPS)?;
        let child = store.create("Child", Some(base))?;
        let leaf = store.create("Leaf", Some(child))?;
        store.select(child)?;
        assert_eq!(store.displays(), BOTH);
        store.set_displays(KEYS)?;
        store.select(leaf)?;
        assert_eq!(store.displays(), BOTH);
        store.set_displays(NEITHER)?;

        // Snapshot an unselected source to distinguish it from both the
        // selected profile and the profile supplying its inherited stylesheet.
        let copy = store.duplicate(child, "Copy")?;
        let imported = store.import_style("Imported", STYLE)?;
        assert_eq!(store.selected(), leaf);
        store.select(child)?;
        store.set_displays(BOTH)?;
        store.select(base)?;
        store.set_kss(UPDATED)?;
        store.rename(child, "Renamed")?;

        let mut reopened = ProfileStore::open(root)?;
        for (id, mode, style) in [
            (base, FPS, UPDATED),
            (child, BOTH, UPDATED),
            (leaf, NEITHER, UPDATED),
            (copy, KEYS, STYLE),
            (imported, BOTH, STYLE),
        ] {
            reopened.select(id)?;
            assert_eq!(reopened.displays(), mode);
            assert_eq!(reopened.kss(), style);
            let lease = ProfileStore::begin_display(root)?;
            assert_eq!(lease.displays(), mode);
            assert_eq!(lease.kss(), style);
            lease.finish()?;
        }
        reopened.set_displays(NEITHER)?;
        reopened.select(child)?;
        assert_eq!(reopened.displays(), BOTH);
        Ok(())
    })
}

#[test]
fn stale_display_changes_cannot_overwrite_or_follow_new_selection() -> io::Result<()> {
    with_profiles("stale", |root, mut store| {
        let base = store.selected();
        let other = store.create("Other", None)?;
        let mut stale = ProfileStore::open(root)?;
        store.set_displays(KEYS)?;
        let manifest = root.join("manifest.json");
        let first = fs::read(&manifest)?;
        assert!(stale.set_displays(FPS).is_err());
        assert!(stale.set_displays(BOTH).is_err());
        assert_eq!(stale.displays(), BOTH);
        assert_eq!(fs::read(&manifest)?, first);

        let mut stale = ProfileStore::open(root)?;
        store.select(other)?;
        let second = fs::read(&manifest)?;
        assert!(stale.set_displays(NEITHER).is_err());
        assert_eq!(stale.selected(), base);
        assert_eq!(stale.displays(), KEYS);
        assert_eq!(fs::read(&manifest)?, second);
        let mut reopened = ProfileStore::open(root)?;
        assert_eq!(reopened.selected(), other);
        assert_eq!(reopened.displays(), BOTH);
        reopened.select(base)?;
        assert_eq!(reopened.displays(), KEYS);
        Ok(())
    })
}
