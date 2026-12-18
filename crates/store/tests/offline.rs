//! Local player choices and field of view in disposable data directories.
use kestrel_store::OfflineAccounts;
use std::{fs, path::Path};

const FILE: &str = "offline-accounts.json";

fn roster(accounts: &OfflineAccounts) -> Vec<(&str, Option<u8>)> {
    accounts
        .players()
        .iter()
        .map(|p| (p.name(), p.fov()))
        .collect()
}

fn selected(accounts: &OfflineAccounts) -> (&str, Option<u8>) {
    (accounts.selected().name(), accounts.selected().fov())
}

fn persisted(root: &Path, accounts: &OfflineAccounts, expected: (&str, Option<u8>)) {
    assert_eq!(selected(accounts), expected);
    let reopened = OfflineAccounts::open(root).unwrap();
    assert_eq!(selected(&reopened), expected);
    assert_eq!(roster(&reopened), roster(accounts));
}

#[test]
fn opening_and_rejecting_guest_changes_create_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let mut accounts = OfflineAccounts::open(root).unwrap();
    assert_eq!(fs::read_dir(root).unwrap().count(), 0);
    assert_eq!(roster(&accounts), [("Guest", None)]);
    assert!(accounts.add("gUeSt").is_err());
    assert!(accounts.remove("Guest").is_err());
    assert!(accounts.set_fov(Some(70)).is_err());
    assert!(accounts.set_fov(None).is_err());
    assert!(accounts.select("missing").is_err());
    assert!(accounts.remove("missing").is_err());
    persisted(root, &accounts, ("Guest", None));
    assert_eq!(fs::read_dir(root).unwrap().count(), 0);
}

#[test]
fn every_edit_persists_and_switching_keeps_each_players_fov() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let mut accounts = OfflineAccounts::open(root).unwrap();
    accounts.add("A").unwrap();
    persisted(root, &accounts, ("A", None));
    accounts.set_fov(Some(30)).unwrap();
    persisted(root, &accounts, ("A", Some(30)));
    accounts.add("Pilot_0123456789").unwrap();
    persisted(root, &accounts, ("Pilot_0123456789", None));
    accounts.set_fov(Some(100)).unwrap();
    persisted(root, &accounts, ("Pilot_0123456789", Some(100)));

    let mut accounts = OfflineAccounts::open(root).unwrap();
    accounts.select("a").unwrap();
    persisted(root, &accounts, ("A", Some(30)));
    accounts.set_fov(None).unwrap();
    persisted(root, &accounts, ("A", None));
    accounts.select("guest").unwrap();
    persisted(root, &accounts, ("Guest", None));
    accounts.select("PILOT_0123456789").unwrap();
    persisted(root, &accounts, ("Pilot_0123456789", Some(100)));
    accounts.remove("a").unwrap();
    assert_eq!(
        roster(&accounts),
        [("Guest", None), ("Pilot_0123456789", Some(100))]
    );
    persisted(root, &accounts, ("Pilot_0123456789", Some(100)));
    accounts.add("Other").unwrap();
    accounts.remove("OTHER").unwrap();
    persisted(root, &accounts, ("Guest", None));
    assert_eq!(
        roster(&accounts),
        [("Guest", None), ("Pilot_0123456789", Some(100))]
    );
}

#[test]
fn invalid_names_duplicates_and_out_of_range_fov_preserve_saved_state() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let mut accounts = OfflineAccounts::open(root).unwrap();
    accounts.add("Player_1").unwrap();
    accounts.set_fov(Some(85)).unwrap();
    let before = fs::read(root.join(FILE)).unwrap();
    for name in [
        "",
        " ",
        "A B",
        " A",
        "A ",
        "A-B",
        "A.B",
        "A/B",
        "A\\B",
        "A\0B",
        "Pïlot",
        "01234567890123456",
        "player_1",
        "Player_1",
        "GUEST",
    ] {
        assert!(accounts.add(name).is_err(), "{name:?}");
    }
    for fov in [0, 29, 101, 255] {
        assert!(accounts.set_fov(Some(fov)).is_err(), "{fov}");
    }
    assert!(accounts.remove("gUeSt").is_err());
    assert!(accounts.remove("missing").is_err());
    assert!(accounts.select("missing").is_err());
    assert_eq!(fs::read(root.join(FILE)).unwrap(), before);
    assert_eq!(roster(&accounts), [("Guest", None), ("Player_1", Some(85))]);
    persisted(root, &accounts, ("Player_1", Some(85)));
}

#[test]
fn guest_does_not_use_a_saved_slot_and_removal_frees_one() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let mut accounts = OfflineAccounts::open(root).unwrap();
    for id in 1..=32 {
        accounts.add(&format!("P{id}")).unwrap();
    }
    assert_eq!(accounts.players().len(), 33);
    let before = fs::read(root.join(FILE)).unwrap();
    assert!(accounts.add("P33").is_err());
    assert_eq!(fs::read(root.join(FILE)).unwrap(), before);
    persisted(root, &accounts, ("P32", None));
    accounts.remove("P1").unwrap();
    accounts.add("P33").unwrap();
    assert_eq!(accounts.players().len(), 33);
    persisted(root, &accounts, ("P33", None));
}

#[test]
fn stale_writers_cannot_publish_or_mutate_their_in_memory_copy() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let mut first = OfflineAccounts::open(root).unwrap();
    let mut fresh = OfflineAccounts::open(root).unwrap();
    first.add("Pilot").unwrap();
    assert!(fresh.add("Second").is_err());
    assert_eq!(roster(&fresh), [("Guest", None)]);
    assert_eq!(selected(&fresh), ("Guest", None));
    let mut stale = OfflineAccounts::open(root).unwrap();
    first.set_fov(Some(80)).unwrap();
    let before = fs::read(root.join(FILE)).unwrap();
    assert!(stale.add("Second").is_err());
    assert!(stale.set_fov(Some(90)).is_err());
    assert!(stale.select("Guest").is_err());
    assert!(stale.remove("Pilot").is_err());
    assert_eq!(selected(&stale), ("Pilot", None));
    assert_eq!(roster(&stale), [("Guest", None), ("Pilot", None)]);
    assert_eq!(fs::read(root.join(FILE)).unwrap(), before);
    persisted(root, &first, ("Pilot", Some(80)));
}

#[test]
fn opening_a_valid_file_preserves_its_bytes_and_creates_no_lock() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let file = root.join(FILE);
    let saved = r#"{
        "schema": 1,
        "selected": "Pilot",
        "players": [{"name":"Pilot"},{"name":"Other","fov":null}]
    }"#;
    fs::write(&file, saved).unwrap();
    let accounts = OfflineAccounts::open(root).unwrap();
    assert_eq!(selected(&accounts), ("Pilot", None));
    assert_eq!(accounts.players().len(), 3);
    assert_eq!(accounts.players()[0].name(), "Guest");
    assert!(accounts.players().iter().all(|p| p.fov().is_none()));
    assert_eq!(fs::read_to_string(file).unwrap(), saved);
    assert_eq!(fs::read_dir(root).unwrap().count(), 1);
}

#[test]
fn malformed_or_inconsistent_files_are_never_reset_on_open() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let file = root.join(FILE);
    for invalid in [
        "",
        "{",
        r#"{"schema":2,"selected":"Guest","players":[]}"#,
        r#"{"schema":1,"selected":"Missing","players":[]}"#,
        r#"{"schema":1,"selected":"Guest","players":[{"name":"guest"}]}"#,
        r#"{"schema":1,"selected":"Guest","players":[{"name":"P"},{"name":"p"}]}"#,
        r#"{"schema":1,"selected":"Guest","players":[{"name":"bad.name"}]}"#,
        r#"{"schema":1,"selected":"Guest","players":[{"name":"P","fov":101}]}"#,
        r#"{"schema":1,"selected":"Guest","players":[{"name":"P","token":"fixture"}]}"#,
        r#"{"schema":1,"selected":"Guest","players":[["P",70]]}"#,
    ] {
        fs::write(&file, invalid).unwrap();
        assert!(OfflineAccounts::open(root).is_err(), "{invalid}");
        assert_eq!(fs::read_to_string(&file).unwrap(), invalid);
    }
    assert_eq!(fs::read_dir(root).unwrap().count(), 1);
}

#[cfg(windows)]
#[test]
fn failed_atomic_replacement_keeps_the_prior_player_and_allows_retry() {
    use std::os::windows::fs::OpenOptionsExt;
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let file = root.join(FILE);
    let mut accounts = OfflineAccounts::open(root).unwrap();
    accounts.add("Pilot").unwrap();
    accounts.set_fov(Some(90)).unwrap();
    let before = fs::read(&file).unwrap();
    // Allow reading and writing but hold the destination against replacement.
    let reader = fs::OpenOptions::new()
        .read(true)
        .share_mode(3)
        .open(&file)
        .unwrap();
    assert!(accounts.remove("Pilot").is_err());
    assert_eq!(fs::read(&file).unwrap(), before);
    persisted(root, &accounts, ("Pilot", Some(90)));
    drop(reader);
    accounts.remove("Pilot").unwrap();
    persisted(root, &accounts, ("Guest", None));
}
