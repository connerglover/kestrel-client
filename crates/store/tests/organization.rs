use kestrel_store::{Error, PersonalOptions, References, SharedProfile, Sources, Store};
use std::fs;

#[test]
fn create_and_duplicate_in_nested_folders_keep_independent_ids_and_settings() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = Store::open(dir.path()).unwrap();
    let (original, copy, nested) = store
        .save_changes(|draft| {
            let group = draft.create_folder(None, "PvP")?;
            let nested = draft.create_folder(Some(group), "Practice")?;
            let original = draft.create_in(Some(group), "Default", "local")?;
            draft.set_references(
                1,
                References {
                    plugins: vec!["unknown.widget".into(), "fps".into()],
                    resources: vec!["icons".into()],
                    shader: Some("minimal".into()),
                    shader_settings: None,
                },
            )?;
            draft.apply_options(
                1,
                &PersonalOptions {
                    keys: [("jump".into(), 22)].into(),
                    sensitivity: Some(0.38),
                    ..Default::default()
                },
            )?;
            draft.set_sources(
                original,
                Sources {
                    style: None,
                    controls: Some(1),
                    references: Some(1),
                },
            )?;
            let copy = draft.duplicate(original, "Default", Some(nested))?;
            assert_ne!(original, copy);
            assert_eq!(draft.selected().id, 1);
            draft.rename(nested, "Warmup")?;
            draft.move_folder(nested, None)?;
            draft.rename(original, "Competitive")?;
            draft.set_kss(original, "changed")?;
            draft.set_references(1, References::default())?;
            Ok((original, copy, nested))
        })
        .unwrap();

    let store = Store::open(dir.path()).unwrap();
    assert_eq!(store.selected().id, 1);
    assert!(
        store
            .resolved(original)
            .unwrap()
            .references
            .plugins
            .is_empty()
    );
    let copied = store.resolved(copy).unwrap();
    assert_eq!(copied.sources, Sources::default());
    assert_eq!(copied.kss, "local");
    assert_eq!(copied.folder, Some(nested));
    assert_eq!(copied.options.keys["jump"], 22);
    assert_eq!(copied.options.sensitivity, Some(0.38));
    assert_eq!(copied.references.plugins, ["unknown.widget", "fps"]);
    assert_eq!(copied.references.resources, ["icons"]);
    assert_eq!(copied.references.shader.as_deref(), Some("minimal"));
    let bytes = store.share(copy).unwrap().encode().unwrap();
    let mut wire: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    for key in [
        "account",
        "expert",
        "grants",
        "trusted_sources",
        "folder",
        "id",
        "sources",
    ] {
        assert!(wire.get(key).is_none());
        wire["references"][key] = true.into();
        assert!(SharedProfile::preview(&serde_json::to_vec(&wire).unwrap()).is_err());
        wire["references"].as_object_mut().unwrap().remove(key);
    }
}

#[test]
fn reviewed_detach_copies_only_direct_links_and_preserves_descendant_values() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = Store::open(dir.path()).unwrap();
    let base = store.create("Base", "inherited").unwrap();
    let source = store.create("Source", "hidden").unwrap();
    let child = store.create("Child", "child").unwrap();
    store
        .set_references(
            base,
            References {
                plugins: vec!["another.plugin".into()],
                ..Default::default()
            },
        )
        .unwrap();
    store
        .apply_options(
            1,
            &PersonalOptions {
                gui_scale: Some(2),
                ..Default::default()
            },
        )
        .unwrap();
    store
        .apply_options(
            base,
            &PersonalOptions {
                gui_scale: Some(3),
                ..Default::default()
            },
        )
        .unwrap();
    let from = |id| Sources {
        style: Some(id),
        controls: Some(id),
        references: Some(id),
    };
    store.set_sources(source, from(base)).unwrap();
    store
        .set_sources(
            1,
            Sources {
                controls: Some(base),
                ..from(source)
            },
        )
        .unwrap();
    store.set_sources(child, from(1)).unwrap();
    let before = store.share(child).unwrap();
    assert!(store.detach_source(child, source).is_err());
    assert!(store.remove_profile(source).is_err());
    store
        .save_changes(|draft| {
            draft.detach_source(1, source)?;
            assert!(!draft.selected().sources.links_to(source));
            assert_eq!(draft.selected().sources.controls, Some(base));
            draft.remove_profile(source)?;
            draft.set_kss(base, "updated")?;
            draft.set_references(base, References::default())?;
            Ok(())
        })
        .unwrap();
    let mut store = Store::open(dir.path()).unwrap();
    assert_eq!(store.selected().id, 1);
    assert_eq!(store.share(child).unwrap(), before);
    assert!(store.resolved(source).is_err());
    store.detach_source(child, 1).unwrap();
    store.set_sources(1, Sources::default()).unwrap();
    assert_eq!(store.selected().options.gui_scale, Some(2));
    assert_eq!(store.resolved(child).unwrap().options.gui_scale, Some(3));
}

#[test]
fn failed_organization_preserves_prior_edits_selection_ids_and_disk() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = Store::open(dir.path()).unwrap();
    let parent = store.create_folder(None, "Folder").unwrap();
    let child = store.create_folder(Some(parent), "Inner").unwrap();
    let second = store.create("Second", "").unwrap();
    let inherited = |id| Sources {
        references: Some(id),
        ..Default::default()
    };
    store.set_sources(second, inherited(1)).unwrap();
    store.save().unwrap();
    let path = dir.path().join("profiles.json");
    let bytes = fs::read(&path).unwrap();
    store.rename(1, "Pending").unwrap();
    let selected = store.selected().clone();
    let profiles = store.profiles().to_vec();
    let folders = store.folders().to_vec();

    for case in 0..5 {
        let result = store.save_changes(|draft| {
            draft.select(second)?;
            draft.duplicate(1, "Draft", None)?;
            draft.rename(child, "Revised")?;
            match case {
                0 => draft.move_folder(parent, Some(child)),
                1 => draft.set_sources(1, inherited(second)),
                2 => draft.rename(second, "PENDING"),
                3 => draft.remove_profile(second),
                _ => draft.remove_profile(1),
            }
        });
        assert!(matches!(result, Err(Error::Invalid(_))));
        assert_eq!(store.selected(), &selected);
        assert_eq!(store.profiles(), profiles);
        assert_eq!(store.folders(), folders);
        assert_eq!(fs::read(&path).unwrap(), bytes);
    }
    let id = store
        .save_changes(|draft| draft.create_in(Some(child), "Pending", ""))
        .unwrap();
    assert_eq!(id, second + 1);
    assert_eq!(Store::open(dir.path()).unwrap().selected(), &selected);
}

#[test]
fn a_concurrent_change_cannot_leave_a_deletion_or_switch_in_memory() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = Store::open(dir.path()).unwrap();
    let second = store.create("Other", "").unwrap();
    store.save().unwrap();
    let mut writer = Store::open(dir.path()).unwrap();
    writer
        .save_changes(|draft| draft.rename(second, "Renamed"))
        .unwrap();
    let result = store.save_changes(|draft| {
        draft.select(second)?;
        draft.remove_profile(1)
    });
    assert!(matches!(result, Err(Error::Conflict)));
    assert_eq!(store.selected().id, 1);
    assert_eq!(store.profiles().len(), 2);
    assert_eq!(store.resolved(second).unwrap().name, "Other");
    let reopened = Store::open(dir.path()).unwrap();
    assert_eq!(reopened.profiles(), writer.profiles());
    assert_eq!(reopened.selected(), writer.selected());
}

#[test]
fn unrecognized_category_fields_on_disk_are_never_silently_dropped() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = Store::open(dir.path()).unwrap();
    store.save().unwrap();
    let path = dir.path().join("profiles.json");
    let mut data: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    data["profiles"][0]["options"]["future_setting"] = 42.into();
    let future = serde_json::to_vec(&data).unwrap();
    fs::write(&path, &future).unwrap();

    assert!(matches!(
        store.save_changes(|draft| draft.duplicate(1, "Copy", None)),
        Err(Error::Conflict)
    ));
    assert!(matches!(Store::open(dir.path()), Err(Error::Invalid(_))));
    assert_eq!(store.profiles().len(), 1);
    assert_eq!(store.selected().id, 1);
    assert_eq!(fs::read(path).unwrap(), future);
}
