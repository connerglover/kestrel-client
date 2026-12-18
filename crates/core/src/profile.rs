//! Local preferences only. Profile identity never grants account or game access.
use std::collections::HashSet;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};

use serde::de::{SeqAccess, Visitor};
use serde::{Deserialize, Deserializer, Serialize};

use crate::{kss, named::Named, storage};

const LEGACY_SCHEMA: u32 = 1;
const DISPLAY_SCHEMA: u32 = 2;
const MAX_PROFILES: usize = 4096;
const MAX_SHEET_BYTES: usize = kss::MAX_BYTES;
const MAX_STORE_BYTES: usize = 4 * 1024 * 1024;
const DEFAULT_KSS: &str = "\
#fps { x: 16px; y: 16px; font-size: 18px; padding: 8px; color: #FFFFFF; background: #1C222CEE; border-radius: 6px; opacity: 1; }\n\
#keys { x: 16px; y: 72px; font-size: 14px; padding: 6px; color: #FFFFFF; background: #1C222CEE; }\n";

/// Which of the two built-in displays may start for a local profile.
/// Style inheritance and imports never carry these preferences.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DisplaySet {
    pub fps: bool,
    pub keys: bool,
}

impl Default for DisplaySet {
    fn default() -> Self {
        Self {
            fps: true,
            keys: true,
        }
    }
}

// Only a missing field in a legacy profile means "use defaults", never null.
fn read_displays<'de, D: Deserializer<'de>>(de: D) -> Result<Option<DisplaySet>, D::Error> {
    Ok(Some(Named::deserialize(de)?.0))
}

fn read_profiles<'de, D: Deserializer<'de>>(de: D) -> Result<Vec<Profile>, D::Error> {
    struct Profiles;
    impl<'de> Visitor<'de> for Profiles {
        type Value = Vec<Profile>;

        fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str("a profile list")
        }

        fn visit_seq<S: SeqAccess<'de>>(self, mut seq: S) -> Result<Vec<Profile>, S::Error> {
            let mut profiles = Vec::new();
            while let Some(Named(profile)) = seq.next_element()? {
                if profiles.len() == MAX_PROFILES {
                    return Err(serde::de::Error::custom("too many profiles"));
                }
                profiles.push(profile);
            }
            Ok(profiles)
        }
    }
    de.deserialize_seq(Profiles)
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Profile {
    id: u64,
    name: String,
    parent: Option<u64>,
    // An absent override follows the parent, including future edits.
    kss: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "read_displays"
    )]
    displays: Option<DisplaySet>,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    schema: u32,
    revision: u64,
    selected_profile: u64,
    #[serde(deserialize_with = "read_profiles")]
    profiles: Vec<Profile>,
}

fn invalid(message: &'static str) -> io::Error {
    io::Error::new(ErrorKind::InvalidData, message)
}

fn storage_error(error: io::Error) -> io::Error {
    io::Error::new(error.kind(), "profile storage unavailable or changed")
}

// Pin a relative root to the current directory for subsequent commits.
// Preserve the caller's components so storage sees traversal, namespace
// prefixes and ambiguous Windows names before any path normalization.
fn pinned_root(root: &Path) -> io::Result<PathBuf> {
    if root.is_absolute() {
        return Ok(root.to_owned());
    }
    if root.file_name().is_none()
        || root.components().any(|part| {
            !matches!(
                part,
                std::path::Component::Normal(_) | std::path::Component::CurDir
            )
        })
    {
        return Err(invalid("invalid profile directory"));
    }
    Ok(std::env::current_dir().map_err(storage_error)?.join(root))
}

pub(crate) fn check_name(name: &str) -> io::Result<()> {
    if matches!(name, "" | "." | "..")
        || name.trim() != name
        || name.chars().count() > 64
        || name.chars().any(|c| {
            c.is_control()
                || matches!(c, '/' | '\\' | '\u{061c}' | '\u{200b}'..='\u{200f}'
                    | '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}' | '\u{feff}')
        })
    {
        return Err(invalid("invalid profile display name"));
    }
    Ok(())
}

impl Manifest {
    fn advance_revision(&mut self) -> io::Result<()> {
        self.revision = self
            .revision
            .checked_add(1)
            .ok_or_else(|| invalid("profile revision exhausted"))?;
        Ok(())
    }

    fn decode(committed: &[u8]) -> io::Result<Self> {
        if committed.len() > MAX_STORE_BYTES {
            return Err(invalid("profile manifest too large"));
        }
        let Named(manifest): Named<Self> =
            serde_json::from_slice(committed).map_err(|_| invalid("malformed profile manifest"))?;
        manifest.validate()?;
        Ok(manifest)
    }

    fn index(&self, id: u64) -> io::Result<usize> {
        self.profiles
            .binary_search_by_key(&id, |p| p.id)
            .map_err(|_| invalid("profile does not exist"))
    }

    fn validate(&self) -> io::Result<()> {
        if !matches!(self.schema, LEGACY_SCHEMA | DISPLAY_SCHEMA)
            || self.revision == 0
            || self.profiles.len() > MAX_PROFILES
        {
            return Err(invalid("unsupported or invalid profile manifest"));
        }
        // Establish the complete ID order before looking up any parent.
        let mut previous = 0;
        let mut names = HashSet::new();
        for profile in &self.profiles {
            if profile.displays.is_some() != (self.schema == DISPLAY_SCHEMA) {
                return Err(invalid("display choices do not match profile schema"));
            }
            if profile.id <= previous {
                return Err(invalid("invalid profile ID order"));
            }
            previous = profile.id;
            check_name(&profile.name)?;
            if !names.insert(profile.name.to_lowercase()) {
                return Err(invalid("profile name already in use"));
            }
            if let Some(sheet) = &profile.kss {
                if sheet.len() > MAX_SHEET_BYTES {
                    return Err(invalid("profile stylesheet too large"));
                }
                kss::parse(sheet).map_err(|_| invalid("invalid profile stylesheet"))?;
            }
        }
        self.index(self.selected_profile)?;
        self.validate_parents()
    }

    // A parent can be newer than its child. Mark each node with the first
    // walk that reaches it. Meeting that same walk means a cycle, while
    // meeting an earlier walk means the remaining path is already valid.
    // Check even overridden profiles so removing an override stays safe.
    fn validate_parents(&self) -> io::Result<()> {
        let mut visited = vec![None; self.profiles.len()];
        for start in 0..self.profiles.len() {
            let mut index = start;
            loop {
                match visited[index] {
                    Some(walk) if walk == start => return Err(invalid("profile parent cycle")),
                    Some(_) => break,
                    None => visited[index] = Some(start),
                }
                let Some(parent) = self.profiles[index].parent else {
                    break;
                };
                index = self
                    .index(parent)
                    .map_err(|_| invalid("invalid profile parent"))?;
            }
        }
        Ok(())
    }

    fn sheet(&self, mut index: usize) -> &str {
        loop {
            let profile = &self.profiles[index];
            if let Some(sheet) = &profile.kss {
                return sheet;
            }
            let Some(parent) = profile.parent else {
                return DEFAULT_KSS;
            };
            index = self.index(parent).expect("validated profile parent");
        }
    }
}

/// Mutations publish only after a successful compare-and-replace. Reopen
/// after a write failure to inspect which revision is actually on disk.
pub struct ProfileStore {
    root: PathBuf,
    manifest: Manifest,
    committed: Vec<u8>,
}

/// An immutable, one-use import. No lock is held while the owner reviews it.
pub struct StyleImport {
    root: PathBuf,
    expected: Vec<u8>,
    next: Vec<u8>,
    file: PathBuf,
    input: Vec<u8>,
    preview: String,
    id: u64,
}

impl StyleImport {
    pub fn preview(&self) -> &str {
        &self.preview
    }

    pub fn commit(self) -> io::Result<u64> {
        storage::save_checked(&self.root, Some(&self.expected), &self.next, || {
            if storage::exchange(&self.file)? != self.input {
                return Err(invalid("style source changed"));
            }
            Ok(())
        })
        .map_err(|e| {
            io::Error::new(
                e.kind(),
                "profile or style unavailable or changed, review again",
            )
        })?;
        Ok(self.id)
    }
}

/// Exclusive lease for the enabled built-in offline display workers. Dropping
/// this value without finishing leaves the installation in recovery mode.
#[must_use = "finish only after successful shutdown of all enabled workers"]
pub struct DisplayLease {
    guard: storage::DisplayLock,
    sheet: String,
    displays: DisplaySet,
}

impl DisplayLease {
    pub fn kss(&self) -> &str {
        &self.sheet
    }

    /// The selection frozen with the style under the same writer lock.
    pub fn displays(&self) -> DisplaySet {
        self.displays
    }

    /// The supervisor must first confirm orderly worker termination.
    pub fn finish(self) -> io::Result<()> {
        self.guard.finish().map_err(storage_error)
    }
}

impl ProfileStore {
    pub fn init(root: &Path) -> io::Result<Self> {
        let manifest = Manifest {
            schema: LEGACY_SCHEMA,
            revision: 1,
            selected_profile: 1,
            profiles: vec![Profile {
                id: 1,
                name: "Default".into(),
                parent: None,
                kss: Some(DEFAULT_KSS.into()),
                displays: None,
            }],
        };
        Self::persist(root, manifest, None)
    }

    pub fn open(root: &Path) -> io::Result<Self> {
        let root = pinned_root(root)?;
        let committed = storage::load(&root).map_err(storage_error)?;
        let manifest = Manifest::decode(&committed)?;
        Ok(Self {
            root,
            manifest,
            committed,
        })
    }

    /// Validate the snapshot under the writer lock, then mark the probe
    /// unclean before the supervisor can start either display worker.
    pub fn begin_display(root: &Path) -> io::Result<DisplayLease> {
        let (guard, (sheet, displays)) =
            storage::DisplayLock::begin(&pinned_root(root)?, |bytes| {
                let manifest = Manifest::decode(bytes)?;
                let index = manifest.index(manifest.selected_profile)?;
                let displays = manifest.profiles[index].displays.unwrap_or_default();
                Ok((manifest.sheet(index).to_owned(), displays))
            })
            .map_err(storage_error)?;
        Ok(DisplayLease {
            guard,
            sheet,
            displays,
        })
    }

    /// Explicit recovery only. No worker startup, profile parsing or grants.
    pub fn recover_display(root: &Path) -> io::Result<()> {
        storage::DisplayLock::recover(&pinned_root(root)?).map_err(storage_error)
    }

    /// Recover an interrupted display with both workers disabled for every
    /// existing profile. The dirty marker stays in place until the validated
    /// choices have been published under the same exclusive lock.
    pub fn recover_disabled(root: &Path) -> io::Result<()> {
        storage::DisplayLock::recover_with(&pinned_root(root)?, |bytes| {
            let mut manifest = Manifest::decode(bytes)?;
            let disabled = Some(DisplaySet {
                fps: false,
                keys: false,
            });
            if manifest.profiles.iter().all(|p| p.displays == disabled) {
                // The prior attempt may have committed the manifest but
                // failed to clear the marker. Preserve its exact bytes.
                return Ok(bytes.to_vec());
            }
            manifest.advance_revision()?;
            manifest.schema = DISPLAY_SCHEMA;
            for profile in &mut manifest.profiles {
                profile.displays = disabled;
            }
            Self::encode(&manifest)
        })
        .map_err(storage_error)
    }

    fn persist(root: &Path, manifest: Manifest, previous: Option<&[u8]>) -> io::Result<Self> {
        let root = pinned_root(root)?;
        let committed = Self::encode(&manifest)?;
        storage::save(&root, previous, &committed).map_err(storage_error)?;
        Ok(Self {
            root,
            manifest,
            committed,
        })
    }

    fn encode(manifest: &Manifest) -> io::Result<Vec<u8>> {
        manifest.validate()?;
        let bytes =
            serde_json::to_vec(manifest).map_err(|_| invalid("cannot encode profile manifest"))?;
        if bytes.len() > MAX_STORE_BYTES {
            return Err(invalid("profile manifest too large"));
        }
        Ok(bytes)
    }

    fn commit(&mut self, mut next: Manifest) -> io::Result<()> {
        next.advance_revision()?;
        *self = Self::persist(&self.root, next, Some(&self.committed))?;
        Ok(())
    }

    fn append(
        &mut self,
        name: &str,
        parent: Option<u64>,
        kss: Option<String>,
        displays: DisplaySet,
    ) -> io::Result<u64> {
        let (next, id) = self.with_profile(name, parent, kss, displays)?;
        self.commit(next)?;
        Ok(id)
    }

    fn with_profile(
        &self,
        name: &str,
        parent: Option<u64>,
        kss: Option<String>,
        displays: DisplaySet,
    ) -> io::Result<(Manifest, u64)> {
        check_name(name)?;
        let mut next = self.manifest.clone();
        let id = next
            .profiles
            .last()
            .and_then(|p| p.id.checked_add(1))
            .ok_or_else(|| invalid("profile IDs exhausted"))?;
        next.profiles.push(Profile {
            id,
            name: name.into(),
            parent,
            kss,
            displays: (next.schema == DISPLAY_SCHEMA).then_some(displays),
        });
        Ok((next, id))
    }

    /// Creation and duplication leave the current selection unchanged.
    pub fn create(&mut self, name: &str, parent: Option<u64>) -> io::Result<u64> {
        self.append(name, parent, None, DisplaySet::default())
    }

    /// Move one profile and its descendants. An inherited style follows
    /// the new parent or becomes a local snapshot on detach. Explicit
    /// overrides and display choices always stay with their profile.
    pub fn reparent(&mut self, id: u64, parent: Option<u64>) -> io::Result<()> {
        let index = self.manifest.index(id)?;
        if self.manifest.profiles[index].parent == parent {
            return self.revalidate();
        }
        let mut next = self.manifest.clone();
        let profile = &mut next.profiles[index];
        if parent.is_none() && profile.kss.is_none() {
            profile.kss = Some(self.manifest.sheet(index).to_owned());
        }
        profile.parent = parent;
        self.commit(next)
    }

    /// Change the display name only. The commit validates name uniqueness
    /// after replacement so a profile can change its own capitalization.
    pub fn rename(&mut self, id: u64, name: &str) -> io::Result<()> {
        let index = self.manifest.index(id)?;
        check_name(name)?;
        let mut next = self.manifest.clone();
        name.clone_into(&mut next.profiles[index].name);
        self.commit(next)
    }

    /// Store a local stylesheet verbatim in a detached, unselected profile.
    /// For shared styles use [Self::import_preview] after validating the envelope.
    pub fn import_style(&mut self, name: &str, source: &str) -> io::Result<u64> {
        if source.len() > MAX_SHEET_BYTES {
            return Err(invalid("profile stylesheet too large"));
        }
        self.append(name, None, Some(source.to_owned()), DisplaySet::default())
    }

    /// Import one or both canonical display rules without inheriting local data.
    /// An omitted display uses the built-in style even if profile 1 was edited.
    pub fn import_preview(&mut self, name: &str, source: &str) -> io::Result<u64> {
        self.import_style(name, &Self::complete_preview(source)?)
    }

    /// Freeze the selected rules, new profile, source bytes and destination
    /// revision together. Reopening a changed file requires a new review.
    pub fn review_style(
        self,
        name: &str,
        file: &Path,
        selection: crate::share::Selection,
    ) -> io::Result<StyleImport> {
        let file = pinned_root(file)?;
        let input = storage::exchange(&file)
            .map_err(|e| io::Error::new(e.kind(), "style file unavailable"))?;
        let preview = crate::share::preview_selected(&input, selection)?;
        let complete = Self::complete_preview(&preview)?;
        let (mut next, id) =
            self.with_profile(name, None, Some(complete), DisplaySet::default())?;
        next.advance_revision()?;
        Ok(StyleImport {
            next: Self::encode(&next)?,
            expected: self.committed,
            root: self.root,
            file,
            input,
            preview,
            id,
        })
    }

    fn complete_preview(source: &str) -> io::Result<String> {
        let bad = || invalid("invalid style preview");
        if source.len() > crate::share::MAX_BYTES {
            return Err(bad());
        }
        // Every canonical rule declares all fields, so applying the defaults
        // underneath it changes only the missing display.
        let preview = kss::resolve([DEFAULT_KSS, "", "", "", source]).map_err(|_| bad())?;
        let complete = preview.portable();
        if complete != source
            && !["fps", "keys"]
                .into_iter()
                .any(|id| preview.portable_for(id).as_deref() == Some(source))
        {
            return Err(bad());
        }
        Ok(complete)
    }

    /// Snapshot the effective stylesheet and display choices without a parent link.
    pub fn duplicate(&mut self, id: u64, name: &str) -> io::Result<u64> {
        let index = self.manifest.index(id)?;
        let snapshot = self.manifest.sheet(index).to_owned();
        let displays = self.manifest.profiles[index].displays.unwrap_or_default();
        self.append(name, None, Some(snapshot), displays)
    }

    pub fn select(&mut self, id: u64) -> io::Result<()> {
        self.manifest.index(id)?;
        let mut next = self.manifest.clone();
        next.selected_profile = id;
        self.commit(next)
    }

    pub fn displays(&self) -> DisplaySet {
        self.manifest.profiles[self.selected_index()]
            .displays
            .unwrap_or_default()
    }

    /// Change only this profile. The first nondefault choice permanently
    /// upgrades this store so older readers cannot start disabled workers.
    pub fn set_displays(&mut self, displays: DisplaySet) -> io::Result<()> {
        if self.displays() == displays {
            return self.revalidate();
        }
        let mut next = self.manifest.clone();
        if next.schema == LEGACY_SCHEMA {
            next.schema = DISPLAY_SCHEMA;
            for profile in &mut next.profiles {
                profile.displays = Some(DisplaySet::default());
            }
        }
        next.profiles[self.selected_index()].displays = Some(displays);
        self.commit(next)
    }

    // Even an unchanged preference must reject a stale writer or active lease.
    fn revalidate(&self) -> io::Result<()> {
        storage::save(&self.root, Some(&self.committed), &self.committed).map_err(storage_error)
    }

    /// Save a full local override only when the effective source changes.
    pub fn set_kss(&mut self, source: &str) -> io::Result<()> {
        if source.len() > MAX_SHEET_BYTES {
            return Err(invalid("profile stylesheet too large"));
        }
        if source == self.kss() {
            return self.revalidate();
        }
        let mut next = self.manifest.clone();
        let index = next.index(self.selected())?;
        next.profiles[index].kss = Some(source.to_owned());
        self.commit(next)
    }

    /// Remove this child's override so it follows future parent edits.
    pub fn inherit_style(&mut self) -> io::Result<()> {
        let index = self.selected_index();
        if self.manifest.profiles[index].parent.is_none() {
            return Err(invalid("selected profile has no parent"));
        }
        let mut next = self.manifest.clone();
        next.profiles[index].kss = None;
        self.commit(next)
    }

    fn selected_index(&self) -> usize {
        self.manifest
            .index(self.selected())
            .expect("validated selection")
    }

    pub fn kss(&self) -> &str {
        self.manifest.sheet(self.selected_index())
    }

    pub fn selected_name(&self) -> &str {
        &self.manifest.profiles[self.selected_index()].name
    }

    pub fn selected(&self) -> u64 {
        self.manifest.selected_profile
    }

    pub fn list(&self) -> Vec<(u64, String, Option<u64>)> {
        self.manifest
            .profiles
            .iter()
            .map(|p| (p.id, p.name.clone(), p.parent))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::sync::atomic::{AtomicU64, Ordering};

    // Create a private parent first. The storage contract requires that the
    // store root itself does not exist during initialization.
    struct Fixture(PathBuf);

    impl Fixture {
        fn new() -> Self {
            static NEXT: AtomicU64 = AtomicU64::new(0);
            let parent = Path::new(env!("CARGO_MANIFEST_DIR"))
                .ancestors()
                .nth(2)
                .unwrap()
                .join("target/profile-tests");
            fs::create_dir_all(&parent).unwrap();
            let path = parent.join(format!(
                "{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir(&path).unwrap();
            Self(path)
        }

        fn root(&self) -> PathBuf {
            self.0.join("data")
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    const FIRST: &str = "#fps { x: 10px; }";
    const SECOND: &str = "#fps { x: 22px; }\n";

    const OFF: DisplaySet = DisplaySet {
        fps: false,
        keys: false,
    };
    const FPS_ONLY: DisplaySet = DisplaySet {
        fps: true,
        keys: false,
    };

    #[test]
    fn first_nondefault_display_choice_upgrades_all_rows_in_one_commit() -> io::Result<()> {
        let dir = Fixture::new();
        let root = dir.root();
        let mut store = ProfileStore::init(&root)?;
        let active = store.create("Child", Some(1))?;
        store.select(active)?;
        let old = store.committed.clone();
        assert_eq!(
            store.displays(),
            DisplaySet {
                fps: true,
                keys: true
            }
        );
        store.set_displays(DisplaySet::default())?;
        assert_eq!(storage::load(&root)?, old);
        let legacy: serde_json::Value = serde_json::from_slice(&old)?;
        assert_eq!(legacy["schema"], 1);
        assert!(legacy["profiles"][1].get("displays").is_none());

        let revision = store.manifest.revision;
        store.set_displays(OFF)?;
        let mut opened = ProfileStore::open(&root)?;
        assert_eq!(opened.manifest.schema, 2);
        assert_eq!(opened.manifest.revision, revision + 1);
        assert_eq!(opened.selected(), active);
        assert_eq!(opened.displays(), OFF);
        assert_eq!(
            opened.manifest.profiles[0].displays,
            Some(DisplaySet::default())
        );
        opened.set_displays(DisplaySet::default())?;
        assert_eq!(ProfileStore::open(&root)?.manifest.schema, 2);
        Ok(())
    }

    #[test]
    fn child_displays_are_local_and_duplicates_copy_the_named_source() -> io::Result<()> {
        let dir = Fixture::new();
        let root = dir.root();
        let mut store = ProfileStore::init(&root)?;
        store.set_kss(FIRST)?;
        store.set_displays(FPS_ONLY)?;
        let child = store.create("Child", Some(1))?;
        store.select(child)?;
        assert_eq!(store.displays(), DisplaySet::default());
        store.set_displays(OFF)?;
        store.set_kss(SECOND)?;
        store.inherit_style()?;
        assert_eq!(store.kss(), FIRST);
        assert_eq!(store.displays(), OFF);
        let snapshot = store.duplicate(1, "Parent copy")?;
        let imported = store.import_style("Import", SECOND)?;
        assert_eq!(store.selected(), child);
        store.select(1)?;
        store.set_displays(OFF)?;
        store.set_kss(SECOND)?;
        store.select(child)?;
        assert_eq!(store.displays(), OFF);
        assert_eq!(store.kss(), SECOND);
        store.select(imported)?;
        assert_eq!(store.displays(), DisplaySet::default());
        store.select(snapshot)?;
        let reopened = ProfileStore::open(&root)?;
        assert_eq!(reopened.displays(), FPS_ONLY);
        assert_eq!(reopened.kss(), FIRST);
        Ok(())
    }

    #[test]
    fn display_lease_freezes_choices_and_checks_even_unchanged_writes() -> io::Result<()> {
        let dir = Fixture::new();
        let root = dir.root();
        let mut store = ProfileStore::init(&root)?;
        let mut stale = ProfileStore::open(&root)?;
        store.set_displays(FPS_ONLY)?;
        assert!(stale.set_displays(DisplaySet::default()).is_err());
        assert!(stale.set_displays(OFF).is_err());
        let saved = store.committed.clone();
        let lease = ProfileStore::begin_display(&root)?;
        assert_eq!(lease.displays(), FPS_ONLY);
        assert!(store.set_displays(OFF).is_err());
        assert!(store.set_displays(FPS_ONLY).is_err());
        lease.finish()?;
        store.set_displays(FPS_ONLY)?;
        assert_eq!(storage::load(&root)?, saved);
        Ok(())
    }

    #[test]
    fn rename_preserves_selection_and_live_inheritance_across_restart() -> io::Result<()> {
        let dir = Fixture::new();
        let root = dir.root();
        let mut store = ProfileStore::init(&root)?;
        store.set_kss(FIRST)?;
        let child = store.create("Practice", Some(1))?;
        store.select(child)?;
        let before = store.manifest.revision;
        store.rename(1, "Shared 🪶")?;
        assert_eq!(store.selected(), child);
        assert_eq!(store.selected_name(), "Practice");
        store.rename(child, "PRACTICE")?;
        assert_eq!(store.manifest.revision, before + 2);
        assert_eq!(store.selected_name(), "PRACTICE");

        let mut reopened = ProfileStore::open(&root)?;
        assert_eq!(reopened.selected(), child);
        assert_eq!(reopened.kss(), FIRST);
        assert_eq!(
            reopened.list(),
            vec![
                (1, "Shared 🪶".into(), None),
                (child, "PRACTICE".into(), Some(1))
            ]
        );
        reopened.select(1)?;
        reopened.set_kss(SECOND)?;
        reopened.select(child)?;
        assert_eq!(reopened.kss(), SECOND);
        Ok(())
    }

    #[test]
    fn rejected_or_stale_rename_does_not_publish_any_changes() -> io::Result<()> {
        let dir = Fixture::new();
        let root = dir.root();
        let mut store = ProfileStore::init(&root)?;
        let child = store.create("Élan", Some(1))?;
        let before = store.committed.clone();
        for name in ["", " leading", "bad/path", "a\u{202e}b", "Élan", "éLAN"] {
            assert!(store.rename(1, name).is_err());
        }
        assert!(store.rename(child, &"x".repeat(65)).is_err());
        assert!(store.rename(99, "Unknown").is_err());
        assert_eq!(store.selected_name(), "Default");
        assert_eq!(store.committed, before);
        assert_eq!(storage::load(&root)?, before);

        let mut newer = ProfileStore::open(&root)?;
        newer.select(child)?;
        newer.set_kss(SECOND)?;
        assert!(store.rename(child, "Stale").is_err());
        assert_eq!(store.committed, before);
        assert_eq!(storage::load(&root)?, newer.committed);
        let reopened = ProfileStore::open(&root)?;
        assert_eq!(reopened.selected_name(), "Élan");
        assert_eq!(reopened.kss(), SECOND);
        Ok(())
    }

    #[test]
    fn lease_freezes_validated_style_and_requires_orderly_finish() -> io::Result<()> {
        let dir = Fixture::new();
        let root = dir.root();
        let mut store = ProfileStore::init(&root)?;
        store.set_kss(SECOND)?;
        let child = store.create("Child", Some(1))?;
        store.select(child)?;
        let lease = ProfileStore::begin_display(&root)?;
        assert_eq!(lease.kss(), SECOND);
        assert!(ProfileStore::begin_display(&root).is_err());
        assert!(ProfileStore::open(&root).is_err());
        assert!(store.set_kss(FIRST).is_err());
        assert_eq!(
            ProfileStore::recover_display(&root).unwrap_err().kind(),
            ErrorKind::WouldBlock
        );
        lease.finish()?;
        assert_eq!(storage::load(&root)?, store.committed);
        assert!(ProfileStore::recover_display(&root).is_err());
        ProfileStore::begin_display(&root)?.finish()
    }

    #[test]
    fn disabled_recovery_updates_all_profiles_in_one_revision() -> io::Result<()> {
        for legacy in [true, false] {
            let dir = Fixture::new();
            let root = dir.root();
            let mut store = ProfileStore::init(&root)?;
            store.set_kss(FIRST)?;
            store.import_style("Independent", SECOND)?;
            let child = store.create("Child", Some(1))?;
            if !legacy {
                store.set_displays(FPS_ONLY)?;
            }
            store.select(child)?;
            if !legacy {
                // The selected child is already off, but its siblings are not.
                store.set_displays(OFF)?;
            }
            let revision = store.manifest.revision;
            let lease = ProfileStore::begin_display(&root)?;
            assert!(ProfileStore::recover_disabled(&root).is_err());
            drop(lease);
            ProfileStore::recover_disabled(&root)?;
            let recovered = ProfileStore::open(&root)?;
            assert_eq!(recovered.manifest.schema, DISPLAY_SCHEMA);
            assert_eq!(recovered.manifest.revision, revision + 1);
            assert_eq!(recovered.selected(), child);
            assert_eq!(recovered.list(), store.list());
            for (old, new) in store
                .manifest
                .profiles
                .iter()
                .zip(&recovered.manifest.profiles)
            {
                assert_eq!(new.kss, old.kss);
                assert_eq!(new.displays, Some(OFF));
            }
            assert!(store.set_displays(DisplaySet::default()).is_err());
            assert!(ProfileStore::recover_disabled(&root).is_err());
            assert_eq!(storage::load(&root)?, recovered.committed);
        }
        Ok(())
    }

    #[test]
    fn disabled_recovery_keeps_invalid_or_exhausted_stores_dirty() -> io::Result<()> {
        let dir = Fixture::new();
        let root = dir.root();
        let mut store = ProfileStore::init(&root)?;
        let path = root.join("manifest.json");
        let safety = root.join("safety");
        drop(ProfileStore::begin_display(&root)?);
        let dirty = fs::read(&safety)?;
        store.manifest.revision = u64::MAX;
        let exhausted = serde_json::to_vec(&store.manifest)?;
        for bytes in [b"broken".as_slice(), exhausted.as_slice()] {
            fs::write(&path, bytes)?;
            assert!(ProfileStore::recover_disabled(&root).is_err());
            assert_eq!(fs::read(&path)?, bytes);
            assert_eq!(fs::read(&safety)?, dirty);
        }

        // Simulate a completed manifest write followed by an interrupted
        // safety transition. A retry needs no revision, even at u64::MAX.
        store.manifest.schema = DISPLAY_SCHEMA;
        store.manifest.profiles[0].displays = Some(OFF);
        let already_disabled = serde_json::to_vec_pretty(&store.manifest)?;
        fs::write(&path, &already_disabled)?;
        ProfileStore::recover_disabled(&root)?;
        assert_eq!(storage::load(&root)?, already_disabled);
        assert_eq!(ProfileStore::open(&root)?.displays(), OFF);
        Ok(())
    }

    #[test]
    fn abandoned_display_needs_explicit_profile_independent_recovery() -> io::Result<()> {
        let dir = Fixture::new();
        let root = dir.root();
        let store = ProfileStore::init(&root)?;
        drop(ProfileStore::begin_display(&root)?);
        assert!(ProfileStore::open(&root).is_err());
        assert!(ProfileStore::begin_display(&root).is_err());
        assert!(ProfileStore::init(&root).is_err());
        let path = root.join("manifest.json");
        assert_eq!(fs::read(&path)?, store.committed);
        fs::write(&path, b"broken")?;
        ProfileStore::recover_display(&root)?;
        assert_eq!(storage::load(&root)?, b"broken");
        assert!(ProfileStore::open(&root).is_err());
        Ok(())
    }

    #[test]
    fn invalid_kss_fails_before_publishing_the_dirty_marker() -> io::Result<()> {
        let dir = Fixture::new();
        let root = dir.root();
        let mut store = ProfileStore::init(&root)?;
        store.manifest.profiles[0].kss = Some("SECRET {".into());
        let bad = serde_json::to_vec(&store.manifest)?;
        storage::save(&root, Some(&store.committed), &bad)?;
        let Err(error) = ProfileStore::begin_display(&root) else {
            panic!("accepted invalid KSS");
        };
        assert!(!format!("{error:?}").contains("SECRET"));
        assert_eq!(storage::load(&root)?, bad);
        assert!(ProfileStore::recover_display(&root).is_err());
        Ok(())
    }

    #[test]
    fn preview_fills_only_the_omitted_display_from_built_in_defaults() -> io::Result<()> {
        let dir = Fixture::new();
        let root = dir.root();
        let mut store = ProfileStore::init(&root)?;
        store.set_kss("#fps { x: 900px; } #keys { y: 901px; }")?;
        let active = store.create("Active", Some(1))?;
        store.select(active)?;
        let private = "/* private */ #fps { x: 700px; } #keys { y: 701px; }";
        store.set_kss(private)?;
        let defaults = kss::parse(DEFAULT_KSS).unwrap();
        let shared = kss::parse("#fps { color: #abc; } #keys { y: 2px; }").unwrap();
        for (id, omitted) in [("fps", "keys"), ("keys", "fps")] {
            let rule = shared.portable_for(id).unwrap();
            let revision = store.manifest.revision;
            let imported = store.import_preview(id, &rule)?;
            assert_eq!(store.manifest.revision, revision + 1);
            assert_eq!(store.selected(), active);
            assert_eq!(store.kss(), private);
            assert!(store.list().contains(&(imported, id.into(), None)));
            let mut reopened = ProfileStore::open(&root)?;
            reopened.select(imported)?;
            let saved = kss::parse(reopened.kss()).unwrap();
            assert_eq!(saved.style(id), shared.style(id));
            assert_eq!(saved.style(omitted), defaults.style(omitted));
            assert_eq!(reopened.kss(), saved.portable());
            reopened.select(active)?;
            store = reopened;
        }
        let full = shared.portable();
        let imported = store.import_preview("Both", &full)?;
        store.select(imported)?;
        assert_eq!(store.kss(), full);
        Ok(())
    }

    #[test]
    fn preview_rejects_noncanonical_rules_without_creating_profiles() -> io::Result<()> {
        let dir = Fixture::new();
        let root = dir.root();
        let mut store = ProfileStore::init(&root)?;
        let before = store.committed.clone();
        let defaults = kss::parse(DEFAULT_KSS).unwrap();
        let fps = defaults.portable_for("fps").unwrap();
        let keys = defaults.portable_for("keys").unwrap();
        for source in [
            String::new(),
            FIRST.to_owned(),
            format!("{fps}{fps}"),
            format!("{keys}{fps}"),
            format!("{keys}#private {{}}"),
            format!("/* private */{fps}"),
            " ".repeat(crate::share::MAX_BYTES + 1),
        ] {
            assert!(store.import_preview("Rejected", &source).is_err());
        }
        assert!(store.import_preview("DEFAULT", &fps).is_err());
        assert_eq!(store.committed, before);
        assert_eq!(storage::load(&root)?, before);
        Ok(())
    }

    #[test]
    fn style_import_is_detached_and_preserves_selection() -> io::Result<()> {
        let dir = Fixture::new();
        let root = dir.root();
        let mut store = ProfileStore::init(&root)?;
        let active = store.create("Active", Some(1))?;
        store.select(active)?;
        let before = store.manifest.revision;
        let id = store.import_style("Clear", SECOND)?;
        assert_eq!(store.manifest.revision, before + 1);
        assert_eq!(store.selected(), active);
        assert_eq!(store.selected_name(), "Active");
        assert_eq!(store.kss(), DEFAULT_KSS);
        assert!(store.list().contains(&(id, "Clear".into(), None)));
        store.set_kss(FIRST)?;
        let mut reopened = ProfileStore::open(&root)?;
        assert_eq!(reopened.selected_name(), "Active");
        reopened.select(id)?;
        assert_eq!(reopened.selected_name(), "Clear");
        assert_eq!(reopened.kss(), SECOND);
        Ok(())
    }

    #[test]
    fn failed_import_never_adds_or_replaces_a_profile() -> io::Result<()> {
        let dir = Fixture::new();
        let root = dir.root();
        let mut store = ProfileStore::init(&root)?;
        let before = store.committed.clone();
        assert!(store.import_style("DEFAULT", FIRST).is_err());
        assert!(store.import_style("../bad", FIRST).is_err());
        assert!(store.import_style("Broken", "#fps {").is_err());
        let oversized = " ".repeat(MAX_SHEET_BYTES + 1);
        assert!(store.import_style("Oversized", &oversized).is_err());
        assert_eq!(storage::load(&root)?, before);
        let mut other = ProfileStore::open(&root)?;
        other.set_kss(SECOND)?;
        assert!(store.import_style("Stale", FIRST).is_err());
        assert_eq!(store.list(), vec![(1, "Default".into(), None)]);
        assert_eq!(store.committed, before);
        assert_eq!(storage::load(&root)?, other.committed);
        Ok(())
    }

    #[test]
    fn reset_restores_live_inheritance_without_changing_snapshots() -> io::Result<()> {
        let dir = Fixture::new();
        let root = dir.root();
        let mut store = ProfileStore::init(&root)?;
        let child = store.create("Child", Some(1))?;
        let leaf = store.create("Leaf", Some(child))?;
        store.select(child)?;
        store.set_kss(FIRST)?;
        let snapshot = store.duplicate(child, "Independent")?;
        let before = store.manifest.revision;
        store.inherit_style()?;
        assert_eq!(store.manifest.revision, before + 1);
        assert_eq!(store.selected(), child);
        assert_eq!(store.kss(), DEFAULT_KSS);

        let mut store = ProfileStore::open(&root)?;
        assert_eq!(store.selected(), child);
        store.select(1)?;
        store.set_kss(SECOND)?;
        store.select(child)?;
        assert_eq!(store.kss(), SECOND);
        store.select(leaf)?;
        assert_eq!(store.kss(), SECOND);
        store.select(snapshot)?;
        assert_eq!(store.kss(), FIRST);
        let before = store.committed.clone();
        assert!(store.inherit_style().is_err());
        assert_eq!(store.committed, before);
        assert_eq!(storage::load(&root)?, before);
        Ok(())
    }

    #[test]
    fn stale_reset_cannot_discard_a_newer_override() -> io::Result<()> {
        let dir = Fixture::new();
        let root = dir.root();
        let mut store = ProfileStore::init(&root)?;
        let child = store.create("Child", Some(1))?;
        store.select(child)?;
        store.set_kss(FIRST)?;
        let mut stale = ProfileStore::open(&root)?;
        store.set_kss(SECOND)?;
        assert!(stale.inherit_style().is_err());
        assert_eq!(stale.kss(), FIRST);
        assert_eq!(storage::load(&root)?, store.committed);
        assert_eq!(ProfileStore::open(&root)?.kss(), SECOND);
        Ok(())
    }

    #[test]
    fn inheritance_and_duplicate_survive_restart() -> io::Result<()> {
        let dir = Fixture::new();
        let root = dir.root();
        let mut store = ProfileStore::init(&root)?;
        assert_eq!(store.selected(), 1);
        assert_eq!(store.kss(), DEFAULT_KSS);
        store.set_kss(FIRST)?;
        let child = store.create("Child", Some(1))?;
        let leaf = store.create("Leaf", Some(child))?;
        let copy = store.duplicate(leaf, "Snapshot")?;
        let fresh = store.create("Fresh", None)?;
        assert_eq!(store.selected(), 1);
        store.set_kss(SECOND)?;
        store.select(leaf)?;
        drop(store);
        let mut store = ProfileStore::open(&root)?;
        assert_eq!(store.selected(), leaf);
        assert_eq!(store.kss(), SECOND);
        assert!(store.list().contains(&(copy, "Snapshot".into(), None)));
        store.select(copy)?;
        assert_eq!(store.kss(), FIRST);
        store.select(fresh)?;
        assert_eq!(store.kss(), DEFAULT_KSS);
        store.select(child)?;
        store.set_kss(FIRST)?;
        store.select(leaf)?;
        assert_eq!(store.kss(), FIRST);
        store.select(1)?;
        assert_eq!(store.kss(), SECOND);
        Ok(())
    }

    #[test]
    fn invalid_changes_leave_memory_and_disk_untouched() -> io::Result<()> {
        let dir = Fixture::new();
        let root = dir.root();
        let mut store = ProfileStore::init(&root)?;
        let original = store.committed.clone();
        for name in [
            "",
            " ",
            " x",
            "x ",
            "a\nb",
            "a/b",
            "a\\b",
            "\u{202e}bad",
            "default",
        ] {
            assert!(store.create(name, None).is_err());
        }
        assert!(store.create(&"a".repeat(65), None).is_err());
        assert!(store.create("Child", Some(2)).is_err());
        assert!(store.select(0).is_err());
        assert!(store.duplicate(9, "Copy").is_err());
        let error = store.set_kss("SECRET {").unwrap_err();
        assert!(!format!("{error:?}").contains("SECRET"));
        assert!(store.set_kss(&" ".repeat(MAX_SHEET_BYTES + 1)).is_err());
        assert_eq!(store.committed, original);
        assert_eq!(store.list(), vec![(1, "Default".into(), None)]);
        assert_eq!(store.kss(), DEFAULT_KSS);
        assert_eq!(storage::load(&root)?, original);
        Ok(())
    }

    #[test]
    fn stale_writer_and_reinitialization_cannot_reset_profiles() -> io::Result<()> {
        let dir = Fixture::new();
        let root = dir.root();
        let mut first = ProfileStore::init(&root)?;
        let mut stale = ProfileStore::open(&root)?;
        first.set_kss(FIRST)?;
        assert!(stale.set_kss(SECOND).is_err());
        assert_eq!(stale.kss(), DEFAULT_KSS);
        assert!(ProfileStore::init(&root).is_err());
        assert_eq!(ProfileStore::open(&root)?.kss(), FIRST);
        Ok(())
    }

    #[test]
    fn newer_parents_resolve_at_full_depth_and_overrides_cannot_hide_cycles() -> io::Result<()> {
        // Sparse IDs force lookups by identity rather than vector position.
        let mut chain = Manifest {
            schema: LEGACY_SCHEMA,
            revision: 1,
            selected_profile: 1,
            profiles: (0..MAX_PROFILES)
                .map(|i| {
                    let id = 2 * i as u64 + 1;
                    Profile {
                        id,
                        name: id.to_string(),
                        parent: Some(id + 2),
                        kss: None,
                        displays: None,
                    }
                })
                .collect(),
        };
        let last = MAX_PROFILES - 1;
        chain.profiles[last].kss = Some(FIRST.into());
        assert!(chain.validate().is_err()); // dangling parent
        chain.profiles[last].parent = None;
        chain.validate()?;
        assert_eq!(chain.sheet(0), FIRST);
        chain.profiles[last].parent = Some(3);
        assert!(chain.validate().is_err()); // cycle below the selected profile
        chain.profiles[0].parent = None;
        assert!(chain.validate().is_err()); // disconnected cycle
        Ok(())
    }

    #[test]
    fn reject_corrupt_or_future_data_without_rewriting_it() -> io::Result<()> {
        let dir = Fixture::new();
        let root = dir.root();
        let store = ProfileStore::init(&root)?;
        let original = serde_json::to_value(&store.manifest)?;
        let mut previous = store.committed;
        for field in ["schema", "selected_profile", "SECRET"] {
            let mut bad = original.clone();
            bad[field] = 2.into();
            let bytes = serde_json::to_vec(&bad)?;
            storage::save(&root, Some(&previous), &bytes)?;
            let error = ProfileStore::open(&root).err().unwrap();
            assert!(!format!("{error:?}").contains("SECRET"));
            assert_eq!(storage::load(&root)?, bytes);
            previous = bytes;
        }
        let mut chain = store.manifest;
        for id in 2..=MAX_PROFILES as u64 {
            chain.profiles.push(Profile {
                id,
                name: id.to_string(),
                parent: Some(id - 1),
                kss: None,
                displays: None,
            });
        }
        chain.validate()?;
        assert_eq!(chain.sheet(MAX_PROFILES - 1), DEFAULT_KSS);
        chain.profiles[0].parent = Some(MAX_PROFILES as u64);
        assert!(chain.validate().is_err());
        chain.profiles[0].parent = None;
        chain.profiles[1].id = 1;
        assert!(chain.validate().is_err());
        Ok(())
    }
}
