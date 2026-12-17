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
