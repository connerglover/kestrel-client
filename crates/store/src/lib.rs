//! Device-local profiles. The caller selects a trusted data directory and validates KSS
//! with the style engine before committing it. No discovery, account or plugin activation.
//! All mutations are staged until save. Re-open on conflict and review changes before retrying.

mod backup;
mod catalog;
mod disk;
mod exchange;
pub mod import;
mod kept;
mod lockdown;
pub mod looks;
pub mod machine;
mod minecraft;
mod offline;
mod options;
pub mod own;
pub mod pack;
mod preview;
pub mod rules;
mod shader;
pub mod share;

pub use backup::ProfileBackup;
pub use catalog::CatalogFile;
pub use disk::{
    check_new_file, open_path, put_away, read_selected_file, recycle, selected_directory,
    show_path, write_new_file, write_whole,
};
pub use exchange::ProfileParts;
pub use kept::Kept;
pub use lockdown::LockdownState;
pub use offline::{OfflineAccounts, OfflinePlayer};
pub use options::{OptionsPreview, PersonalOptions, preview_options};
pub use preview::PreviewFile;
pub use shader::ShaderSettings;

use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet},
    fmt, io,
    path::{Path, PathBuf},
};

/// One explicitly chosen file under a trusted local directory. A theme or
/// plugin must never provide this path. Read once, before starting the renderer.
pub fn read_local_png(path: &Path) -> Result<Vec<u8>> {
    let path = disk::local_path(path)?;
    disk::read(&path, 4 * 1024 * 1024)
}

const SCHEMA: u32 = 1;
const PROFILE_LIMIT: usize = 256;
const REFERENCE_LIMIT: usize = 256;
const FOLDER_LIMIT: usize = 8192;
const SHARE_LIMIT: usize = 512 * 1024;
const KSS_LIMIT: usize = 256 * 1024;

#[derive(Debug)]
pub enum Error {
    Io(io::Error),
    Invalid(&'static str),
    Conflict,
    UnsupportedSchema,
    TooLarge,
}
impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(err) => write!(f, "Local data operation failed ({})", err.kind()),
            Self::Invalid(why) => f.write_str(why),
            Self::Conflict => f.write_str(
                "Another writer changed or is saving the profiles. Reopen and review your edits.",
            ),
            Self::UnsupportedSchema => {
                f.write_str("Unsupported profile version. The original data is unchanged.")
            }
            Self::TooLarge => f.write_str("Data exceeds the profile or import size limit."),
        }
    }
}
impl std::error::Error for Error {}
impl From<io::Error> for Error {
    fn from(e: io::Error) -> Self {
        Self::Io(e)
    }
}
pub type Result<T> = std::result::Result<T, Error>;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Folder {
    pub id: u64,
    pub name: String,
    pub parent: Option<u64>,
}

/// A link is a local, explicit choice. Sharing or duplicating a profile flattens these links.
#[derive(Clone, Copy, Default, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Sources {
    pub style: Option<u64>,
    pub controls: Option<u64>,
    pub references: Option<u64>,
}
impl Sources {
    /// Direct dependents must be reviewed before deleting this source.
    pub fn links_to(self, id: u64) -> bool {
        [self.style, self.controls, self.references].contains(&Some(id))
    }
}

/// Inert references. Never interpret as paths, URLs, repository additions, or grants.
#[derive(Clone, Default, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct References {
    pub plugins: Vec<String>,
    pub resources: Vec<String>,
    pub shader: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shader_settings: Option<ShaderSettings>,
}
impl References {
    fn check(&self) -> Result<()> {
        for ids in [&self.plugins, &self.resources] {
            if ids.len() > REFERENCE_LIMIT {
                return Err(Error::TooLarge);
            }
            let mut seen = HashSet::new();
            for id in ids {
                check_ref(id)?;
                if !seen.insert(id) {
                    return Err(Error::Invalid("Duplicate dependency."));
                }
            }
        }
        if let Some(id) = &self.shader {
            check_ref(id)?
        }
        if let Some(settings) = &self.shader_settings {
            if !matches!(self.shader.as_deref(), Some("daylight" | "local")) {
                return Err(Error::Invalid("Shader settings require daylight or local."));
            }
            settings.validate()?;
        }
        Ok(())
    }
}
fn check_ref(id: &str) -> Result<()> {
    if id.is_empty()
        || id.len() > 96
        || id.starts_with('.')
        || id.ends_with('.')
        || id.contains("..")
        || !id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"._-".contains(&b))
    {
        return Err(Error::Invalid("Invalid dependency identifier."));
    }
    Ok(())
}

pub const BACKGROUND_LIMIT: usize = 96 << 10;

/// Embedded HUD artwork as lowercase hexadecimal bytes.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Backgrounds {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fps: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub keystrokes: Option<String>,
}

impl Backgrounds {
    pub fn is_empty(&self) -> bool {
        self.fps.is_none() && self.keystrokes.is_none()
    }

    fn validate(&self) -> Result<()> {
        for image in [&self.fps, &self.keystrokes].into_iter().flatten() {
            if image.len() > 2 * BACKGROUND_LIMIT {
                return Err(Error::TooLarge);
            }
            if image.is_empty()
                || image.len() % 2 != 0
                || !image
                    .bytes()
                    .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
            {
                return Err(Error::Invalid("Invalid embedded background encoding."));
            }
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Profile {
    pub id: u64,
    pub name: String,
    pub folder: Option<u64>,
    pub kss: String,
    #[serde(default, skip_serializing_if = "Backgrounds::is_empty")]
    pub backgrounds: Backgrounds,
    pub options: PersonalOptions,
    pub references: References,
    pub sources: Sources,
}

/// Deliberately distinct from Profile. Adding a local field does not extend the wire format.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SharedProfile {
    schema: u32,
    pub name: String,
    pub kss: String,
    #[serde(default, skip_serializing_if = "Backgrounds::is_empty")]
    pub backgrounds: Backgrounds,
    pub options: PersonalOptions,
    pub references: References,
}

fn label(name: &str) -> Result<()> {
    if name.is_empty()
        || name.trim() != name
        || name.len() > 128
        || name.contains(['/', '\\'])
        || matches!(name, "." | "..")
        || name
            .chars()
            .any(|c| c.is_control() || matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}'))
    {
        return Err(Error::Invalid(
            "Choose a short, nonempty label without path separators or controls.",
        ));
    }
    Ok(())
}
fn check_style(kss: &str) -> Result<()> {
    if kss.len() > KSS_LIMIT {
        return Err(Error::TooLarge);
    }
    if kss.contains('\0') {
        return Err(Error::Invalid("Invalid stylesheet."));
    }
    Ok(())
}

impl SharedProfile {
    /// Inspect the preview before applying. The stylesheet is inert text and requires
    /// separate validation by the style engine before use. Never resolve external URLs.
    pub fn preview(bytes: &[u8]) -> Result<Self> {
        if bytes.len() > SHARE_LIMIT {
            return Err(Error::TooLarge);
        }
        let value: Self =
            serde_json::from_slice(bytes).map_err(|_| Error::Invalid("Invalid shared profile."))?;
        value.validate()?;
        Ok(value)
    }
    fn validate(&self) -> Result<()> {
        if self.schema != SCHEMA {
            return Err(Error::UnsupportedSchema);
        }
        label(&self.name)?;
        check_style(&self.kss)?;
        self.backgrounds.validate()?;
        self.options.validate()?;
        self.references.check()
    }
    pub fn encode(&self) -> Result<Vec<u8>> {
        self.validate()?;
        disk::encode(self, SHARE_LIMIT)
    }
}

/// Flat links support deeply nested logical folders without recursive file paths or stacks.
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Data {
    schema: u32,
    revision: u64,
    next_id: u64,
    selected: u64,
    profiles: Vec<Profile>,
    folders: Vec<Folder>,
}
impl Default for Data {
    fn default() -> Self {
        Self {
            schema: SCHEMA,
            revision: 0,
            next_id: 2,
            selected: 1,
            profiles: vec![Profile {
                id: 1,
                name: "Default".into(),
                folder: None,
                kss: String::new(),
                backgrounds: Backgrounds::default(),
                options: PersonalOptions::default(),
                references: References::default(),
                sources: Sources::default(),
            }],
            folders: vec![],
        }
    }
}
fn walk_parents(edges: impl Iterator<Item = (u64, Option<u64>)>) -> Result<()> {
    let edges: HashMap<_, _> = edges.collect();
    let mut done = HashSet::new();
    let mut chain = HashSet::new();
    for &node in edges.keys() {
        let mut cursor = Some(node);
        while let Some(id) = cursor {
            if done.contains(&id) {
                break;
            }
            if !chain.insert(id) {
                return Err(Error::Invalid("Circular folder or profile inheritance."));
            }
            cursor = *edges
                .get(&id)
                .ok_or(Error::Invalid("Unknown folder or profile."))?;
        }
        done.extend(chain.drain());
    }
    Ok(())
}

impl Data {
    fn publish(&mut self, root: &Path, snapshot: Option<&[u8]>) -> Result<Vec<u8>> {
        if root.as_os_str().is_empty() {
            return Err(Error::Invalid("Recovery does not write profile data."));
        }
        self.check()?;
        let rev = self.revision;
        self.revision = rev.checked_add(1).ok_or(Error::TooLarge)?;
        let result = disk::publish(root, self, snapshot);
        if result.is_err() {
            self.revision = rev;
        }
        result
    }
    fn check(&self) -> Result<()> {
        if self.schema != SCHEMA {
            return Err(Error::UnsupportedSchema);
        }
        if self.profiles.len() > PROFILE_LIMIT || self.folders.len() > FOLDER_LIMIT {
            return Err(Error::TooLarge);
        }
        let mut ids = HashSet::new();
        for id in self
            .profiles
            .iter()
            .map(|p| p.id)
            .chain(self.folders.iter().map(|f| f.id))
        {
            if id == 0 || id >= self.next_id || !ids.insert(id) {
                return Err(Error::Invalid("Invalid or repeated ID."));
            }
        }
        self.profile(self.selected)?;
        let mut names = HashSet::new();
        for f in &self.folders {
            label(&f.name)?;
            if !names.insert((f.parent, f.name.to_lowercase())) {
                return Err(Error::Invalid("Duplicate folder."));
            }
        }
        walk_parents(self.folders.iter().map(|f| (f.id, f.parent)))?;
        names.clear();
        for p in &self.profiles {
            label(&p.name)?;
            if !names.insert((p.folder, p.name.to_lowercase())) {
                return Err(Error::Invalid("Duplicate profile."));
            }
            self.folder(p.folder)?;
            check_style(&p.kss)?;
            p.backgrounds.validate()?;
            p.options.validate()?;
            p.references.check()?;
        }
        walk_parents(self.profiles.iter().map(|p| (p.id, p.sources.style)))?;
        walk_parents(self.profiles.iter().map(|p| (p.id, p.sources.controls)))?;
        walk_parents(self.profiles.iter().map(|p| (p.id, p.sources.references)))
    }
    fn profile(&self, id: u64) -> Result<&Profile> {
        self.profiles
            .iter()
            .find(|p| p.id == id)
            .ok_or(Error::Invalid("Unknown profile."))
    }
    fn profile_mut(&mut self, id: u64) -> Result<&mut Profile> {
        self.profiles
            .iter_mut()
            .find(|p| p.id == id)
            .ok_or(Error::Invalid("Unknown profile."))
    }
    fn folder(&self, id: Option<u64>) -> Result<()> {
        if id.is_some_and(|i| !self.folders.iter().any(|f| f.id == i)) {
            return Err(Error::Invalid("Unknown folder."));
        }
        Ok(())
    }
    fn allocate(&mut self) -> Result<u64> {
        let id = self.next_id;
        self.next_id = id.checked_add(1).ok_or(Error::TooLarge)?;
        Ok(id)
    }
    fn resolve(&self, id: u64) -> Result<Profile> {
        let mut p = self.profile(id)?.clone();
        let owner = |source: Option<u64>, next: fn(Sources) -> Option<u64>| -> Result<&Profile> {
            let mut cursor = source.unwrap_or(id);
            loop {
                let entry = self.profile(cursor)?;
                match next(entry.sources) {
                    Some(parent) => cursor = parent,
                    None => return Ok(entry),
                }
            }
        };
        if p.sources.style.is_some() {
            let style = owner(p.sources.style, |s| s.style)?;
            p.kss.clone_from(&style.kss);
            p.backgrounds.clone_from(&style.backgrounds);
        }
        p.options
            .clone_from(&owner(p.sources.controls, |s| s.controls)?.options);
        p.references
            .clone_from(&owner(p.sources.references, |s| s.references)?.references);
        Ok(p)
    }
}

/// A draft has the same editing operations as a local store but no path or save methods.
pub type ProfileDraft = Store<()>;

pub struct Store<Root = PathBuf> {
    root: Root,
    snapshot: Option<Vec<u8>>,
    data: Data,
    effective: Profile,
}

impl Store {
    /// Trusted recovery remains available even when profile data is unreadable.
    /// No disk access or implicit save destination.
    pub fn recovery() -> Result<Self> {
        let data = Data::default();
        let effective = data.resolve(data.selected)?;
        Ok(Self {
            root: PathBuf::new(),
            snapshot: None,
            data,
            effective,
        })
    }

    /// Pass a trusted app data directory or a user-selected portable directory.
    /// Opening a missing store stages a default profile. No files are created until save.
    pub fn open(root: impl AsRef<Path>) -> Result<Self> {
        let root = disk::local_path(root.as_ref())?;
        let snapshot = disk::snapshot(&root)?;
        let data = if let Some(bytes) = &snapshot {
            #[derive(Deserialize)]
            struct Header {
                schema: u32,
            }
            let header: Header = serde_json::from_slice(bytes)
                .map_err(|_| Error::Invalid("Invalid profile file."))?;
            if header.schema != SCHEMA {
                return Err(Error::UnsupportedSchema);
            }
            serde_json::from_slice(bytes).map_err(|_| Error::Invalid("Invalid profile data."))?
        } else {
            Data::default()
        };
        data.check()?;
        let effective = data.resolve(data.selected)?;
        Ok(Self {
            root,
            snapshot,
            data,
            effective,
        })
    }
    /// Open an existing portable store selected by the operator. Check the directory
    /// and its parents before reading. Never seed defaults for a missing selection.
    pub fn open_existing(root: impl AsRef<Path>) -> Result<Self> {
        let root = root.as_ref();
        let missing = || Error::Invalid("Select a Studio data directory containing profiles.json.");
        if root.as_os_str().is_empty() {
            return Err(missing());
        }
        let path = disk::selected(&root.join("profiles.json")).map_err(|error| match error {
            Error::Io(e) if e.kind() == io::ErrorKind::NotFound => missing(),
            other => other,
        })?;
        let store = Self::open(path.parent().ok_or_else(missing)?)?;
        if store.is_new() {
            return Err(missing());
        }
        Ok(store)
    }
    /// Whether someone else saved the profiles since this was read.
    pub fn stale(&self) -> bool {
        let now = disk::snapshot(&self.root);
        now.is_ok_and(|now| now != self.snapshot)
    }
    /// True only for an initially absent profile file until the first successful save.
    /// Use this snapshot instead of checking the filesystem again when seeding defaults.
    pub fn is_new(&self) -> bool {
        self.snapshot.is_none()
    }
}

impl<Root> Store<Root> {
    /// Local store generation. Advances on successful publication, never on preview.
    pub fn revision(&self) -> u64 {
        self.data.revision
    }

    fn refresh(&mut self) -> Result<()> {
        self.effective = self.data.resolve(self.data.selected)?;
        Ok(())
    }
    /// Inspect another profile's effective categories without changing the selection.
    pub fn resolved(&self, id: u64) -> Result<Profile> {
        self.data.resolve(id)
    }
    /// Resolved and cached, including all linked categories.
    pub fn selected(&self) -> &Profile {
        &self.effective
    }
    /// Stored local profiles, prior to inheritance.
    pub fn profiles(&self) -> &[Profile] {
        &self.data.profiles
    }
    pub fn folders(&self) -> &[Folder] {
        &self.data.folders
    }
    pub fn select(&mut self, id: u64) -> Result<()> {
        self.effective = self.data.resolve(id)?;
        self.data.selected = id;
        Ok(())
    }
    pub fn create(&mut self, name: &str, kss: &str) -> Result<u64> {
        self.create_in(None, name, kss)
    }
    /// Check name uniqueness only in the destination folder. Selection stays unchanged.
    pub fn create_in(&mut self, folder: Option<u64>, name: &str, kss: &str) -> Result<u64> {
        label(name)?;
        check_style(kss)?;
        self.add(
            folder,
            SharedProfile {
                schema: SCHEMA,
                name: name.into(),
                kss: kss.into(),
                backgrounds: Backgrounds::default(),
                options: PersonalOptions::default(),
                references: References::default(),
            },
        )
    }
    pub fn duplicate(&mut self, id: u64, name: &str, folder: Option<u64>) -> Result<u64> {
        label(name)?;
        let mut copy = self.share(id)?;
        copy.name = name.into();
        self.add(folder, copy)
    }
    /// Add a reviewed copy. Never auto-select the new profile or install dependencies.
    pub fn add(&mut self, folder: Option<u64>, reviewed: SharedProfile) -> Result<u64> {
        reviewed.validate()?;
        self.data.folder(folder)?;
        if self.profiles().len() >= PROFILE_LIMIT {
            return Err(Error::TooLarge);
        }
        if self
            .profiles()
            .iter()
            .any(|p| p.folder == folder && p.name.to_lowercase() == reviewed.name.to_lowercase())
        {
            return Err(Error::Invalid("Duplicate profile name in this folder."));
        }
        let id = self.data.allocate()?;
        self.data.profiles.push(Profile {
            id,
            name: reviewed.name,
            folder,
            kss: reviewed.kss,
            backgrounds: reviewed.backgrounds,
            options: reviewed.options,
            references: reviewed.references,
            sources: Sources::default(),
        });
        Ok(id)
    }
    pub fn share(&self, id: u64) -> Result<SharedProfile> {
        let p = self.data.resolve(id)?;
        Ok(SharedProfile {
            schema: SCHEMA,
            name: p.name,
            kss: p.kss,
            backgrounds: p.backgrounds,
            options: p.options,
            references: p.references,
        })
    }
    pub fn set_kss(&mut self, id: u64, kss: &str) -> Result<()> {
        check_style(kss)?;
        let backgrounds = if self.data.profile(id)?.sources.style.is_some() {
            Some(self.data.resolve(id)?.backgrounds)
        } else {
            None
        };
        let p = self.data.profile_mut(id)?;
        p.kss = kss.into();
        if let Some(backgrounds) = backgrounds {
            p.backgrounds = backgrounds;
        }
        p.sources.style = None;
        self.refresh()
    }
    /// Removing a link reveals the profile's original local value.
    pub fn set_sources(&mut self, id: u64, sources: Sources) -> Result<()> {
        let old = std::mem::replace(&mut self.data.profile_mut(id)?.sources, sources);
        if let Err(e) = self.data.check() {
            self.data.profile_mut(id)?.sources = old;
            return Err(e);
        }
        self.refresh()
    }
    /// Before removing a source, offer to keep its effective values in a dependent.
    /// This replaces the dependent's hidden local values for just the direct links
    /// to `source`. Other categories, including their local overrides, stay intact.
    pub fn detach_source(&mut self, id: u64, source: u64) -> Result<()> {
        let effective = self.data.resolve(id)?;
        if !effective.sources.links_to(source) {
            return Err(Error::Invalid(
                "Profile does not link directly to this source.",
            ));
        }
        let p = self.data.profile_mut(id)?;
        if p.sources.style == Some(source) {
            p.kss = effective.kss;
            p.backgrounds = effective.backgrounds;
            p.sources.style = None;
        }
        if p.sources.controls == Some(source) {
            p.options = effective.options;
            p.sources.controls = None;
        }
        if p.sources.references == Some(source) {
            p.references = effective.references;
            p.sources.references = None;
        }
        self.refresh()
    }
    pub fn set_references(&mut self, id: u64, references: References) -> Result<()> {
        references.check()?;
        let p = self.data.profile_mut(id)?;
        p.references = references;
        p.sources.references = None;
        self.refresh()
    }
    /// Merge only the selected, explicitly present controls. A local edit detaches controls.
    pub fn apply_options(&mut self, id: u64, options: &PersonalOptions) -> Result<()> {
        options.validate()?;
        if options == &PersonalOptions::default() {
            return Err(Error::Invalid("No settings selected."));
        }
        let mut current = self.data.resolve(id)?.options;
        current.merge(options);
        let p = self.data.profile_mut(id)?;
        p.options = current;
        p.sources.controls = None;
        self.refresh()
    }
    /// Stable IDs are retained when a folder or profile changes its display label.
    pub fn rename(&mut self, id: u64, new_name: &str) -> Result<()> {
        label(new_name)?;
        let new_key = new_name.to_lowercase();
        if let Some(i) = self.folders().iter().position(|f| f.id == id) {
            let parent = self.folders()[i].parent;
            if self
                .folders()
                .iter()
                .any(|f| f.parent == parent && f.id != id && f.name.to_lowercase() == new_key)
            {
                return Err(Error::Invalid("Duplicate folder name."));
            }
            self.data.folders[i].name = new_name.into();
            return Ok(());
        }
        let folder = self.data.profile(id)?.folder;
        if self
            .profiles()
            .iter()
            .any(|p| p.folder == folder && p.id != id && p.name.to_lowercase() == new_key)
        {
            return Err(Error::Invalid("Duplicate profile name in this folder."));
        }
        self.data.profile_mut(id)?.name = new_name.into();
        self.refresh()
    }

    /// Never silently switch profiles or break another profile's linked categories.
    pub fn remove_profile(&mut self, id: u64) -> Result<()> {
        self.data.profile(id)?;
        if self.data.selected == id {
            return Err(Error::Invalid("Select another profile first."));
        }
        if self.profiles().iter().any(|p| p.sources.links_to(id)) {
            return Err(Error::Invalid(
                "Another profile still links to this profile.",
            ));
        }
        self.data.profiles.retain(|p| p.id != id);
        Ok(())
    }

    pub fn remove_empty_folder(&mut self, id: u64) -> Result<()> {
        self.data.folder(Some(id))?;
        if self.folders().iter().any(|f| f.parent == Some(id))
            || self.profiles().iter().any(|p| p.folder == Some(id))
        {
            return Err(Error::Invalid("Folder still contains items."));
        }
        self.data.folders.retain(|f| f.id != id);
        Ok(())
    }

    pub fn create_folder(&mut self, parent: Option<u64>, name: &str) -> Result<u64> {
        label(name)?;
        self.data.folder(parent)?;
        if self.folders().len() >= FOLDER_LIMIT {
            return Err(Error::TooLarge);
        }
        let key = name.to_lowercase();
        if self
            .folders()
            .iter()
            .any(|f| f.parent == parent && f.name.to_lowercase() == key)
        {
            return Err(Error::Invalid("Duplicate folder name."));
        }
        let id = self.data.allocate()?;
        self.data.folders.push(Folder {
            id,
            name: name.into(),
            parent,
        });
        Ok(id)
    }
    pub fn move_folder(&mut self, id: u64, parent: Option<u64>) -> Result<()> {
        let idx = self
            .folders()
            .iter()
            .position(|f| f.id == id)
            .ok_or(Error::Invalid("Unknown folder."))?;
        let old = std::mem::replace(&mut self.data.folders[idx].parent, parent);
        if let Err(e) = self.data.check() {
            self.data.folders[idx].parent = old;
            return Err(e);
        }
        Ok(())
    }
    pub fn move_profile(&mut self, id: u64, folder: Option<u64>) -> Result<()> {
        let old = std::mem::replace(&mut self.data.profile_mut(id)?.folder, folder);
        if let Err(e) = self.data.check() {
            self.data.profile_mut(id)?.folder = old;
            return Err(e);
        }
        self.refresh()
    }
}

impl Store {
    /// Publish a group of edits together with any previously staged changes.
    /// Propagate edit errors with `?` to discard the draft. A failed edit or
    /// publication leaves selection, allocated IDs and prior staged edits intact.
    /// Keep the callback free of external effects until the result is returned.
    pub fn save_changes<T>(
        &mut self,
        edit: impl FnOnce(&mut ProfileDraft) -> Result<T>,
    ) -> Result<T> {
        let mut draft = ProfileDraft {
            root: (),
            snapshot: None,
            data: self.data.clone(),
            effective: self.effective.clone(),
        };
        let result = edit(&mut draft)?;
        self.snapshot = Some(draft.data.publish(&self.root, self.snapshot.as_deref())?);
        self.data = draft.data;
        self.effective = draft.effective;
        Ok(result)
    }
    /// Save validated KSS and the caller's visible plugin subset, optionally switching
    /// profiles in the same publication. Unchanged categories retain their links.
    /// `prepare` must only validate or prepare the next presentation, never activate it.
    /// It sees inherited edits. On any failure the store retains all pre-call state.
    pub fn save_presentation<T>(
        &mut self,
        kss: &str,
        plugins: &[(&str, bool)],
        next: u64,
        prepare: impl FnOnce(&Profile) -> Result<T>,
    ) -> Result<T> {
        check_style(kss)?;
        if plugins.len() > REFERENCE_LIMIT {
            return Err(Error::TooLarge);
        }
        let mut references = self.effective.references.clone();
        let mut seen = HashSet::new();
        for &(id, enabled) in plugins {
            check_ref(id)?;
            if !seen.insert(id) {
                return Err(Error::Invalid("Duplicate plugin setting."));
            }
            match (references.plugins.iter().position(|s| s == id), enabled) {
                (Some(index), false) => {
                    references.plugins.remove(index);
                }
                (None, true) => references.plugins.push(id.into()),
                _ => {}
            }
        }
        self.save_changes(|draft| {
            let current = draft.data.profile_mut(draft.effective.id)?;
            if kss != draft.effective.kss {
                current.kss = kss.into();
                current.backgrounds.clone_from(&draft.effective.backgrounds);
                current.sources.style = None;
            }
            if references != draft.effective.references {
                references.check()?;
                current.references = references;
                current.sources.references = None;
            }
            draft.select(next)?;
            prepare(draft.selected())
        })
    }
    /// Acquire the single writer lock, compare to the original snapshot and atomically publish.
    pub fn save(&mut self) -> Result<()> {
        self.snapshot = Some(self.data.publish(&self.root, self.snapshot.as_deref())?);
        Ok(())
    }
}
