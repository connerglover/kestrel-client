use kestrel_store::{
    Error, PersonalOptions, References, SharedProfile, Sources, Store, preview_options,
};
use std::{fs, io::Write};

#[test]
fn selected_files_are_bounded_and_never_overwritten() {
    use kestrel_store::{check_new_file, read_selected_file, write_new_file};
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("fixture.kplugin");
    check_new_file(&file).unwrap();
    assert!(!file.exists());
    assert!(check_new_file(dir.path()).is_err());
    assert!(check_new_file(&dir.path().join("missing/file")).is_err());
    assert!(check_new_file(&dir.path().join("../file")).is_err());
    write_new_file(&file, b"first").unwrap();
    assert!(check_new_file(&file).is_err());
    assert!(write_new_file(&file, b"second").is_err());
    assert_eq!(read_selected_file(&file, 5).unwrap(), b"first");
    assert!(matches!(read_selected_file(&file, 4), Err(Error::TooLarge)));
    assert!(read_selected_file(dir.path(), 5).is_err());
    assert!(write_new_file(&dir.path().join("x/../y"), b"invalid").is_err());
    #[cfg(windows)]
    for name in ["a:b", "nul.pkg", "Lpt1.data", "conout$", "name."] {
        assert!(matches!(
            check_new_file(&dir.path().join(name)),
            Err(Error::Invalid(_))
        ));
        assert!(matches!(
            read_selected_file(&dir.path().join(name), 4),
            Err(Error::Invalid(_))
        ));
    }
    assert_eq!(dir.path().read_dir().unwrap().count(), 1);
}

#[test]
fn portable_move_preserves_selection_and_edits() {
    let d = tempfile::tempdir().unwrap();
    let first = d.path().join("portable");
    let mut store = Store::open(&first).unwrap();
    assert!(!first.exists());
    assert_eq!(store.selected().id, 1);
    let p = store.create("PvP", "/* β */").unwrap();
    store.select(p).unwrap();
    store.set_kss(1, "/* untouched */").unwrap();
    store.save().unwrap();
    assert!(store.select(999).is_err());
    assert_eq!(store.selected().id, p);
    let second = d.path().join("moved");
    fs::rename(&first, &second).unwrap();
    let mut reopened = Store::open(second).unwrap();
    assert_eq!(reopened.selected(), store.selected());
    reopened.select(1).unwrap();
    assert_eq!(reopened.selected().kss, "/* untouched */");
    assert!(reopened.create("DEFAULT", "").is_err());
}

#[test]
fn explicit_links_update_and_local_edits_detach_without_cycles() {
    let d = tempfile::tempdir().unwrap();
    let mut s = Store::open(d.path()).unwrap();
    let parent = s.create("shared", "initial").unwrap();
    let child = s.create("variant", "local").unwrap();
    let link = |id| Sources {
        style: Some(id),
        ..Default::default()
    };
    s.set_sources(parent, link(1)).unwrap();
    s.set_sources(child, link(parent)).unwrap();
    s.select(child).unwrap();
    assert!(s.set_sources(1, link(child)).is_err());
    assert!(s.set_sources(1, link(990)).is_err());
    s.set_kss(1, "linked").unwrap();
    assert_eq!(s.selected().kss, "linked");
    let copy = s.duplicate(child, "detached", None).unwrap();
    s.set_kss(child, "custom").unwrap();
    s.set_kss(1, "new").unwrap();
    assert_eq!(s.selected().kss, "custom");
    s.select(copy).unwrap();
    assert_eq!(s.selected().kss, "linked");
    s.save().unwrap();
    assert_eq!(Store::open(d.path()).unwrap().selected(), s.selected());
}

#[test]
fn arbitrarily_deep_logical_paths_have_no_filesystem_counterpart() {
    let d = tempfile::tempdir().unwrap();
    let mut s = Store::open(d.path()).unwrap();
    let root = s.create_folder(None, "top").unwrap();
    let mut last = root;
    for _ in 0..1024 {
        last = s.create_folder(Some(last), "nested").unwrap();
    }
    assert!(s.create_folder(None, "..").is_err());
    assert!(s.create_folder(None, "C:\\data").is_err());
    assert!(s.move_folder(root, Some(last)).is_err());
    assert!(s.move_folder(root, Some(123456)).is_err());
    s.move_profile(1, Some(last)).unwrap();
    let other = s.create("Default", "").unwrap();
    assert!(s.move_profile(other, Some(last)).is_err());
    s.save().unwrap();
    assert!(!d.path().join("top").exists());
    assert_eq!(Store::open(d.path()).unwrap().selected().folder, Some(last));
}

#[test]
fn stale_and_locked_writers_cannot_clobber_changes() {
    let d = tempfile::tempdir().unwrap();
    let mut first = Store::open(d.path()).unwrap();
    let mut stale = Store::open(d.path()).unwrap();
    first.save().unwrap();
    assert!(matches!(stale.save(), Err(Error::Conflict)));
    let lock = fs::File::options()
        .read(true)
        .write(true)
        .open(d.path().join("profiles.lock"))
        .unwrap();
    lock.lock().unwrap();
    first.set_kss(1, "a").unwrap();
    assert!(matches!(first.save(), Err(Error::Conflict)));
    drop(lock);
    let mut competing = Store::open(d.path()).unwrap();
    first.save().unwrap();
    competing.set_kss(1, "b").unwrap();
    assert!(matches!(competing.save(), Err(Error::Conflict)));
    fs::write(d.path().join(".tmp-uncommitted"), b"truncated").unwrap();
    assert_eq!(Store::open(d.path()).unwrap().selected().kss, "a");
}

#[test]
fn unsupported_corrupt_and_oversized_files_are_never_reset() {
    let d = tempfile::tempdir().unwrap();
    let file = d.path().join("profiles.json");
    let future = br#"{"schema":1000,"some":"future data"}"#;
    fs::write(&file, future).unwrap();
    assert!(matches!(
        Store::open(d.path()),
        Err(Error::UnsupportedSchema)
    ));
    assert_eq!(fs::read(&file).unwrap(), future);
    fs::write(&file, b"bad").unwrap();
    assert!(Store::open(d.path()).is_err());
    assert_eq!(fs::read(&file).unwrap(), b"bad");
    fs::File::create(&file)
        .unwrap()
        .set_len(4 * 1024 * 1024 + 1)
        .unwrap();
    assert!(matches!(Store::open(d.path()), Err(Error::TooLarge)));
}

#[test]
fn over_budget_publication_preserves_last_commit() {
    let d = tempfile::tempdir().unwrap();
    let mut s = Store::open(d.path()).unwrap();
    s.save().unwrap();
    let max = "k".repeat(256 * 1024);
    assert!(matches!(
        s.set_kss(1, &format!("{max}!")),
        Err(Error::TooLarge)
    ));
    for i in 0..16 {
        s.create(&i.to_string(), &max).unwrap();
    }
    assert!(matches!(s.save(), Err(Error::TooLarge)));
    assert_eq!(Store::open(d.path()).unwrap().profiles().len(), 1);
}

#[test]
fn exchange_has_no_local_links_credentials_or_grants() {
    let d = tempfile::tempdir().unwrap();
    let mut s = Store::open(d.path()).unwrap();
    s.set_references(
        1,
        References {
            plugins: vec!["org.example.fps".into()],
            ..Default::default()
        },
    )
    .unwrap();
    let id = s.create("shared", "/*custom*/").unwrap();
    s.set_sources(
        id,
        Sources {
            references: Some(1),
            ..Default::default()
        },
    )
    .unwrap();
    let data = s.share(id).unwrap().encode().unwrap();
    let mut preview = SharedProfile::preview(&data).unwrap();
    assert_eq!(preview.references.plugins, ["org.example.fps"]);
    let mut wire: serde_json::Value = serde_json::from_slice(&data).unwrap();
    for key in [
        "folder",
        "sources",
        "id",
        "instance",
        "credentials",
        "token",
        "expert",
        "grants",
        "repositories",
        "modules",
    ] {
        assert!(wire.get(key).is_none());
        wire[key] = true.into();
        assert!(SharedProfile::preview(&serde_json::to_vec(&wire).unwrap()).is_err());
        wire.as_object_mut().unwrap().remove(key);
    }
    wire["options"]["expert"] = true.into();
    assert!(SharedProfile::preview(&serde_json::to_vec(&wire).unwrap()).is_err());
    preview.name = "Imported".into();
    preview.references.plugins.push("../package".into());
    assert!(s.add(None, preview.clone()).is_err());
    preview.references.plugins.clear();
    let added = s.add(None, preview).unwrap();
    assert_eq!(s.selected().id, 1);
    s.select(added).unwrap();
    assert!(s.selected().references.plugins.is_empty());
    assert_eq!(s.selected().sources, Sources::default());
}

#[test]
fn explicit_migration_is_selective_and_source_is_untouched() {
    let d = tempfile::tempdir().unwrap();
    let source = d.path().join("options.txt");
    let fixture = "\u{feff}fov:0.5\r\nmouseSensitivity:0.625\ninvertYMouse:true\nguiScale:2\nkey_key.forward:17\nkey_key.attack:-100\nlastServer:hidden.invalid\ntoken:secret\nresourcePacks:[\"private\"]\nkey_key.arbitrary:sensitive\n";
    fs::write(&source, fixture).unwrap();
    let root = d.path().join("portable");
    let mut s = Store::open(&root).unwrap();
    let mut p = preview_options(&source).unwrap();
    assert_eq!(p.skipped, 4);
    assert_eq!(p.options.fov_degrees, Some(90.));
    assert_eq!(p.options.keys["attack"], -100);
    assert_eq!(s.selected().options, PersonalOptions::default());
    assert!(!root.exists());
    p.options.sensitivity = None;
    s.apply_options(1, &p.options).unwrap();
    s.save().unwrap();
    assert_eq!(fs::read_to_string(&source).unwrap(), fixture);
    let exported = fs::read_to_string(root.join("profiles.json")).unwrap();
    for secret in ["hidden.invalid", "secret", "private", "sensitive", "0.625"] {
        assert!(!exported.contains(secret));
    }
    assert_eq!(Store::open(root).unwrap().selected().options, p.options);
}

#[test]
fn unsupported_files_and_malformed_options_fail_closed() {
    let d = tempfile::tempdir().unwrap();
    let file = d.path().join("options.txt");
    let other = d.path().join("anything.txt");
    fs::write(&other, "fov:0").unwrap();
    assert!(preview_options(&other).is_err());
    for src in [
        "fov:110",
        "fov:NaN",
        "fov:0\nfov:0",
        "mouseSensitivity:inf",
        "key_key.forward:900",
        "guiScale:-1",
        "invertYMouse:1",
    ] {
        fs::write(&file, src).unwrap();
        assert!(preview_options(&file).is_err(), "{src}");
    }
    let mut f = fs::File::create(&file).unwrap();
    f.write_all(&[0xff]).unwrap();
    assert!(preview_options(&file).is_err());
    f.set_len(256 * 1024 + 1).unwrap();
    assert!(matches!(preview_options(&file), Err(Error::TooLarge)));
}

#[test]
fn removal_preserves_selection_and_dependents() {
    let d = tempfile::tempdir().unwrap();
    let mut store = Store::open(d.path()).unwrap();
    let f = store.create_folder(None, "Folder").unwrap();
    let linked = store.create("Other", "").unwrap();
    store.rename(f, "Group").unwrap();
    store.rename(1, "Personal").unwrap();
    assert_eq!(store.selected().name, "Personal");
    assert!(store.rename(linked, "PERSONAL").is_err());
    store.move_profile(linked, Some(f)).unwrap();
    store
        .set_sources(
            1,
            Sources {
                style: Some(linked),
                ..Default::default()
            },
        )
        .unwrap();
    assert!(store.remove_profile(1).is_err());
    assert!(store.remove_profile(linked).is_err());
    assert!(store.remove_empty_folder(f).is_err());
    store.set_sources(1, Sources::default()).unwrap();
    store.remove_profile(linked).unwrap();
    store.remove_empty_folder(f).unwrap();
    store.save().unwrap();
    let mut reopened = Store::open(d.path()).unwrap();
    assert_eq!(reopened.profiles().len(), 1);
    assert!(reopened.folders().is_empty());
    assert_ne!(reopened.create("Other", "").unwrap(), linked);
}

#[test]
fn ambiguous_binding_in_local_or_shared_data_is_rejected() {
    let d = tempfile::tempdir().unwrap();
    let mut s = Store::open(d.path()).unwrap();
    s.save().unwrap();
    let path = d.path().join("profiles.json");
    let corrupt =
        |json: String| json.replace(r#""keys":{}"#, r#""keys":{"jump":34,"ju\u006dp":22}"#);
    let shared = String::from_utf8(s.share(1).unwrap().encode().unwrap()).unwrap();
    assert!(SharedProfile::preview(corrupt(shared).as_bytes()).is_err());
    let local = corrupt(fs::read_to_string(&path).unwrap());
    fs::write(&path, &local).unwrap();
    assert!(Store::open(d.path()).is_err());
    assert_eq!(fs::read_to_string(&path).unwrap(), local);
}

#[test]
fn corrupt_local_references_cannot_enter_resolution() {
    let d = tempfile::tempdir().unwrap();
    let mut store = Store::open(d.path()).unwrap();
    store.save().unwrap();
    let path = d.path().join("profiles.json");
    let mut json: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    for id in [1, 999] {
        json["profiles"][0]["sources"]["controls"] = id.into();
        fs::write(&path, serde_json::to_vec(&json).unwrap()).unwrap();
        assert!(matches!(Store::open(d.path()), Err(Error::Invalid(_))));
    }
}

#[test]
fn an_invalid_reopen_preserves_the_last_good_selection_and_can_be_retried() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("profiles.json");
    let mut store = Store::open(dir.path()).unwrap();
    let other = store.create("Other", "/* valid */").unwrap();
    store.select(other).unwrap();
    store.save().unwrap();
    let saved = fs::read(&path).unwrap();
    let staged = "/* local pending edit */";
    store.set_kss(other, staged).unwrap();

    fs::write(&path, b"{").unwrap();
    assert!(matches!(Store::open(dir.path()), Err(Error::Invalid(_))));
    assert!(matches!(
        store.save_changes(|draft| draft.select(1)),
        Err(Error::Conflict)
    ));
    assert_eq!(store.selected().id, other);
    assert_eq!(store.selected().kss, staged);
    assert_eq!(fs::read(&path).unwrap(), b"{");

    fs::write(&path, saved).unwrap();
    store.save().unwrap();
    let reopened = Store::open(dir.path()).unwrap();
    assert_eq!(reopened.selected(), store.selected());
    assert_eq!(reopened.selected().kss, staged);
}

#[cfg(windows)]
#[test]
fn a_blocked_atomic_replace_preserves_the_commit_and_the_draft_can_retry() {
    use std::os::windows::fs::OpenOptionsExt;
    const SHARE_READ_WRITE: u32 = 0x0000_0003;

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("profiles.json");
    let mut store = Store::open(dir.path()).unwrap();
    store.set_kss(1, "/* last commit */").unwrap();
    store.save().unwrap();
    let saved = fs::read(&path).unwrap();

    let reader = fs::OpenOptions::new()
        .read(true)
        .share_mode(SHARE_READ_WRITE)
        .open(&path)
        .unwrap();
    let create_and_switch = |draft: &mut kestrel_store::ProfileDraft| {
        let next = draft.create("New", "/* new style */")?;
        draft.select(next)?;
        Ok(next)
    };
    assert!(matches!(
        store.save_changes(create_and_switch),
        Err(Error::Io(_))
    ));
    assert_eq!(store.selected().id, 1);
    assert_eq!(store.profiles().len(), 1);
    assert_eq!(
        Store::open(dir.path()).unwrap().selected().kss,
        "/* last commit */"
    );
    assert_eq!(fs::read(&path).unwrap(), saved);
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 2);

    drop(reader);
    assert_eq!(store.save_changes(create_and_switch).unwrap(), 2);
    let reopened = Store::open(dir.path()).unwrap();
    assert_eq!(reopened.selected().id, 2);
    assert_eq!(reopened.selected().kss, "/* new style */");
}
