//! Faults at the public profile boundary, using only disposable local stores.
use kestrel_core::profile::ProfileStore;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

const FIRST: &str = "#fps { x: 12px; }";
const SECOND: &str = "#fps { x: 45px; }";

struct Fixture(PathBuf);

impl Fixture {
    fn new() -> io::Result<Self> {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let target = Path::new(env!("CARGO_MANIFEST_DIR"))
            .ancestors()
            .nth(2)
            .unwrap()
            .join("target");
        fs::create_dir_all(&target)?;
        let path = target.join(format!(
            "store-faults-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        // Acquire ownership only if this directory did not already exist.
        fs::create_dir(&path)?;
        Ok(Self(path))
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn reject_without_repair(root: &Path, bytes: &[u8]) -> io::Result<()> {
    let path = root.join("manifest.json");
    fs::write(&path, bytes)?;
    assert!(ProfileStore::open(root).is_err());
    assert!(fs::read(&path)? == bytes);
    assert!(ProfileStore::init(root).is_err());
    assert!(fs::read(&path)? == bytes);
    Ok(())
}

#[test]
fn damaged_or_future_store_never_resets_or_affects_its_neighbor() -> io::Result<()> {
    let fixture = Fixture::new()?;
    let root = fixture.0.join("broken");
    let neighbor = fixture.0.join("neighbor");
    ProfileStore::init(&neighbor)?.set_kss(SECOND)?;
    ProfileStore::init(&root)?.set_kss(FIRST)?;
    let good = fs::read_to_string(root.join("manifest.json"))?;
    let future = good.replacen(r#""schema":1"#, r#""schema":999"#, 1);
    assert_ne!(good, future);
    for bytes in [
        b"".as_slice(),
        b"\xff\x00",
        &good.as_bytes()[..good.len() / 2],
        future.as_bytes(),
    ] {
        reject_without_repair(&root, bytes)?;
        assert_eq!(ProfileStore::open(&neighbor)?.kss(), SECOND);
    }
    Ok(())
}

#[test]
fn size_limit_counts_even_valid_json_whitespace() -> io::Result<()> {
    let fixture = Fixture::new()?;
    let root = fixture.0.join("data");
    ProfileStore::init(&root)?.set_kss(FIRST)?;
    let path = root.join("manifest.json");
    let mut bytes = fs::read(&path)?;
    bytes.resize(4 * 1024 * 1024, b' ');
    fs::write(&path, &bytes)?;
    assert_eq!(ProfileStore::open(&root)?.kss(), FIRST);
    bytes.push(b' ');
    reject_without_repair(&root, &bytes)
}

#[test]
fn stale_edit_after_selection_change_cannot_cross_profiles() -> io::Result<()> {
    let fixture = Fixture::new()?;
    let root = fixture.0.join("data");
    let mut owner = ProfileStore::init(&root)?;
    let original = owner.selected();
    owner.set_kss(FIRST)?;
    let other = owner.create("Other", None)?;
    let mut stale = ProfileStore::open(&root)?;
    owner.select(other)?;
    owner.set_kss(SECOND)?;
    let committed = fs::read(root.join("manifest.json"))?;

    assert!(stale.set_kss("#fps { x: 66px; }").is_err());
    assert_eq!(stale.selected(), original);
    assert_eq!(stale.kss(), FIRST);
    assert_eq!(fs::read(root.join("manifest.json"))?, committed);
    let mut reopened = ProfileStore::open(&root)?;
    assert_eq!(reopened.selected(), other);
    assert_eq!(reopened.kss(), SECOND);
    reopened.select(original)?;
    assert_eq!(ProfileStore::open(&root)?.kss(), FIRST);
    Ok(())
}

#[test]
fn abandoned_newer_manifest_is_neither_promoted_nor_deleted() -> io::Result<()> {
    let fixture = Fixture::new()?;
    let root = fixture.0.join("data");
    let mut store = ProfileStore::init(&root)?;
    store.set_kss(FIRST)?;
    let manifest = root.join("manifest.json");
    let committed = fs::read(&manifest)?;
    store.set_kss(SECOND)?;
    let pending = root.join(".pending-12345-99");
    fs::copy(&manifest, &pending)?;
    let staged = fs::read(&pending)?;
    fs::write(&manifest, &committed)?;

    assert_eq!(ProfileStore::open(&root)?.kss(), FIRST);
    assert_eq!(fs::read(&manifest)?, committed);
    fs::remove_file(&manifest)?;
    assert!(ProfileStore::open(&root).is_err());
    assert!(ProfileStore::init(&root).is_err());
    assert!(!manifest.try_exists()?);
    assert_eq!(fs::read(&pending)?, staged);
    Ok(())
}
