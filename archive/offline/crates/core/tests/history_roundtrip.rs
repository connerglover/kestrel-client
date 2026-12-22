// SPDX-License-Identifier: GPL-3.0-only
#![forbid(unsafe_code)]

use kestrel_core::history::Editor;
use kestrel_core::kss::{MAX_BYTES, parse, resolve};
use kestrel_core::profile::ProfileStore;
use kestrel_core::share;
use std::fs;
use std::io;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

const INITIAL: &str = concat!(
    "/* private 🪶 C:\\local\\style */\r\n",
    "#fps { color: #f00; x: 9px; } #private { x: 37px; }\r\n",
    "#fps { color: /* winner */ #abc; } #keys { opacity: .25; }\r\n",
);

#[test]
fn visual_and_text_edits_survive_history_commit_and_reopen() -> io::Result<()> {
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
    let parent = target.join(format!("history-{}-{stamp}", std::process::id()));
    fs::create_dir(&parent)?;
    let root = parent.join("profiles");
    let mut store = ProfileStore::init(&root)?;
    store.set_kss(INITIAL)?;
    let mut editor = Editor::new(store.kss()).unwrap();

    editor.edit("fps", "color", "#01020304").unwrap();
    let visual = INITIAL.replace("#abc", "#01020304");
    let final_text = visual.replace(".25", ".875");
    editor.set(&final_text).unwrap();
    assert!(editor.undo());
    assert_eq!(editor.draft(), visual);
    assert!(editor.undo());
    assert_eq!(editor.valid(), INITIAL);
    assert!(editor.redo());
    assert_eq!(editor.valid(), visual);
    assert!(editor.redo());
    assert_eq!(editor.draft(), final_text);
    assert_eq!(ProfileStore::open(&root)?.kss(), INITIAL);

    store.set_kss(editor.valid())?;
    let restored = ProfileStore::open(&root)?;
    assert_eq!(restored.kss(), final_text);
    let preview = parse(restored.kss()).unwrap();
    assert_eq!(preview.style("fps").color, [1, 2, 3, 4]);
    assert_eq!(preview.style("keys").opacity, 0.875);
    assert!(editor.set("#fps { x: 1px; color:").is_err());
    assert!(store.set_kss(editor.draft()).is_err());
    assert_eq!(ProfileStore::open(&root)?.kss(), editor.valid());

    assert_eq!(
        parent.canonicalize()?,
        target.canonicalize()?.join(parent.file_name().unwrap())
    );
    fs::remove_dir_all(parent)
}

#[test]
fn invalid_drafts_keep_their_own_preview_and_cannot_consume_redo() {
    let mut editor = Editor::new(INITIAL).unwrap();
    let first = "#fps { color: #123; } #keys {";
    let second = "#fps { color: #123; } #keys { opacity: 2; }";
    let corrected = second.replace("2;", "1;");
    assert!(editor.set(first).is_err());
    assert!(editor.set(second).is_err());
    editor.set(&corrected).unwrap();

    for broken in [second, first] {
        assert!(editor.undo());
        assert_eq!(editor.draft(), broken);
        assert_eq!(editor.valid(), INITIAL);
        assert!(share::export(editor.draft()).is_err());
        assert!(editor.edit("fps", "x", "1px").is_err());
        assert!(editor.set(&" ".repeat(MAX_BYTES + 1)).is_err());
        assert_eq!(editor.draft(), broken);
        assert_eq!(editor.valid(), INITIAL);
    }
    assert!(editor.redo());
    assert_eq!(editor.draft(), second);
    assert_eq!(editor.valid(), INITIAL);
    assert!(editor.redo());
    assert_eq!(editor.valid(), corrected);
    assert!(editor.undo());
    editor.set(INITIAL).unwrap();
    assert!(!editor.redo());
    assert_eq!(editor.draft(), INITIAL);
}

#[test]
fn portable_preview_keeps_inherited_values_without_local_history() -> io::Result<()> {
    let mut editor = Editor::new(INITIAL).unwrap();
    editor.edit("keys", "opacity", ".50").unwrap();
    assert!(editor.set("/* draft-secret */ #keys {").is_err());
    let live = resolve([
        "#keys { x: 14px; } /* local framework */",
        "#fps { font-size: 24px; }",
        "#fps { color: #010101; }",
        "#keys { background: #abcd; }",
        editor.valid(),
    ])
    .unwrap();
    let exchange = share::export(&live.portable())?;
    let expected = share::export(
        "#fps { font-size: 24px; x: 9px; color: #abc; }
         #keys { x: 14px; opacity: .5; background: #aabbccdd; }",
    )?;
    assert_eq!(exchange, expected);
    let imported = parse(&share::preview(exchange.as_bytes())?).unwrap();
    for id in ["fps", "keys"] {
        assert_eq!(imported.style(id), live.style(id));
    }
    assert_eq!(imported.style("private").x, 0.0);
    Ok(())
}
