use kestrel_store::{Error, References, Sources, Store};
use std::fs;

#[test]
fn switching_prepares_the_newly_inherited_state_and_preserves_other_references() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = Store::open(dir.path()).unwrap();
    assert!(store.is_new());
    let original = References {
        plugins: vec!["keystrokes".into(), "other".into(), "fps".into()],
        resources: vec!["icons".into()],
        shader: Some("plain".into()),
        shader_settings: None,
    };
    store.set_references(1, original.clone()).unwrap();
    let child = store.create("Child", "local").unwrap();
    let links = Sources {
        style: Some(1),
        references: Some(1),
        controls: Some(1),
    };
    store.set_sources(child, links).unwrap();
    let all = [("fps", true), ("keystrokes", true)];
    let prepared = store
        .save_presentation("new", &all, child, |p| Ok(p.clone()))
        .unwrap();
    assert!(!store.is_new());
    assert_eq!(prepared.kss, "new");
    assert_eq!(prepared.references, original);
    assert_eq!(prepared.sources, links);
    assert_eq!(&prepared, store.selected());
    assert_eq!(Store::open(dir.path()).unwrap().selected(), &prepared);

    store
        .save_presentation("new", &all, child, |_| Ok(()))
        .unwrap();
    assert_eq!(store.selected().sources, links);
    assert_eq!(store.profiles()[1].kss, "local");
    store
        .save_presentation("new", &[("fps", false)], 1, |_| Ok(()))
        .unwrap();
    assert_eq!(store.selected().references, original);
    let mut edited = original;
    edited.plugins.pop();
    store
        .save_presentation("latest", &[], child, |_| Ok(()))
        .unwrap();
    let reopened = Store::open(dir.path()).unwrap();
    assert_eq!(reopened.selected().references, edited);
    assert_eq!(reopened.selected().kss, "latest");
    assert_eq!(
        reopened.selected().sources,
        Sources {
            references: None,
            ..links
        }
    );
}

#[test]
fn a_failed_switch_neither_detaches_links_nor_publishes_partial_changes() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = Store::open(dir.path()).unwrap();
    let root = store.create("Root", "inherited").unwrap();
    store
        .set_sources(
            1,
            Sources {
                style: Some(root),
                ..Default::default()
            },
        )
        .unwrap();
    store.save().unwrap();
    let path = dir.path().join("profiles.json");
    let saved = fs::read(&path).unwrap();
    let before = store.selected().clone();
    let local = store.profiles().to_vec();
    let enable = [("fps", true)];
    for invalid in [
        [("fps", true), ("fps", false)],
        [("fps", true), ("../bad", false)],
    ] {
        assert!(
            store
                .save_presentation("edited", &invalid, root, |_| Ok(()))
                .is_err()
        );
    }
    assert!(
        store
            .save_presentation("edited", &enable, 999, |_| Ok(()))
            .is_err()
    );
    assert!(
        store
            .save_presentation("edited", &enable, root, |_| Err::<(), _>(Error::Invalid(
                "invalid KSS"
            )))
            .is_err()
    );
    assert_eq!(fs::read(&path).unwrap(), saved);
    assert_eq!(store.selected(), &before);
    assert_eq!(store.profiles(), local);

    let mut other = Store::open(dir.path()).unwrap();
    other.rename(root, "Elsewhere").unwrap();
    other.save().unwrap();
    assert!(matches!(
        store.save_presentation("edited", &enable, root, |_| Ok(())),
        Err(Error::Conflict)
    ));
    assert_eq!(store.selected(), &before);
    assert_eq!(store.profiles(), local);
    assert_eq!(
        Store::open(dir.path()).unwrap().profiles(),
        other.profiles()
    );
}
