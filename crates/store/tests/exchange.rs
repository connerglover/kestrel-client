use kestrel_store::{Error, SharedProfile, Sources, Store};
use std::fs;

#[test]
fn an_oversized_profile_cannot_be_shared() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = Store::open(dir.path()).unwrap();
    let escaped_kss = format!("/*{}*/", "\\".repeat(256 * 1024 - 4));
    store.set_kss(1, &escaped_kss).unwrap();
    let share = store.share(1).unwrap();
    assert!(matches!(share.encode(), Err(Error::TooLarge)));
}

#[test]
fn separate_portable_stores_never_resolve_an_import_to_a_local_profile_id() {
    let dir = tempfile::tempdir().unwrap();
    let source_root = dir.path().join("source");
    let dest_root = dir.path().join("dest");
    let mut source = Store::open(&source_root).unwrap();
    let mut dest = Store::open(&dest_root).unwrap();
    source.set_kss(1, "/* source */").unwrap();
    dest.set_kss(1, "/* destination */").unwrap();
    let source_id = source.create("Share", "").unwrap();
    let dest_id = dest.create("Private", "/* existing */").unwrap();
    assert_eq!(source_id, dest_id);
    source
        .set_sources(
            source_id,
            Sources {
                style: Some(1),
                ..Default::default()
            },
        )
        .unwrap();
    source.save().unwrap();
    dest.select(dest_id).unwrap();
    dest.save().unwrap();

    let before = fs::read(source_root.join("profiles.json")).unwrap();
    let mut wire: serde_json::Value =
        serde_json::from_slice(&source.share(source_id).unwrap().encode().unwrap()).unwrap();
    wire["grants"] = serde_json::json!([{ "profile": dest_id, "operation": "network" }]);
    assert!(SharedProfile::preview(&serde_json::to_vec(&wire).unwrap()).is_err());
    wire.as_object_mut().unwrap().remove("grants");
    let preview = SharedProfile::preview(&serde_json::to_vec(&wire).unwrap()).unwrap();
    let imported = dest.save_changes(|draft| draft.add(None, preview)).unwrap();
    let dest = Store::open(&dest_root).unwrap();
    assert_ne!(imported, dest_id);
    assert_eq!(dest.selected().id, dest_id);
    assert_eq!(dest.selected().kss, "/* existing */");
    assert_eq!(dest.resolved(1).unwrap().kss, "/* destination */");
    let copy = dest.resolved(imported).unwrap();
    assert_eq!(copy.kss, "/* source */");
    assert_eq!(copy.sources, Sources::default());
    assert_eq!(fs::read(source_root.join("profiles.json")).unwrap(), before);
}

#[test]
fn embedded_backgrounds_follow_style_links_detach_and_copies() {
    use kestrel_store::Backgrounds;

    let tmp = tempfile::tempdir().unwrap();
    let source = tmp.path().join("source");
    let mut store = Store::open(&source).unwrap();
    let initial = store.share(1).unwrap();
    let initial_wire = initial.encode().unwrap();
    assert!(!String::from_utf8_lossy(&initial_wire).contains("backgrounds"));
    assert!(
        SharedProfile::preview(&initial_wire)
            .unwrap()
            .backgrounds
            .is_empty()
    );

    let mut themed = initial.clone();
    themed.name = "Themed".into();
    themed.kss = "/* themed style */".into();
    themed.backgrounds = Backgrounds {
        fps: Some("89504e470d0a1a0a".into()),
        keystrokes: Some("89504e470d0a1a0a42".into()),
    };
    let id = store.add(None, themed.clone()).unwrap();
    let duplicate = store.duplicate(id, "Duplicate", None).unwrap();
    assert_eq!(
        store.resolved(duplicate).unwrap().backgrounds,
        themed.backgrounds
    );

    let links = Sources {
        style: Some(id),
        ..Default::default()
    };
    store.set_sources(1, links).unwrap();
    assert_eq!(store.selected().backgrounds, themed.backgrounds);
    store.detach_source(1, id).unwrap();
    assert_eq!(store.selected().backgrounds, themed.backgrounds);

    store.set_sources(1, links).unwrap();
    store.set_kss(1, "/* direct style edit */").unwrap();
    assert_eq!(store.selected().backgrounds, themed.backgrounds);
    assert!(store.selected().sources.style.is_none());

    store.set_sources(1, links).unwrap();
    store
        .save_presentation("/* editor style edit */", &[], 1, |_| Ok(()))
        .unwrap();
    assert_eq!(store.selected().backgrounds, themed.backgrounds);
    assert!(store.selected().sources.style.is_none());

    assert_eq!(
        Store::open(&source).unwrap().selected().backgrounds,
        themed.backgrounds
    );
}

#[test]
fn embedded_background_encoding_and_wire_limits_are_enforced() {
    use kestrel_store::BACKGROUND_LIMIT;

    let temp = tempfile::tempdir().unwrap();
    let mut store = Store::open(temp.path()).unwrap();
    let mut shared = store.share(1).unwrap();
    shared.name = "Invalid".into();
    for bad in ["", "a", "AB", "a_", "aé"] {
        shared.backgrounds.fps = Some(bad.into());
        assert!(shared.encode().is_err(), "{bad}");
        assert!(store.add(None, shared.clone()).is_err());
        let encoded = serde_json::to_vec(&shared).unwrap();
        assert!(SharedProfile::preview(&encoded).is_err(), "{bad}");
    }
    shared.backgrounds.fps = Some("ab".repeat(BACKGROUND_LIMIT + 1));
    assert!(matches!(shared.encode(), Err(Error::TooLarge)));
    shared.backgrounds.fps = Some("ab".repeat(BACKGROUND_LIMIT));
    shared.backgrounds.keystrokes = shared.backgrounds.fps.clone();
    assert!(shared.encode().is_ok());
    shared.kss = " ".repeat(256 << 10);
    assert!(matches!(shared.encode(), Err(Error::TooLarge)));
}
