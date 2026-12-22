// SPDX-License-Identifier: GPL-3.0-only
#![forbid(unsafe_code)]

use kestrel_core::{history::Editor, profile::ProfileStore};
use std::fs;
use std::io;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

#[test]
fn identical_targeted_edit_keeps_descendants_in_sync_after_restart() -> io::Result<()> {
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
    let parent = target.join(format!("cascade-edit-{}-{stamp}", std::process::id()));
    fs::create_dir(&parent)?;
    let root = parent.join("profiles");
    let manifest = root.join("manifest.json");
    let mut store = ProfileStore::init(&root)?;
    let original = "#fps {color:#fea;} #fps{color:#1234;}\r\n#keys{y:23px; padding:8px;}\r\n";
    store.set_kss(original)?;
    let base = store.selected();
    let child = store.create("Child", Some(base))?;
    let leaf = store.create("Leaf", Some(child))?;
    store.select(child)?;

    // Mirror CLI set against the winning declaration in an inherited sheet.
    let before = fs::read(&manifest)?;
    let mut editor = Editor::new(store.kss()).unwrap();
    editor.edit("fps", "color", "#1234").unwrap();
    assert_eq!(editor.valid(), original);
    store.set_kss(editor.valid())?;
    assert_eq!(fs::read(&manifest)?, before);

    let lease = ProfileStore::begin_display(&root)?;
    assert!(store.set_kss(editor.valid()).is_err());
    lease.finish()?;
    let mut stale = store;
    let mut reopened = ProfileStore::open(&root)?;
    reopened.select(base)?;
    let updated = original.replace("23px", "99px");
    reopened.set_kss(&updated)?;
    assert!(stale.set_kss(editor.valid()).is_err());
    reopened.select(leaf)?;
    assert_eq!(reopened.kss(), updated);

    // A real change still detaches only the selected profile.
    let mut editor = Editor::new(reopened.kss()).unwrap();
    editor.edit("fps", "color", "#4567").unwrap();
    reopened.set_kss(editor.valid())?;
    let mut final_store = ProfileStore::open(&root)?;
    assert_eq!(final_store.kss(), updated.replace("#1234", "#4567"));
    final_store.select(child)?;
    assert_eq!(final_store.kss(), updated);

    assert_eq!(
        parent.canonicalize()?,
        target.canonicalize()?.join(parent.file_name().unwrap())
    );
    fs::remove_dir_all(parent)
}
