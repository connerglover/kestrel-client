// SPDX-License-Identifier: GPL-3.0-only
//! Exercise hierarchy changes through the public store, including persisted links.
#![forbid(unsafe_code)]

use kestrel_core::profile::{DisplaySet, ProfileStore};
use std::fs;
use std::io;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

const FIRST: &str = "#fps { x: 7px; }\n";
const SECOND: &str = "/* 橙 */\r\n#keys { y: 23px; }\r\n";
const LOCAL: &str = "#keys { color: #abc4; }\n";
const ONLY_KEYS: DisplaySet = DisplaySet {
    fps: false,
    keys: true,
};

fn fixture(case: &str, run: impl FnOnce(&Path, ProfileStore) -> io::Result<()>) -> io::Result<()> {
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
    let parent = target.join(format!("reparent-{case}-{}-{stamp}", std::process::id()));
    fs::create_dir(&parent)?;
    let root = parent.join("profiles");
    let mut store = ProfileStore::init(&root)?;
    store.set_kss(FIRST)?;
    run(&root, store)?;
    let expected = target.canonicalize()?.join(parent.file_name().unwrap());
    assert_eq!(parent.canonicalize()?, expected);
    fs::remove_dir_all(expected)
}

#[test]
fn moved_branch_follows_newer_parent_until_detach_freezes_its_effective_source() -> io::Result<()> {
    fixture("branch", |root, mut store| {
        let original = store.selected();
        let branch = store.create("Branch", Some(original))?;
        let leaf = store.create("Leaf", Some(branch))?;
        let sibling = store.create("Sibling", Some(original))?;
        let newer = store.import_style("Newer", SECOND)?;
        store.select(branch)?;
        store.set_displays(ONLY_KEYS)?;
        store.select(leaf)?;
        assert_eq!(store.kss(), FIRST);
        store.reparent(branch, Some(newer))?;
        assert_eq!(store.selected(), leaf);
        assert_eq!(store.kss(), SECOND);

        let mut moved = ProfileStore::open(root)?;
        assert_eq!(moved.selected(), leaf);
        assert_eq!(moved.kss(), SECOND);
        assert_eq!(moved.displays(), DisplaySet::default());
        assert!(
            moved
                .list()
                .contains(&(branch, "Branch".into(), Some(newer)))
        );
        moved.select(sibling)?;
        assert_eq!(moved.kss(), FIRST);
        moved.select(newer)?;
        let revised = SECOND.replace("23px", "31px");
        moved.set_kss(&revised)?;
        moved.select(leaf)?;
        assert_eq!(moved.kss(), revised);
        moved.select(branch)?;
        assert_eq!(moved.displays(), ONLY_KEYS);
        moved.reparent(branch, None)?;
        assert_eq!(moved.selected(), branch);
        assert_eq!(moved.kss(), revised);
        assert!(moved.inherit_style().is_err());
        moved.select(newer)?;
        moved.set_kss(LOCAL)?;

        let mut detached = ProfileStore::open(root)?;
        assert!(detached.list().contains(&(branch, "Branch".into(), None)));
        detached.select(leaf)?;
        assert_eq!(detached.kss(), revised);
        detached.reparent(branch, Some(newer))?;
        assert_eq!(detached.kss(), revised);
        detached.select(branch)?;
        detached.inherit_style()?;
        assert_eq!(detached.displays(), ONLY_KEYS);
        detached.select(leaf)?;
        assert_eq!(detached.kss(), LOCAL);
        Ok(())
    })
}

#[test]
fn explicit_style_and_display_choices_survive_move_and_detach() -> io::Result<()> {
    fixture("local", |root, mut store| {
        let child = store.create("Child", Some(store.selected()))?;
        let parent = store.import_style("Parent", SECOND)?;
        store.select(child)?;
        store.set_kss(LOCAL)?;
        store.set_displays(ONLY_KEYS)?;
        for destination in [Some(parent), None] {
            store.reparent(child, destination)?;
            store = ProfileStore::open(root)?;
            assert_eq!(store.selected(), child);
            assert_eq!(store.kss(), LOCAL);
            assert_eq!(store.displays(), ONLY_KEYS);
            assert!(store.list().contains(&(child, "Child".into(), destination)));
        }
        Ok(())
    })
}

#[test]
fn deep_move_and_cycle_rejections_preserve_stable_ids_after_reopen() -> io::Result<()> {
    fixture("deep", |root, mut store| {
        let original = store.selected();
        let branch = store.create("Branch", Some(original))?;
        let mut leaf = branch;
        for depth in 1..=72 {
            leaf = store.create(&format!("Level {depth}"), Some(leaf))?;
        }
        let new_root = store.import_style("New root", SECOND)?;
        store.select(leaf)?;
        store.reparent(branch, Some(new_root))?;
        let mut moved = ProfileStore::open(root)?;
        let manifest = root.join("manifest.json");
        let before = fs::read(&manifest)?;
        let links = moved.list();
        for (id, parent) in [
            (branch, leaf),
            (new_root, leaf), // Even a local stylesheet cannot hide a cycle.
            (leaf, leaf),
            (branch, u64::MAX),
            (u64::MAX, original),
        ] {
            assert!(moved.reparent(id, Some(parent)).is_err());
            assert_eq!(moved.list(), links);
            assert_eq!(moved.selected(), leaf);
            assert_eq!(moved.kss(), SECOND);
            assert_eq!(fs::read(&manifest)?, before);
        }
        assert_eq!(ProfileStore::open(root)?.list(), links);
        Ok(())
    })
}

#[test]
fn no_op_is_byte_identical_but_still_checks_lease_and_writer_revision() -> io::Result<()> {
    fixture("writer", |root, mut store| {
        let base = store.selected();
        let child = store.create("Child", Some(base))?;
        let manifest = root.join("manifest.json");
        let before = fs::read(&manifest)?;
        store.reparent(child, Some(base))?;
        store.reparent(base, None)?;
        assert_eq!(fs::read(&manifest)?, before);
        let lease = ProfileStore::begin_display(root)?;
        assert!(store.reparent(child, Some(base)).is_err());
        assert!(store.reparent(child, None).is_err());
        lease.finish()?;
        assert_eq!(fs::read(&manifest)?, before);

        let mut stale = ProfileStore::open(root)?;
        store.reparent(child, None)?;
        let changed = fs::read(&manifest)?;
        assert!(stale.reparent(child, Some(base)).is_err());
        assert!(stale.reparent(child, None).is_err());
        assert_eq!(fs::read(&manifest)?, changed);
        assert!(
            ProfileStore::open(root)?
                .list()
                .contains(&(child, "Child".into(), None))
        );
        Ok(())
    })
}
