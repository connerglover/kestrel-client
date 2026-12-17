use kestrel_store::{
    Error, ProfileBackup, ProfileParts, References, ShaderSettings, SharedProfile, Sources, Store,
};
use serde_json::json;

fn settings() -> ShaderSettings {
    ShaderSettings {
        sha256: "af34".repeat(16),
        preset: "balanced".into(),
        overrides: [
            ("grading".into(), json!(true)),
            ("exposure".into(), json!(-0.25)),
            ("level".into(), json!(2)),
        ]
        .into(),
    }
}

#[test]
fn inherited_choices_follow_the_owner_and_independent_copies_survive_recovery() {
    let root = tempfile::tempdir().unwrap();
    let mut store = Store::open(root.path()).unwrap();
    let (child, copy) = store
        .save_changes(|draft| {
            let child = draft.create("Child", "")?;
            draft.set_references(
                1,
                References {
                    plugins: vec!["fps".into()],
                    resources: vec!["bright".into()],
                    ..Default::default()
                },
            )?;
            draft.set_sources(
                child,
                Sources {
                    references: Some(1),
                    ..Default::default()
                },
            )?;
            draft.select(child)?;
            draft.set_shader(1, Some(("local", settings())))?;
            assert_eq!(
                draft.selected().references.shader_settings,
                Some(settings())
            );
            assert!(draft.set_shader(child, None).is_err());
            assert!(
                draft
                    .set_shader(child, Some(("daylight", settings())))
                    .is_err()
            );
            let copy = draft.duplicate(child, "Independent", None)?;
            draft.set_shader(1, None)?;
            assert!(draft.selected().references.shader_settings.is_none());
            assert!(draft.selected().references.shader.is_none());
            Ok((child, copy))
        })
        .unwrap();
    let file = root.path().join("looks.kbackup");
    ProfileBackup::from_store(root.path(), |_| Ok(()))
        .unwrap()
        .write_new(&file)
        .unwrap();
    let recovered = tempfile::tempdir().unwrap();
    ProfileBackup::read(&file, |_| Ok(()))
        .unwrap()
        .recover(recovered.path())
        .unwrap();
    let restored = Store::open_existing(recovered.path()).unwrap();
    assert_eq!(restored.selected().id, child);
    assert_eq!(restored.selected().sources.references, Some(1));
    assert_eq!(restored.selected().references.plugins, ["fps"]);
    assert_eq!(restored.selected().references.resources, ["bright"]);
    assert!(restored.selected().references.shader_settings.is_none());
    let independent = restored.resolved(copy).unwrap();
    assert_eq!(independent.sources.references, None);
    assert_eq!(independent.references.shader.as_deref(), Some("local"));
    assert_eq!(independent.references.shader_settings, Some(settings()));
}

#[test]
fn selective_exchange_never_mixes_a_preset_with_another_pack() {
    let root = tempfile::tempdir().unwrap();
    let mut store = Store::open(root.path()).unwrap();
    store.set_shader(1, Some(("daylight", settings()))).unwrap();
    let shader = ProfileParts {
        shader: true,
        ..Default::default()
    };
    let style = ProfileParts {
        style: true,
        ..Default::default()
    };
    let original = store.share(1).unwrap();
    let mut incoming = original.clone();
    incoming.references.shader = Some("local".into());
    incoming.references.shader_settings.as_mut().unwrap().sha256 = "0".repeat(64);
    incoming.references.plugins.push("private".into());
    let bytes = incoming.subset("Public", style).unwrap().encode().unwrap();
    assert!(
        !std::str::from_utf8(&bytes)
            .unwrap()
            .contains("shader_settings")
    );
    let redacted = SharedProfile::preview(&bytes).unwrap();
    let bytes = incoming.subset("Public", shader).unwrap().encode().unwrap();
    let selected = SharedProfile::preview(&bytes).unwrap();
    assert!(selected.references.plugins.is_empty());
    let preview = |profile: &SharedProfile, parts| {
        store
            .preview_copy(1, "Copy", profile, parts, |_| Ok(()))
            .unwrap()
            .references
    };
    assert_eq!(preview(&selected, shader), selected.references);
    assert_eq!(preview(&selected, style), original.references);
    assert_eq!(preview(&redacted, shader), References::default());
    let mut legacy = redacted;
    legacy.references.shader = Some("old.pack".into());
    let legacy = SharedProfile::preview(&legacy.encode().unwrap()).unwrap();
    assert_eq!(preview(&legacy, shader), legacy.references);
    assert_eq!(store.share(1).unwrap(), original);
}

#[test]
fn malformed_and_duplicate_shader_overrides_are_rejected_at_data_boundaries() {
    let mut store = Store::recovery().unwrap();
    store.set_shader(1, Some(("local", settings()))).unwrap();
    let good = store.share(1).unwrap();
    let text = String::from_utf8(good.encode().unwrap()).unwrap();
    let repeated = text.replace(r#""grading":true"#, r#""grading":true,"grading":false"#);
    assert_ne!(repeated, text);
    assert!(SharedProfile::preview(repeated.as_bytes()).is_err());
    let wire = serde_json::to_value(&good).unwrap();
    let reject = |v| assert!(SharedProfile::preview(&serde_json::to_vec(&v).unwrap()).is_err());
    for kind in [json!(null), json!("unsupported")] {
        let mut edited = wire.clone();
        edited["references"]["shader"] = kind;
        reject(edited);
    }
    for (field, value) in [
        ("sha256", json!("A".repeat(64))),
        ("sha256", json!("f".repeat(63))),
        ("preset", json!("../path")),
        ("preset", json!("a".repeat(49))),
        ("url", json!("remote")),
        ("overrides", json!({"_bad":true})),
        ("overrides", json!({"id":"private"})),
        ("overrides", json!({"id":{}})),
        ("overrides", json!({"id":null})),
        ("overrides", json!({"id":[1]})),
        ("overrides", json!({"id":-1_000_000_001})),
        ("overrides", json!({"id":1_000_000_001})),
    ] {
        let mut edited = wire.clone();
        edited["references"]["shader_settings"][field] = value;
        reject(edited);
    }
    let mut boundary = settings();
    boundary.overrides = (0..128)
        .map(|i| (format!("control_{i}"), json!(i)))
        .collect();
    store
        .set_shader(1, Some(("daylight", boundary.clone())))
        .unwrap();
    let saved = store.selected().clone();
    boundary.overrides.insert("extra".into(), json!(true));
    assert!(store.set_shader(1, Some(("local", boundary))).is_err());
    assert!(store.set_shader(1, Some(("old.pack", settings()))).is_err());
    assert_eq!(store.selected(), &saved);
}

#[test]
fn stale_or_failed_shader_edits_do_not_replace_the_confirmed_snapshot() {
    let root = tempfile::tempdir().unwrap();
    let mut store = Store::open(root.path()).unwrap();
    store
        .save_changes(|draft| draft.set_shader(1, Some(("daylight", settings()))))
        .unwrap();
    let mut stale = Store::open_existing(root.path()).unwrap();
    let before = stale.selected().clone();
    let rejected: kestrel_store::Result<()> = stale.save_changes(|draft| {
        draft.set_shader(1, None)?;
        Err(Error::Invalid("Rejected trial"))
    });
    assert!(rejected.is_err());
    assert_eq!(stale.selected(), &before);
    store
        .save_changes(|draft| draft.set_shader(1, Some(("local", settings()))))
        .unwrap();
    assert!(matches!(
        stale.save_changes(|draft| draft.set_shader(1, None)),
        Err(Error::Conflict)
    ));
    assert_eq!(stale.selected(), &before);
    assert_eq!(
        Store::open_existing(root.path()).unwrap().selected(),
        store.selected()
    );
}
