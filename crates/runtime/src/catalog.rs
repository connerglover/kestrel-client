//! Explicit offline plugin sources. No paths, network requests or executable
//! instructions originate in an index. A source never owns installed packages.
use crate::{
    bundled,
    library::{Library, State},
    package::{self, FPS_PERMISSION, MAX_PACKAGE_BYTES},
};
use kestrel_store::{CatalogFile, read_selected_file, selected_directory, write_new_file};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, HashSet},
    error::Error,
    path::Path,
};

type Result<T> = std::result::Result<T, Box<dyn Error>>;
const MAX_SOURCE: usize = 64 << 10;
const MAX_SOURCES: usize = 16;
const MAX_PACKAGES: usize = 64;
const MAX_PINS: usize = 512;

/// Claims describe the supplied package only. Nothing here establishes identity.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Availability {
    Unknown,
    Closed,
    Open,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Listing {
    pub id: String,
    pub name: String,
    pub publisher: String,
    pub version: String,
    pub sha256: String,
    pub permission: String,
    pub builder: String,
    pub source: Availability,
}

impl Listing {
    fn from_bytes(bytes: &[u8]) -> Result<Self> {
        let package = package::inspect(bytes)?;
        let m = package.metadata();
        Ok(Self {
            id: m.id.clone(),
            name: m.name.clone(),
            publisher: m.publisher.clone(),
            version: m.version.clone(),
            sha256: package::sha256_hex(bytes),
            permission: FPS_PERMISSION.into(),
            builder: "unknown".into(),
            source: Availability::Unknown,
        })
    }
    fn key(&self) -> String {
        format!("{}@{}", self.id, self.version)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Community {
    format: u8,
    pub id: String,
    pub revision: u64,
    pub packages: Vec<Listing>,
}

fn is_digest(s: &str) -> bool {
    s.len() == 64
        && s.bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
}

fn read_package(file: &Path) -> Result<Vec<u8>> {
    if !file
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("kplugin"))
    {
        return Err("Choose a local .kplugin file.".into());
    }
    Ok(read_selected_file(file, MAX_PACKAGE_BYTES)?)
}

impl Community {
    fn validate(&self) -> Result<()> {
        if self.format != 1
            || self.revision == 0
            || !package::valid_id(&self.id)
            || self.id.starts_with("official.")
            || self.id.starts_with("kestrel.")
        {
            return Err("Expected format 1, a positive revision and a community source ID.".into());
        }
        if self.packages.len() > MAX_PACKAGES {
            return Err("At most 64 packages per source.".into());
        }
        let mut keys = HashSet::new();
        let mut pins = HashSet::new();
        for p in &self.packages {
            if !package::valid_id(&p.id)
                || !package::valid_label(&p.name)
                || !package::valid_label(&p.publisher)
                || !package::valid_label(&p.builder)
                || p.version.len() > 128
                || semver::Version::parse(&p.version).is_err()
                || p.permission != FPS_PERMISSION
                || !is_digest(&p.sha256)
                || !keys.insert(p.key())
                || !pins.insert(&p.sha256)
            {
                return Err("Invalid, repeated or unsupported catalog listing.".into());
            }
        }
        Ok(())
    }

    fn parse(bytes: &[u8]) -> Result<Self> {
        if bytes.len() > MAX_SOURCE {
            return Err("Source exceeds 64 KiB.".into());
        }
        // Serde also accepts positional structs. Require named fields at both levels.
        let shape: serde_json::Value =
            serde_json::from_slice(bytes).map_err(|_| "Invalid source JSON.")?;
        if !shape
            .get("packages")
            .and_then(|v| v.as_array())
            .is_some_and(|entries| {
                entries.len() <= MAX_PACKAGES && entries.iter().all(|v| v.is_object())
            })
        {
            return Err("Expected a source object with a list of packages.".into());
        }
        let data: Self = serde_json::from_slice(bytes)
            .map_err(|_| "Unknown, missing or repeated source field.")?;
        data.validate()?;
        Ok(data)
    }

    pub fn create(id: &str, revision: u64, files: &[&Path], output: &Path) -> Result<()> {
        if files.is_empty() || files.len() > MAX_PACKAGES {
            return Err("Choose 1 to 64 local packages.".into());
        }
        let mut packages = Vec::new();
        for file in files {
            packages.push(Listing::from_bytes(&read_package(file)?)?);
        }
        packages.sort_by_key(Listing::key);
        let index = Self {
            format: 1,
            id: id.into(),
            revision,
            packages,
        };
        index.validate()?;
        let bytes = serde_json::to_vec_pretty(&index)?;
        if bytes.len() > MAX_SOURCE {
            return Err("Source exceeds 64 KiB.".into());
        }
        Ok(write_new_file(output, &bytes)?)
    }
}

pub struct Source {
    raw: Vec<u8>,
    community: Option<Community>,
}

impl Source {
    pub fn read(file: &Path) -> Result<Self> {
        if !file
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("json"))
        {
            return Err("Choose a local JSON source.".into());
        }
        let raw = read_selected_file(file, MAX_SOURCE)?;
        let community = if bundled::matches(&raw) {
            None
        } else {
            Some(Community::parse(&raw)?)
        };
        Ok(Self { raw, community })
    }
    pub fn community(&self) -> Option<&Community> {
        self.community.as_ref()
    }
    pub fn digest(&self) -> String {
        package::sha256_hex(&self.raw)
    }
}

// Preserve the original bytes and pins across refreshes. Withdrawing a
// package does not permit silently replacing that version in a later index.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Subscription {
    json: String,
    pins: BTreeMap<String, String>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Registry {
    format: u8,
    official: bool,
    sources: Vec<Subscription>,
}

pub struct Catalog {
    disk: CatalogFile,
    registry: Registry,
    indexes: Vec<Community>,
}

pub struct Candidate<'a> {
    pub installed: package::Metadata,
    pub listing: &'a Listing,
}

impl Catalog {
    pub fn init(root: &Path) -> Result<()> {
        let data = Registry {
            format: 1,
            official: true,
            sources: Vec::new(),
        };
        write_new_file(
            &selected_directory(root)?.join("catalog.json"),
            &serde_json::to_vec(&data)?,
        )?;
        Ok(())
    }

    pub fn open(root: &Path) -> Result<Self> {
        let disk = CatalogFile::open(root)?;
        let bytes = disk.bytes().ok_or(
            "Missing catalog.json. Choose an existing catalog or explicitly initialize one.",
        )?;
        let registry: Registry = serde_json::from_slice(bytes)
            .map_err(|_| "Invalid catalog. No source settings were reset.")?;
        if registry.format != 1
            || registry.sources.len() > MAX_SOURCES
            || bytes.iter().find(|b| !b.is_ascii_whitespace()) != Some(&b'{')
        {
            return Err("Invalid catalog format or source count.".into());
        }
        let mut indexes = Vec::new();
        let mut ids = HashSet::new();
        for saved in &registry.sources {
            let data = Community::parse(saved.json.as_bytes())?;
            if !ids.insert(data.id.clone())
                || saved.pins.len() > MAX_PINS
                || saved
                    .pins
                    .iter()
                    .any(|(key, digest)| key.len() > 225 || !is_digest(digest))
                || data
                    .packages
                    .iter()
                    .any(|p| saved.pins.get(&p.key()) != Some(&p.sha256))
            {
                return Err("Invalid cached source or package history.".into());
            }
            indexes.push(data);
        }
        Ok(Self {
            disk,
            registry,
            indexes,
        })
    }

    pub fn official(&self) -> bool {
        self.registry.official
    }
    pub fn communities(&self) -> impl Iterator<Item = (&Community, String)> {
        self.indexes
            .iter()
            .zip(&self.registry.sources)
            .map(|(index, saved)| (index, package::sha256_hex(saved.json.as_bytes())))
    }

    fn save(mut self) -> Result<()> {
        self.disk.publish(&serde_json::to_vec(&self.registry)?)?;
        Ok(())
    }

    /// Stage the same checks for a preview and a commit. Never update a
    /// subscription as a side effect of listing, installing or restoring.
    fn stage(&mut self, source: &Source, refresh: bool) -> Result<()> {
        let Some(index) = source.community() else {
            if self.official() != refresh {
                return Err("Use add to restore a removed official source. Refresh requires an enabled source.".into());
            }
            self.registry.official = true;
            return Ok(());
        };
        let saved = match self.indexes.iter().position(|s| s.id == index.id) {
            Some(_) if !refresh => {
                return Err("Source already exists. Review a refresh instead.".into());
            }
            None if refresh => {
                return Err("Source is absent. Refresh cannot add or re-enable it.".into());
            }
            Some(i) => {
                if index.revision <= self.indexes[i].revision {
                    return Err("Refresh requires a strictly newer source revision.".into());
                }
                &mut self.registry.sources[i]
            }
            None => {
                if self.registry.sources.len() >= MAX_SOURCES {
                    return Err("Catalog already has 16 community sources.".into());
                }
                self.registry.sources.push(Subscription {
                    json: String::new(),
                    pins: BTreeMap::new(),
                });
                self.registry.sources.last_mut().unwrap()
            }
        };
        for p in &index.packages {
            if let Some(old) = saved.pins.insert(p.key(), p.sha256.clone())
                && old != p.sha256
            {
                return Err("Package bytes changed under an existing ID and version. Publish a new version.".into());
            }
        }
        if saved.pins.len() > MAX_PINS {
            return Err("Source history exceeds 512 package versions.".into());
        }
        saved.json = String::from_utf8(source.raw.clone())?;
        if serde_json::to_vec(&self.registry)?.len() > 1 << 20 {
            return Err("Catalog exceeds 1 MiB.".into());
        }
        Ok(())
    }

    pub fn preview(mut self, source: &Source) -> Result<Option<Community>> {
        let previous = source
            .community()
            .and_then(|s| self.indexes.iter().find(|old| old.id == s.id))
            .cloned();
        let refresh = if source.community().is_none() {
            self.official()
        } else {
            previous.is_some()
        };
        self.stage(source, refresh)?;
        Ok(previous)
    }

    pub fn accept(mut self, source: &Source, reviewed: &str, refresh: bool) -> Result<()> {
        if !source.digest().eq_ignore_ascii_case(reviewed) {
            return Err("Source changed. Inspect it again.".into());
        }
        self.stage(source, refresh)?;
        self.save()
    }

    pub fn remove(mut self, id: &str) -> Result<()> {
        if id == "official" && self.official() {
            self.registry.official = false;
        } else if let Some(i) = self.indexes.iter().position(|s| s.id == id) {
            self.registry.sources.remove(i);
        } else {
            return Err("No such source.".into());
        }
        self.save()
    }

    pub fn restore(&self, id: &str, dist: &Path, plugins: &Path) -> Result<()> {
        if !self.official() {
            return Err(
                "Official source removed. Explicitly add the matching official.json first.".into(),
            );
        }
        let guest = bundled::GUESTS
            .iter()
            .find(|g| g.id == id)
            .ok_or("Unknown official guest.")?;
        Ok(guest.restore(dist, plugins)?)
    }

    /// Compare only installed bytes known to this particular subscription.
    /// A match means this source listed the same bytes, not that it built them.
    /// A newer stable package is only a suggestion, never a permission.
    pub fn updates(&self, id: &str, library: &Library) -> Result<Vec<Candidate<'_>>> {
        let (index, saved) = self
            .indexes
            .iter()
            .zip(&self.registry.sources)
            .find(|(index, _)| index.id == id)
            .ok_or("Unknown community source.")?;
        let mut installed = BTreeMap::new();
        for entry in library.list()? {
            let State::Inspected(m) = entry.state else {
                continue;
            };
            if saved.pins.get(&format!("{}@{}", m.id, m.version)) != Some(&entry.digest) {
                continue;
            }
            let version = semver::Version::parse(&m.version)?;
            let current = installed
                .entry(m.id.clone())
                .or_insert_with(|| (version.clone(), m.clone()));
            if version.cmp_precedence(&current.0).is_gt() {
                *current = (version, m);
            }
        }
        let mut result = Vec::new();
        for (id, (version, metadata)) in installed {
            let mut best = version;
            let mut candidate = None;
            for listing in index.packages.iter().filter(|p| p.id == id) {
                let v = semver::Version::parse(&listing.version)?;
                if v.pre.is_empty() && v.cmp_precedence(&best).is_gt() {
                    best = v;
                    candidate = Some(listing);
                }
            }
            if let Some(listing) = candidate {
                result.push(Candidate {
                    installed: metadata,
                    listing,
                });
            }
        }
        Ok(result)
    }

    pub fn install(
        &self,
        id: &str,
        file: &Path,
        library: &Library,
        approved: &str,
    ) -> Result<String> {
        let index = self
            .indexes
            .iter()
            .find(|s| s.id == id)
            .ok_or("Unknown community source.")?;
        let entry = index
            .packages
            .iter()
            .find(|p| p.sha256.eq_ignore_ascii_case(approved))
            .ok_or("This package is not listed by the selected source.")?;
        let bytes = read_package(file)?;
        let actual = Listing::from_bytes(&bytes)?;
        if actual.sha256 != entry.sha256
            || actual.id != entry.id
            || actual.version != entry.version
            || actual.name != entry.name
            || actual.publisher != entry.publisher
        {
            return Err("The local package differs from the catalog listing.".into());
        }
        library.install_bytes(&bytes, approved)
    }
}
