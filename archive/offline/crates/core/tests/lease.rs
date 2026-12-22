// SPDX-License-Identifier: GPL-3.0-only
//! Display ownership and recovery using disposable profile roots only.
#![forbid(unsafe_code)]

use kestrel_core::profile::ProfileStore;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{self, Command};
use std::time::{SystemTime, UNIX_EPOCH};

const STYLE: &str = "/* local 🪶 */\r\n#fps { x: 37px; }\r\n";
const CHILD: &str = "KESTREL_TEST_LEASE_OWNER";
const INTERRUPTED: i32 = 71;

struct Fixture(PathBuf);

impl Fixture {
    fn new(case: &str) -> io::Result<Self> {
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
        let dir = target.join(format!("lease-{case}-{}-{stamp}", process::id()));
        fs::create_dir(&dir)?;
        let fixture = Self(dir);
        let mut store = ProfileStore::init(&fixture.0.join("profiles"))?;
        store.set_kss(STYLE)?;
        let child = store.create("Inherited", Some(store.selected()))?;
        store.select(child)?;
        Ok(fixture)
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        if !std::thread::panicking() {
            let parent = self.0.parent().unwrap().canonicalize().unwrap();
            let expected = parent.join(self.0.file_name().unwrap());
            assert_eq!(self.0.canonicalize().unwrap(), expected);
            fs::remove_dir_all(expected).unwrap();
        }
    }
}

#[test]
fn interrupted_owner_requires_explicit_recovery() -> io::Result<()> {
    if let Some(marker) = std::env::var_os(CHILD) {
        // Only the hidden child starts inside the parent's fresh fixture.
        let cwd = std::env::current_dir()?;
        assert!(marker.to_string_lossy().starts_with("lease-interrupt-"));
        assert_eq!(cwd.file_name(), Some(marker.as_os_str()));
        let lease = ProfileStore::begin_display(&cwd.join("profiles"))?;
        assert_eq!(lease.kss(), STYLE);
        // Release OS handles without finish(), unwinding or Rust destructors.
        process::exit(INTERRUPTED);
    }

    let fixture = Fixture::new("interrupt")?;
    let root = fixture.0.join("profiles");
    let manifest = root.join("manifest.json");
    let before = fs::read(&manifest)?;
    let mut stale = ProfileStore::open(&root)?;
    let mut child = Command::new(std::env::current_exe()?);
    child
        .args(["--exact", "interrupted_owner_requires_explicit_recovery"])
        .current_dir(&fixture.0)
        .env(CHILD, fixture.0.file_name().unwrap());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        child.creation_flags(CREATE_NO_WINDOW);
    }
    let result = child.output()?;
    assert_eq!(result.status.code(), Some(INTERRUPTED), "{result:?}");
    assert_eq!(fs::read(&manifest)?, before);

    // A failed attempt cannot consume the recovery requirement.
    for _ in 0..2 {
        assert!(ProfileStore::begin_display(&root).is_err());
    }
    assert!(stale.set_kss("#fps { x: 11px; }").is_err());
    assert_eq!(fs::read(&manifest)?, before);
    ProfileStore::recover_display(&root)?;
    let resumed = ProfileStore::begin_display(&root)?;
    assert_eq!(resumed.kss(), STYLE);
    resumed.finish()?;
    assert_eq!(ProfileStore::open(&root)?.selected_name(), "Inherited");
    assert_eq!(fs::read(&manifest)?, before);
    Ok(())
}

#[test]
fn live_owner_excludes_recovery_and_clean_finish_allows_restart() -> io::Result<()> {
    let fixture = Fixture::new("live")?;
    let root = fixture.0.join("profiles");
    let manifest = root.join("manifest.json");
    let before = fs::read(&manifest)?;
    let lease = ProfileStore::begin_display(&root)?;
    assert!(ProfileStore::begin_display(&root).is_err());
    assert!(ProfileStore::recover_display(&root).is_err());
    assert_eq!(lease.kss(), STYLE);
    lease.finish()?;
    ProfileStore::begin_display(&root)?.finish()?;
    assert_eq!(fs::read(&manifest)?, before);
    Ok(())
}
