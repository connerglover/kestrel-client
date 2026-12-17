use kestrel_store::{
    Error, PersonalOptions, ProfileParts, References, SharedProfile, Sources, Store,
};
use std::fs;

#[test]
fn scoped_exchange_copies_the_reviewed_content_without_changing_existing_profiles() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = Store::open(dir.path()).unwrap();
    let parent = store.create("Original", "/* local */").unwrap();
    store
        .set_references(
            parent,
            References {
                plugins: vec!["fps".into()],
                resources: vec!["local".into()],
                shader: Some("plain".into()),
                shader_settings: None,
            },
        )
        .unwrap();
    store
        .apply_options(
            parent,
            &PersonalOptions {
                sensitivity: Some(0.7),
                keys: [("left".into(), 21), ("jump".into(), 42)].into(),
                ..Default::default()
            },
        )
        .unwrap();
    store
        .set_sources(
            1,
            Sources {
                style: Some(parent),
                controls: Some(parent),
                references: Some(parent),
            },
        )
        .unwrap();
    let original = store.selected().clone();
    let mut source = store.share(1).unwrap();
    source.kss = "/* personal comment */".into();
    source.references = References {
        plugins: vec!["keystrokes".into()],
        resources: vec!["bright".into()],
        shader: Some("sharp".into()),
        shader_settings: None,
    };
    source.options.fov_degrees = Some(100.);
    source.options.keys = [("jump".into(), 33)].into();
    let parts = ProfileParts {
        bindings: true,
        resources: true,
        ..Default::default()
    };
    let file = dir.path().join("share.json");
    let outgoing = source.subset("Public", parts).unwrap();
    fs::write(&file, outgoing.encode().unwrap()).unwrap();
    let incoming = SharedProfile::preview_file(&file).unwrap();
    assert_eq!(incoming.name, "Public");
    assert!(incoming.kss.is_empty());
    assert_eq!(incoming.options.fov_degrees, None);
    assert_eq!(incoming.options.sensitivity, None);
    assert!(incoming.references.plugins.is_empty());
    assert_eq!(incoming.references.shader, None);
    let copy = store
        .preview_copy(1, "Reviewed", &incoming, parts, |kss| {
            assert_eq!(kss, original.kss);
            Ok(())
        })
        .unwrap();
    assert!(store.is_new());
    assert_eq!(store.profiles().len(), 2);
    assert_eq!(store.selected(), &original);
    assert_eq!(copy.options.sensitivity, Some(0.7));
    assert_eq!(copy.options.keys["left"], 21);
    assert_eq!(copy.options.keys["jump"], 33);
    assert_eq!(copy.references.resources, ["bright"]);
    assert_eq!(copy.references.plugins, original.references.plugins);
    assert_eq!(copy.references.shader, original.references.shader);
    fs::write(&file, source.encode().unwrap()).unwrap();
    let id = store.add(None, copy.clone()).unwrap();
    store.save().unwrap();
    let reopened = Store::open(dir.path()).unwrap();
    assert_eq!(reopened.selected(), &original);
    assert_eq!(reopened.resolved(id).unwrap().sources, Sources::default());
    assert_eq!(reopened.share(id).unwrap(), copy);
}

#[test]
fn selected_style_must_pass_validation_before_copy_and_file_reads_are_limited() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(dir.path()).unwrap();
    let mut source = store.share(1).unwrap();
    source.kss = "invalid".into();
    let parts = ProfileParts {
        style: true,
        ..Default::default()
    };
    assert!(
        store
            .preview_copy(1, "Copy", &source, parts, |kss| {
                assert_eq!(kss, "invalid");
                Err(Error::Invalid("Unsupported stylesheet."))
            })
            .is_err()
    );
    assert!(source.subset("Empty", ProfileParts::default()).is_err());
    assert_eq!(store.profiles().len(), 1);
    assert!(store.is_new());
    let path = dir.path().join("oversized.json");
    fs::File::create(&path)
        .unwrap()
        .set_len(512 * 1024 + 1)
        .unwrap();
    assert!(matches!(
        SharedProfile::preview_file(path),
        Err(Error::TooLarge)
    ));
}

#[cfg(windows)]
#[test]
fn preview_requires_an_ordinary_file_path() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(dir.path()).unwrap();
    let share = store.share(1).unwrap();
    let ordinary = dir.path().join("ordinary.json");
    fs::write(&ordinary, share.encode().unwrap()).unwrap();
    assert_eq!(SharedProfile::preview_file(&ordinary).unwrap(), share);

    let stream = dir.path().join("ordinary.json:profile.json");
    assert!(matches!(
        SharedProfile::preview_file(stream),
        Err(Error::Invalid(
            "Select an ordinary local directory or file."
        ))
    ));
}

#[test]
fn an_oversized_wire_encoding_cannot_be_previewed_as_shareable() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = Store::open(dir.path()).unwrap();
    let escaped_kss = format!("/*{}*/", "\\".repeat(256 * 1024 - 4));
    store.set_kss(1, &escaped_kss).unwrap();
    let share = store.share(1).unwrap();
    assert!(matches!(share.encode(), Err(Error::TooLarge)));

    let parts = ProfileParts {
        style: true,
        ..Default::default()
    };
    assert!(matches!(
        share.subset("Public", parts),
        Err(Error::TooLarge)
    ));

    let controls_only = ProfileParts {
        preferences: true,
        ..Default::default()
    };
    let small = share.subset("Public", controls_only).unwrap();
    assert_eq!(
        SharedProfile::preview(&small.encode().unwrap()).unwrap(),
        small
    );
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
fn embedded_backgrounds_follow_style_links_detach_copies_and_backup() {
    use kestrel_store::{Backgrounds, ProfileBackup};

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
    let style = ProfileParts {
        style: true,
        ..Default::default()
    };
    let public_style = themed.subset("Snapshot", style).unwrap();
    let wire = public_style.encode().unwrap();
    assert_eq!(
        SharedProfile::preview(&wire).unwrap().backgrounds,
        themed.backgrounds
    );
    assert!(
        themed
            .subset(
                "References",
                ProfileParts {
                    plugins: true,
                    ..Default::default()
                }
            )
            .unwrap()
            .backgrounds
            .is_empty()
    );

    let copied = store
        .preview_copy(1, "Copy", &public_style, style, |_| Ok(()))
        .unwrap();
    assert_eq!(copied.backgrounds, themed.backgrounds);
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

    let path = tmp.path().join("backup");
    ProfileBackup::from_store(&source, |_| Ok(()))
        .unwrap()
        .write_new(&path)
        .unwrap();
    let target = tmp.path().join("restored");
    fs::create_dir(&target).unwrap();
    ProfileBackup::read(&path, |_| Ok(()))
        .unwrap()
        .recover(&target)
        .unwrap();
    assert_eq!(
        Store::open(&target).unwrap().selected().backgrounds,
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
