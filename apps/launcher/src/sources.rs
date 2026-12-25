//! Plugins from sources that the player added. A source is a JSON file that
//! anyone can put online. Kestrel comes with none.
use crate::library::{Result, write_whole};
use kestrel_interface::Value;
use kestrel_plugins::{
    About,
    about::{self, MODULE_LIMIT},
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::Read,
    path::{Path, PathBuf},
};

const FILE: &str = "sources.json";
const LIST_LIMIT: u64 = 1 << 20;
const MOST_SOURCES: usize = 32;
const MOST_PLUGINS: usize = 500;

/// A plugin that a source offers.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Offer {
    pub id: String,
    pub name: String,
    pub note: String,
    #[serde(default)]
    pub author: String,
    pub version: String,
    /// An address, or a file beside the source.
    pub file: String,
    pub sha256: String,
    #[serde(default)]
    pub reads: Vec<String>,
    #[serde(default)]
    pub changes: Vec<String>,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Source {
    /// The version of this format.
    kestrel: u32,
    pub name: String,
    #[serde(default)]
    pub note: String,
    plugins: Vec<serde_json::Value>,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Known {
    address: String,
    name: String,
    note: String,
    plugins: Vec<Offer>,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Got {
    source: String,
    version: String,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Saved {
    schema: u32,
    sources: Vec<Known>,
    /// Where each downloaded plugin came from.
    got: BTreeMap<String, Got>,
}

/// Something to download. It runs away from the window's thread.
#[derive(Clone, Debug, PartialEq)]
pub enum Job {
    Lists(Vec<String>),
    Plugin { source: String, offer: Box<Offer> },
}
pub enum Done {
    Lists(Vec<(String, Result<Source>)>),
    Plugin {
        source: String,
        offer: Box<Offer>,
        bytes: Result<Vec<u8>>,
    },
}
impl Job {
    pub fn run(self) -> Done {
        match self {
            Self::Lists(all) => {
                let read = |address: String| {
                    let source = get(&address, LIST_LIMIT).and_then(|b| read(&b));
                    (address, source)
                };
                Done::Lists(all.into_iter().map(read).collect())
            }
            Self::Plugin { source, offer } => {
                let bytes = beside(&source, &offer.file).and_then(|a| get(&a, MODULE_LIMIT));
                Done::Plugin {
                    source,
                    offer,
                    bytes,
                }
            }
        }
    }
}

fn read(bytes: &[u8]) -> Result<Source> {
    let source: Source = serde_json::from_slice(bytes)
        .map_err(|e| format!("That address doesn't hold a Kestrel source. {e}"))?;
    if source.kestrel != 1 {
        return Err("That source is made for a newer Kestrel.".into());
    }
    if !about::plain(&source.name, 40)
        || !(source.note.is_empty() || about::plain(&source.note, 200))
    {
        return Err("That source needs a short name, and a note of one sentence.".into());
    }
    Ok(source)
}

pub fn version(text: &str) -> Option<[u32; 3]> {
    let mut all = [0; 3];
    let parts: Vec<_> = text.split('.').collect();
    if parts.len() > 3 {
        return None;
    }
    for (to, part) in all.iter_mut().zip(parts) {
        let digits = (1..=6).contains(&part.len()) && part.bytes().all(|b| b.is_ascii_digit());
        *to = digits.then(|| part.parse().ok())??;
    }
    Some(all)
}

impl Offer {
    fn check(&self, source: &str) -> Result<()> {
        about::listed(&self.id, &self.name, &self.note, &self.reads, &self.changes)?;
        if !(self.author.is_empty() || about::plain(&self.author, 40)) {
            return Err("Its author's name is too long.".into());
        }
        if version(&self.version).is_none() {
            return Err("Its version has to look like 1.2.0.".into());
        }
        if self.sha256.len() != 64 || !self.sha256.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err("Its sha256 has to be 64 letters and digits.".into());
        }
        beside(source, &self.file).map(drop)
    }
}

/// What is on the way to a file, for messages and comparisons.
fn web(address: &str) -> Option<&str> {
    address.strip_prefix("https://")
}
/// An address on the open internet, or a source file on this computer.
pub fn clean(address: &str) -> Result<String> {
    let address = address.trim();
    if let Some(rest) = web(address) {
        let host = rest.split('/').next().unwrap_or_default();
        let named = host.contains('.')
            && host.split('.').next_back().is_some_and(|end| {
                end.len() > 1 && end.bytes().all(|b| b.is_ascii_alphabetic() || b == b'-')
            });
        let plain = |c: char| c.is_ascii_alphanumeric() || "-._~/%?=&+".contains(c);
        if !named || address.len() > 400 || !rest.chars().all(plain) || rest.contains("..") {
            return Err("Enter a web address such as https://example.com/source.json.".into());
        }
        // The page GitHub shows for a file holds the file itself elsewhere.
        if let Some(rest) = rest.strip_prefix("github.com/")
            && let Some((project, file)) = rest.split_once("/blob/")
        {
            return Ok(format!(
                "https://raw.githubusercontent.com/{project}/{file}"
            ));
        }
        return Ok(address.into());
    }
    let path = Path::new(address);
    if path.is_absolute() && path.extension().is_some_and(|e| e == "json") && path.is_file() {
        return Ok(address.into());
    }
    Err("Enter an address that starts with https://, or the place of a .json file on this computer.".into())
}
/// Where a file that a source names is. Sources online can't point at this computer.
pub fn beside(source: &str, file: &str) -> Result<String> {
    if web(file).is_some() {
        return clean(file);
    }
    let plain = |c: char| c.is_ascii_alphanumeric() || "-._/".contains(c);
    if file.is_empty() || !file.chars().all(plain) || file.contains("..") || file.starts_with('/') {
        return Err("Its file isn't written correctly.".into());
    }
    if web(source).is_some() {
        let page = source.split('?').next().unwrap_or(source);
        let folder = page.rsplit_once('/').map_or(page, |p| p.0);
        return clean(&format!("{folder}/{file}"));
    }
    let folder = Path::new(source).parent().unwrap_or(Path::new("."));
    Ok(folder.join(file).to_string_lossy().into())
}
pub fn get(address: &str, most: u64) -> Result<Vec<u8>> {
    if web(address).is_some() {
        return kestrel_stock::page(address, most);
    }
    let failed = |e: std::io::Error| format!("Could not read {address}. {e}");
    let mut bytes = Vec::new();
    let file = fs::File::open(address).map_err(failed)?;
    file.take(most + 1)
        .read_to_end(&mut bytes)
        .map_err(failed)?;
    if bytes.len() as u64 > most {
        return Err(format!("{address} is too large."));
    }
    Ok(bytes)
}

pub struct Sources {
    path: PathBuf,
    saved: Saved,
    /// Plugins on their way, by source and id.
    coming: BTreeSet<(String, String)>,
    reading: bool,
}

impl Sources {
    pub fn open(root: &Path) -> Self {
        let path = root.join(FILE);
        let saved = fs::read(&path).unwrap_or_default();
        let saved = serde_json::from_slice(&saved).unwrap_or_else(|_| {
            // Keep a damaged file, so that nothing is lost.
            let _ = fs::rename(&path, path.with_extension("json.damaged"));
            Saved::default()
        });
        Self {
            path,
            saved,
            coming: BTreeSet::new(),
            reading: false,
        }
    }
    fn save(&mut self) -> Result<()> {
        self.saved.schema = 1;
        let bytes = serde_json::to_vec_pretty(&self.saved).map_err(|e| e.to_string())?;
        write_whole(&self.path, &bytes).map_err(|e| format!("Could not save your sources. {e}"))
    }

    /// Look at a new source. It is only kept once it turns out to be one.
    pub fn add(&mut self, address: &str) -> Result<Job> {
        let address = clean(address)?;
        let known = self.saved.sources.iter().any(|s| s.address == address);
        if !known && self.saved.sources.len() >= MOST_SOURCES {
            return Err("Remove a source before adding another.".into());
        }
        self.reading = true;
        Ok(Job::Lists(vec![address]))
    }
    /// Kestrel asks sources for news only when the player does.
    pub fn refresh(&mut self) -> Option<Job> {
        let all: Vec<_> = self
            .saved
            .sources
            .iter()
            .map(|s| s.address.clone())
            .collect();
        self.reading = !all.is_empty();
        self.reading.then_some(Job::Lists(all))
    }
    /// Its plugins stay.
    pub fn remove(&mut self, address: &str) -> Result<()> {
        self.saved.sources.retain(|s| s.address != address);
        self.save()
    }
    /// Keep what sources answered. Returns what to tell the player.
    pub fn listed(&mut self, all: Vec<(String, Result<Source>)>) -> String {
        self.reading = false;
        let mut say = Vec::new();
        for (address, source) in all {
            let at = self.saved.sources.iter().position(|s| s.address == address);
            let source = match source {
                Ok(source) => source,
                Err(e) => {
                    let name = at.map(|i| &*self.saved.sources[i].name);
                    say.push(name.map_or(e.clone(), |n| format!("{n} could not be checked. {e}")));
                    continue;
                }
            };
            let (mut plugins, mut bad) = (Vec::<Offer>::new(), Vec::new());
            for entry in source.plugins.into_iter().take(MOST_PLUGINS) {
                let name = entry["name"].as_str().unwrap_or("A plugin").to_string();
                let name: String = name.chars().take(32).collect();
                let offer = serde_json::from_value::<Offer>(entry).map_err(|e| e.to_string());
                match offer.and_then(|o| o.check(&address).map(|()| o)) {
                    Ok(o) if plugins.iter().any(|p| p.id == o.id) => {}
                    Ok(o) => plugins.push(o),
                    Err(e) => bad.push(format!("{name} can't be used. {e}")),
                }
            }
            plugins.sort_by_key(|p| p.name.to_lowercase());
            if let Some(first) = bad.first() {
                let more = match bad.len() {
                    1 => String::new(),
                    n => format!(" {} more can't be used either.", n - 1),
                };
                say.push(format!("In {}, {first}{more}", source.name));
            }
            let known = Known {
                address,
                name: source.name,
                note: source.note,
                plugins,
            };
            match at {
                Some(i) => self.saved.sources[i] = known,
                None => {
                    // Two can be on their way at once.
                    if self.saved.sources.len() < MOST_SOURCES {
                        self.saved.sources.push(known);
                    }
                }
            }
        }
        if let Err(e) = self.save() {
            say.push(e);
        }
        say.join(" ")
    }

    pub fn order(&mut self, source: &str, id: &str) -> Result<Option<Job>> {
        let known = self.saved.sources.iter().find(|s| s.address == source);
        let offer = known.and_then(|s| s.plugins.iter().find(|p| p.id == id));
        let offer = Box::new(offer.ok_or("That plugin is no longer offered.")?.clone());
        let new = self.coming.insert((source.into(), id.into()));
        let source = source.into();
        Ok(new.then_some(Job::Plugin { source, offer }))
    }
    pub fn arrived(&mut self, source: &str, id: &str) {
        self.coming.remove(&(source.into(), id.into()));
    }
    /// Remember where a plugin came from.
    pub fn keep(&mut self, source: &str, offer: &Offer) -> Result<()> {
        let got = Got {
            source: source.into(),
            version: offer.version.clone(),
        };
        self.saved.got.insert(offer.id.clone(), got);
        self.save()
    }
    pub fn forget(&mut self, id: &str) -> Result<()> {
        match self.saved.got.remove(id) {
            Some(_) => self.save(),
            None => Ok(()),
        }
    }
    /// The player uses another version of a plugin, which its source may have
    /// an update for.
    pub fn went_back(&mut self, id: &str, to: &str) -> Result<()> {
        let Some(got) = self.saved.got.get_mut(id) else {
            return Ok(());
        };
        // Without a number, any version of the source counts as newer.
        got.version = version(to).map_or("0.0.0", |_| to).into();
        self.save()
    }
    /// The source a plugin came from.
    pub fn origin(&self, id: &str) -> Option<&str> {
        self.saved.got.get(id).map(|g| &*g.source)
    }

    /// What themes show. `have` says whether a plugin is there and on.
    pub fn data(&self, all: &[About], have: &dyn Fn(&str) -> Option<bool>) -> Value {
        let find = |p: &Offer| format!("{} {}", p.name, p.note);
        let plugin = |s: &Known, p: &Offer| {
            let here = have(&p.id);
            let got = self.saved.got.get(&p.id);
            let got = got.filter(|g| g.source == s.address);
            let state = match (here, got) {
                (None, _) => "get",
                (_, None) => "other",
                (_, Some(g)) if version(&g.version) < version(&p.version) => "update",
                _ => "have",
            };
            let old = all.iter().find(|a| a.id == p.id);
            let old = old.map(|a| (&a.reads[..], &a.changes[..]));
            let more = old.is_some_and(|(reads, changes)| {
                let new = |now: &[String], had: &[String]| now.iter().any(|n| !had.contains(n));
                new(&p.reads, reads) || new(&p.changes, changes)
            });
            let asks = about::asks(&p.reads, &p.changes, old.filter(|_| more));
            let coming = (s.address.clone(), p.id.clone());
            Value::map([
                ("id", p.id.as_str().into()),
                ("name", p.name.as_str().into()),
                ("note", p.note.as_str().into()),
                ("find", find(p).as_str().into()),
                ("author", p.author.as_str().into()),
                ("version", p.version.as_str().into()),
                ("asks", asked(&asks)),
                ("more", more.into()),
                ("state", state.into()),
                ("on", here.unwrap_or(false).into()),
                ("coming", self.coming.contains(&coming).into()),
            ])
        };
        let source = |s: &Known| {
            let all: Vec<_> = s.plugins.iter().map(|p| plugin(s, p)).collect();
            let new = |p: &&Value| &*p.field("state").text() == "update";
            let updates = all.iter().filter(new).count();
            Value::map([
                ("address", s.address.as_str().into()),
                ("name", s.name.as_str().into()),
                ("note", s.note.as_str().into()),
                (
                    "find",
                    s.plugins
                        .iter()
                        .map(find)
                        .collect::<Vec<_>>()
                        .join(" ")
                        .as_str()
                        .into(),
                ),
                ("updates", (updates as f64).into()),
                ("plugins", all.into_iter().collect()),
            ])
        };
        self.saved.sources.iter().map(source).collect()
    }
    /// Whether sources are being read.
    pub fn busy(&self) -> bool {
        self.reading
    }
}

/// What a question says about a plugin, for themes.
pub fn asked(all: &[(&'static str, &'static str, String)]) -> Value {
    let one = |(kind, name, text): &(&'static str, &'static str, String)| {
        Value::map([
            ("kind", (*kind).into()),
            ("name", (*name).into()),
            ("text", text.as_str().into()),
        ])
    };
    all.iter().map(one).collect()
}

/// Check that a file is the one its source described.
pub fn check(offer: &Offer, bytes: &[u8]) -> Result<About> {
    let sum: String = Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    if !sum.eq_ignore_ascii_case(&offer.sha256) {
        return Err("The file isn't the one its source describes.".into());
    }
    let about = About::read(bytes)?;
    if about.id != offer.id {
        return Err(format!("The file holds a plugin called {}.", about.id));
    }
    let within = |has: &[String], says: &[String]| has.iter().all(|h| says.contains(h));
    if !within(&about.reads, &offer.reads) || !within(&about.changes, &offer.changes) {
        return Err("It asks for more than its source says.".into());
    }
    Ok(about)
}

/// Write a working plugin and a source that offers it. Returns the source's place.
#[cfg(test)]
pub fn sample(folder: &Path, version: &str, reads: &str) -> String {
    fs::create_dir_all(folder).unwrap();
    let about = format!(
        r#"{{"id":"glow","name":"Glow","note":"Made for a test.","group":"HUD","on":true,"reads":[{reads}]}}"#
    );
    let text = format!(
        r#"(module (memory (export "memory") 1 1)
        (func (export "kestrel_input_v2") (result i32) i32.const 0)
        (func (export "kestrel_update_v2") (param i32) (result i64) i64.const 0)
        (@custom "kestrel" "{}"))"#,
        about.replace('"', "\\\"")
    );
    let bytes = wat::parse_str(text).unwrap();
    let sum: String = Sha256::digest(&bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    fs::write(folder.join("glow.wasm"), bytes).unwrap();
    let list = format!(
        r#"{{"kestrel":1,"name":"Test source","note":"For tests.","later":true,"plugins":[
        {{"id":"glow","name":"Glow","note":"Made for a test.","author":"Robin","version":"{version}",
        "file":"glow.wasm","sha256":"{sum}","reads":[{reads}]}},
        {{"id":"odd","name":"Odd","note":"Needs a newer Kestrel.","version":"1","file":"odd.wasm",
        "sha256":"{sum}","reads":["minds"]}}]}}"#
    );
    let file = folder.join("source.json");
    fs::write(&file, list).unwrap();
    file.to_string_lossy().into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::Library;

    fn answer(lib: &mut Library, job: Job) -> Result<String> {
        match job.run() {
            Done::Lists(all) => Ok(lib.sources.listed(all)),
            Done::Plugin {
                source,
                offer,
                bytes,
            } => {
                lib.sources.arrived(&source, &offer.id);
                lib.install(&source, &offer, &bytes?)
            }
        }
    }
    fn state(lib: &Library) -> (String, bool) {
        let all = lib.data()["sources"].clone();
        let glow = all.list()[0].field("plugins").list()[0].clone();
        (
            glow.field("state").text().to_string(),
            glow.field("on").truthy(),
        )
    }

    #[test]
    fn a_plugin_is_downloaded_updated_and_removed() {
        let dir = tempfile::tempdir().unwrap();
        let online = dir.path().join("online");
        let place = sample(&online, "1.0.0", r#""player""#);
        let (mut lib, _) = Library::open(&dir.path().join("data")).unwrap();
        assert!(lib.data()["sources"].list().is_empty(), "none comes along");
        let job = lib.sources.add(&place).unwrap();
        let said = answer(&mut lib, job).unwrap();
        assert!(said.contains("Odd can't be used"), "{said}");
        assert_eq!(state(&lib), ("get".into(), false));

        // Downloading twice at once does it once, and it starts turned off.
        let job = lib.sources.order(&place, "glow").unwrap().unwrap();
        assert!(lib.sources.order(&place, "glow").unwrap().is_none());
        answer(&mut lib, job).unwrap();
        assert_eq!(state(&lib), ("have".into(), false));
        lib.apply("plugin_set", &["glow".into(), true.into()])
            .unwrap();

        // An update that asks for nothing new stays on.
        for (version, reads, on) in [
            ("1.0.1", r#""player""#, true),
            ("1.1.0", r#""player","server""#, false),
        ] {
            sample(&online, version, reads);
            let job = lib.sources.refresh().unwrap();
            answer(&mut lib, job).unwrap();
            assert_eq!(state(&lib), ("update".into(), true));
            let job = lib.sources.order(&place, "glow").unwrap().unwrap();
            answer(&mut lib, job).unwrap();
            assert_eq!(state(&lib), ("have".into(), on), "{version}");
        }

        // It all survives a restart, and the plugin outlives its source.
        let (mut lib, notice) = Library::open(&dir.path().join("data")).unwrap();
        assert_eq!(notice, None);
        assert_eq!(state(&lib).0, "have");
        lib.apply("source_remove", &[place.as_str().into()])
            .unwrap();
        assert!(lib.data()["sources"].list().is_empty());
        assert_eq!(lib.data()["plugins"].list().len(), 1);
        lib.apply("plugin_remove", &["glow".into()]).unwrap();
        assert!(lib.data()["plugins"].list().is_empty());
    }

    #[test]
    fn a_file_has_to_match_what_its_source_says() {
        let dir = tempfile::tempdir().unwrap();
        let place = sample(&dir.path().join("a"), "1.0.0", r#""player""#);
        let source = read(&fs::read(&place).unwrap()).unwrap();
        let offer: Offer = serde_json::from_value(source.plugins[0].clone()).unwrap();
        let bytes = fs::read(dir.path().join("a/glow.wasm")).unwrap();
        assert!(check(&offer, &bytes).is_ok());
        let less = Offer {
            reads: Vec::new(),
            ..offer.clone()
        };
        assert!(check(&less, &bytes).unwrap_err().contains("more than"));
        let other = Offer {
            id: "other".into(),
            ..offer.clone()
        };
        assert!(check(&other, &bytes).is_err());
        assert!(check(&offer, &bytes[..bytes.len() - 1]).is_err());

        // A second source can't replace what the first one brought.
        let (mut lib, _) = Library::open(&dir.path().join("data")).unwrap();
        lib.install("https://one.example/s.json", &offer, &bytes)
            .unwrap();
        assert!(
            lib.install("https://two.example/s.json", &offer, &bytes)
                .is_err()
        );
    }

    #[test]
    fn addresses_stay_on_the_internet() {
        assert_eq!(
            clean(" https://github.com/robin/plugins/blob/main/source.json ").unwrap(),
            "https://raw.githubusercontent.com/robin/plugins/main/source.json"
        );
        let base = "https://example.com/a/source.json?x=1";
        assert_eq!(
            beside(base, "b/glow.wasm").unwrap(),
            "https://example.com/a/b/glow.wasm"
        );
        for bad in ["../glow.wasm", "/glow.wasm", "C:/glow.wasm", "a\\b", ""] {
            assert!(beside(base, bad).is_err(), "{bad}");
        }
        for bad in [
            "http://example.com/source.json",
            "https://localhost/source.json",
            "https://192.168.1.1/source.json",
            "https://[::1]/source.json",
            "https://robin@example.com/source.json",
            "https://example.com:8443/source.json",
            "source.json",
            "file:///C:/source.json",
        ] {
            assert!(clean(bad).is_err(), "{bad}");
        }
        assert!(version("1.10.0") > version("1.9"));
        assert!(version("1.x").is_none() && version("1.2.3.4").is_none());
        assert!(read(b"<html>").is_err());
        assert!(read(br#"{"kestrel":2,"name":"New","plugins":[]}"#).is_err());
    }
}
