//! Resource packs from Modrinth. Nothing is asked for until the player opens the list.
//!
//! Every file has to have the SHA-512 that Modrinth lists for it. What came from there is
//! noted beside the packs, so that Kestrel can look for newer versions of only those.
use crate::{
    files::{self, file_name},
    library::{Result, write_whole},
};
use kestrel_interface::{
    Value,
    gpu::LIVE,
    theme::{Picture, decode_small},
};
use kestrel_store::import;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha512};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::Write,
    path::{Path, PathBuf},
    rc::Rc,
};

const API: &str = "https://api.modrinth.com/v2";
const FILES: &str = "https://cdn.modrinth.com/data/";
const NOTE: &str = "kestrel-packs.json";
const PAGE: usize = 20;
const ANSWER_LIMIT: u64 = 8 << 20;
const ICON_LIMIT: u64 = 2 << 20;
const PACK_LIMIT: u64 = 512 << 20;

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Hit {
    project_id: String,
    title: String,
    #[serde(default)]
    author: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    downloads: u64,
    icon_url: Option<String>,
}
#[derive(Debug, Deserialize)]
struct Answer {
    hits: Vec<Hit>,
    total_hits: usize,
}
#[derive(Debug, Deserialize)]
struct Version {
    id: String,
    files: Vec<PackFile>,
}
#[derive(Clone, Debug, Deserialize)]
struct PackFile {
    url: String,
    filename: String,
    #[serde(default)]
    primary: bool,
    size: u64,
    hashes: Hashes,
}
#[derive(Clone, Debug, Deserialize)]
struct Hashes {
    sha512: String,
}
/// A pack that came from here.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Kept {
    file: String,
    version: String,
}
type Mine = BTreeMap<String, Kept>;

/// Work that takes a while.
#[derive(Clone, Debug, PartialEq)]
pub enum Job {
    Find(String, usize),
    /// Pictures of packs, by the number of the search and their place in it.
    Icons(u64, Vec<(usize, String)>),
    Get(String, PathBuf),
    /// Newer versions of these.
    Update(Mine, PathBuf),
}
#[derive(Debug)]
pub enum Done {
    Found(String, usize, Result<(Vec<Hit>, usize)>),
    Icons(u64, Vec<(usize, Option<Picture>)>),
    Got(String, PathBuf, Result<Kept>),
    /// Those that changed, and the names of those that could not be looked up or replaced.
    Updated(PathBuf, Mine, Vec<String>),
}

#[cfg(not(test))]
fn fetch(url: &str, most: u64) -> Result<Vec<u8>> {
    kestrel_stock::page(url, most)
}
#[cfg(test)]
use tests::fetch;

fn read<T: for<'a> Deserialize<'a>>(url: &str) -> Result<T> {
    let bytes = fetch(url, ANSWER_LIMIT)?;
    serde_json::from_slice(&bytes).map_err(|e| format!("Modrinth's answer can't be read. {e}"))
}
fn find(query: &str, from: usize) -> Result<(Vec<Hit>, usize)> {
    let from = from.to_string();
    let limit = PAGE.to_string();
    // The most relevant first when there is a word to go by.
    let index = if query.is_empty() {
        "downloads"
    } else {
        "relevance"
    };
    let asked = kestrel_account::encode(&[
        ("query", query),
        (
            "facets",
            r#"[["project_type:resourcepack"],["versions:1.8.9"]]"#,
        ),
        ("index", index),
        ("offset", &from),
        ("limit", &limit),
    ]);
    let answer: Answer = read(&format!("{API}/search?{asked}"))?;
    let plain = |h: &Hit| plain_id(&h.project_id);
    Ok((
        answer.hits.into_iter().filter(plain).collect(),
        answer.total_hits,
    ))
}
/// It becomes a part of addresses.
fn plain_id(id: &str) -> bool {
    !id.is_empty() && id.len() < 40 && id.bytes().all(|b| b.is_ascii_alphanumeric())
}
/// The newest version for 1.8.9 and its file.
fn newest(project: &str) -> Result<(String, PackFile)> {
    let asked = kestrel_account::encode(&[("game_versions", r#"["1.8.9"]"#)]);
    let all: Vec<Version> = read(&format!("{API}/project/{project}/version?{asked}"))?;
    let version = all.into_iter().next();
    let version = version.ok_or("Modrinth no longer has it for 1.8.9.")?;
    let files = &version.files;
    let file = files.iter().find(|f| f.primary).or(files.first());
    let file = file.ok_or("Modrinth has no file for it.")?.clone();
    if !file.url.starts_with(FILES) {
        return Err("Its file is on an unexpected server.".into());
    }
    Ok((version.id, file))
}
/// A name that is safe on every system and that the game takes for a pack.
fn safe(name: &str) -> String {
    let stem = name.strip_suffix(".zip").unwrap_or(name);
    let bad = |c: char| c.is_control() || r#"<>:"/\|?*"#.contains(c);
    let stem: String = stem.chars().filter(|c| !bad(*c)).take(100).collect();
    match stem.trim_matches([' ', '.']) {
        "" => "Pack.zip".into(),
        stem => format!("{stem}.zip"),
    }
}
fn same(bytes: &[u8], file: &PackFile) -> bool {
    let sum = Sha512::digest(bytes);
    let sum: String = sum.iter().map(|b| format!("{b:02x}")).collect();
    sum == file.hashes.sha512.to_ascii_lowercase()
}
/// Get a file into the folder, under a name of its own.
fn come(file: &PackFile, folder: &Path) -> Result<tempfile::NamedTempFile> {
    if file.size > PACK_LIMIT {
        return Err("It is larger than Kestrel gets.".into());
    }
    let bytes = fetch(&file.url, file.size)?;
    if !same(&bytes, file) {
        return Err("The download is damaged, so it wasn't used. Try it again.".into());
    }
    let failed = |e: std::io::Error| format!("It could not be saved. {e}");
    fs::create_dir_all(folder).map_err(failed)?;
    let mut to = tempfile::Builder::new();
    let mut to = to.suffix(".zip").tempfile_in(folder).map_err(failed)?;
    to.write_all(&bytes).map_err(failed)?;
    if import::pack(to.path()).is_none() {
        return Err("It isn't a pack that Minecraft can open.".into());
    }
    Ok(to)
}
fn get(project: &str, folder: &Path) -> Result<Kept> {
    let (version, file) = newest(project)?;
    let path = folder.join(safe(&file.filename));
    let have = fs::metadata(&path).is_ok_and(|m| m.len() == file.size)
        && fs::read(&path).is_ok_and(|b| same(&b, &file));
    let path = if have {
        path
    } else {
        let new = come(&file, folder)?;
        let path = import::free_name(folder, &safe(&file.filename));
        new.persist_noclobber(&path)
            .map_err(|e| format!("It could not be saved. {}", e.error))?;
        path
    };
    Ok(Kept {
        file: file_name(&path),
        version,
    })
}
/// Returns nothing if this is the newest already. The name stays, so the game keeps using it.
fn update(project: &str, kept: &Kept, folder: &Path) -> Result<Option<Kept>> {
    let (version, file) = newest(project)?;
    if version == kept.version {
        return Ok(None);
    }
    let path = folder.join(&kept.file);
    let new = come(&file, folder)?;
    files::recycle(&path)?;
    new.persist_noclobber(&path)
        .map_err(|e| format!("It could not be saved. {}", e.error))?;
    Ok(Some(Kept {
        file: kept.file.clone(),
        version,
    }))
}
/// Those of the noted packs that are still there.
fn mine(folder: &Path) -> Mine {
    let bytes = fs::read(folder.join(NOTE)).unwrap_or_default();
    let mut all: Mine = serde_json::from_slice(&bytes).unwrap_or_default();
    all.retain(|id, k| plain_id(id) && safe(&k.file) == k.file && folder.join(&k.file).is_file());
    all
}

impl Job {
    pub fn run(self) -> Done {
        match self {
            Self::Find(query, from) => {
                let found = find(&query, from);
                Done::Found(query, from, found)
            }
            Self::Icons(round, all) => {
                let one = |(at, url): (usize, String)| {
                    let bytes = fetch(&url, ICON_LIMIT).ok();
                    (at, bytes.and_then(|b| decode_small(&b, [128; 2]).ok()))
                };
                Done::Icons(round, all.into_iter().map(one).collect())
            }
            Self::Get(id, folder) => {
                let got = get(&id, &folder);
                Done::Got(id, folder, got)
            }
            Self::Update(all, folder) => {
                let (mut new, mut failed) = (Mine::new(), Vec::new());
                for (id, kept) in all {
                    match update(&id, &kept, &folder) {
                        Ok(Some(now)) => drop(new.insert(id, now)),
                        Ok(None) => {}
                        Err(_) => failed.push(kept.file),
                    }
                }
                Done::Updated(folder, new, failed)
            }
        }
    }
}

type Shown = (String, Rc<Picture>);
#[derive(Default)]
pub struct Shop {
    query: String,
    hits: Vec<Hit>,
    total: usize,
    looking: bool,
    problem: String,
    /// Packs on their way.
    coming: BTreeSet<String>,
    updating: bool,
    mine: Mine,
    icons: BTreeMap<usize, Shown>,
    /// Counts the searches, so that no picture's name comes twice.
    round: u64,
}
impl Shop {
    /// The packs may have changed.
    pub fn look(&mut self, folder: &Path) {
        self.mine = mine(folder);
    }
    pub fn find(&mut self, query: &str) -> Job {
        self.query = query.trim().into();
        self.hits.clear();
        self.icons.clear();
        self.total = 0;
        self.round += 1;
        self.ask()
    }
    fn ask(&mut self) -> Job {
        self.looking = true;
        self.problem.clear();
        Job::Find(self.query.clone(), self.hits.len())
    }
    pub fn more(&mut self) -> Option<Job> {
        (!self.looking && self.hits.len() < self.total).then(|| self.ask())
    }
    pub fn get(&mut self, id: &str, folder: PathBuf) -> Result<Job> {
        if !self.hits.iter().any(|h| h.project_id == id) {
            return Err("That pack is no longer in the list.".into());
        }
        if !self.coming.insert(id.into()) {
            return Err("It is already on its way.".into());
        }
        Ok(Job::Get(id.into(), folder))
    }
    pub fn update(&mut self, folder: PathBuf) -> Result<Job> {
        if std::mem::replace(&mut self.updating, true) {
            return Err("Kestrel is already looking.".into());
        }
        self.look(&folder);
        Ok(Job::Update(self.mine.clone(), folder))
    }
    /// Returns what to do next, and what to tell the player.
    pub fn done(&mut self, done: Done) -> (Option<Job>, Option<Result<String>>) {
        match done {
            // Pages come one after the other, so only the next one fits.
            Done::Found(query, from, _) if query != self.query || from != self.hits.len() => {}
            Done::Found(_, from, found) => {
                self.looking = false;
                match found {
                    Ok((hits, total)) => {
                        self.total = if hits.is_empty() { from } else { total };
                        self.hits.extend(hits);
                        return (self.wants(from), None);
                    }
                    Err(e) => self.problem = e,
                }
            }
            Done::Icons(round, all) => {
                if round == self.round {
                    for (at, icon) in all {
                        if let Some(icon) = icon {
                            let name = format!("{LIVE}shop{at} {round}");
                            self.icons.insert(at, (name, Rc::new(icon)));
                        }
                    }
                }
            }
            Done::Got(id, folder, got) => {
                self.coming.remove(&id);
                let hit = self.hits.iter().find(|h| h.project_id == id);
                let name = hit.map_or("The pack", |h| &h.title).to_string();
                let say = got.and_then(|kept| self.keep(&folder, [(id, kept)].into()));
                let say = say.map_err(|e| format!("{name} could not be added. {e}"));
                let say = say.map(|()| {
                    format!("{name} is in your resource packs. Turn it on in the game, under Resource packs.")
                });
                return (None, Some(say));
            }
            Done::Updated(folder, new, failed) => {
                self.updating = false;
                let count = new.len();
                let kept = self.keep(&folder, new);
                let say = match (count, &failed[..]) {
                    _ if kept.is_err() => kept.unwrap_err(),
                    (0, []) => {
                        return (
                            None,
                            Some(Ok("Your packs from Modrinth are the newest.".into())),
                        );
                    }
                    (_, []) => {
                        let say = match count {
                            1 => "1 pack is newer now.".into(),
                            n => format!("{n} packs are newer now."),
                        };
                        return (None, Some(Ok(say)));
                    }
                    (_, all) => format!(
                        "{} could not be updated. Check your connection, and close Minecraft if it is open.",
                        all.join(", ")
                    ),
                };
                return (None, Some(Err(say)));
            }
        }
        (None, None)
    }
    fn keep(&mut self, folder: &Path, new: Mine) -> Result<()> {
        // Another profile may have had its own folder when this began.
        let mut all = mine(folder);
        all.extend(new);
        let bytes = serde_json::to_vec_pretty(&all).map_err(|e| e.to_string())?;
        self.mine = all;
        write_whole(&folder.join(NOTE), &bytes)
            .map_err(|e| format!("Kestrel could not note where it came from. {e}"))
    }
    fn wants(&self, from: usize) -> Option<Job> {
        let all = self.hits.iter().enumerate().skip(from);
        let all: Vec<_> = all
            .filter_map(|(i, h)| Some((i, h.icon_url.clone()?)))
            .filter(|(_, url)| url.starts_with(FILES))
            .collect();
        (!all.is_empty()).then_some(Job::Icons(self.round, all))
    }
    pub fn pictures(&self) -> impl Iterator<Item = &Shown> {
        self.icons.values()
    }
    pub fn data(&self) -> Value {
        let row = |(i, h): (usize, &Hit)| {
            let id = &h.project_id;
            Value::map([
                ("id", id.as_str().into()),
                ("name", line(&h.title).as_str().into()),
                ("author", h.author.as_str().into()),
                ("note", line(&h.description).as_str().into()),
                ("downloads", many(h.downloads).as_str().into()),
                ("picture", self.icons.get(&i).map_or("", |s| &s.0).into()),
                ("have", self.mine.contains_key(id).into()),
                ("coming", self.coming.contains(id).into()),
            ])
        };
        Value::map([
            ("rows", self.hits.iter().enumerate().map(row).collect()),
            ("looking", self.looking.into()),
            ("problem", self.problem.as_str().into()),
            (
                "more",
                (!self.looking && self.hits.len() < self.total).into(),
            ),
            ("mine", (self.mine.len() as f64).into()),
            ("updating", self.updating.into()),
        ])
    }
}
/// The first line, without pictures that the fonts don't have.
fn line(text: &str) -> String {
    let odd =
        |c: char| matches!(c, '\u{2190}'..='\u{2bff}' | '\u{fe00}'..='\u{fe0f}' | '\u{1f000}'..);
    let first = text.trim().lines().next().unwrap_or_default();
    let plain: String = first.chars().filter(|c| !odd(*c)).collect();
    plain.trim().into()
}
fn many(n: u64) -> String {
    match n {
        1 => "1 download".into(),
        0..1000 => format!("{n} downloads"),
        1000..1_000_000 => format!("{},{:03} downloads", n / 1000, n % 1000),
        _ => format!("{:.1} million downloads", n as f64 / 1e6),
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use std::{cell::RefCell, io::Cursor};

    thread_local! {
        /// What each address answers, by how it begins.
        static WEB: RefCell<Vec<(String, Vec<u8>)>> = const { RefCell::new(Vec::new()) };
    }
    pub fn fetch(url: &str, most: u64) -> Result<Vec<u8>> {
        WEB.with_borrow(|all| {
            let answer = all.iter().find(|a| url.starts_with(&a.0));
            let answer = answer.map(|a| a.1.clone());
            let answer = answer.filter(|a| a.len() as u64 <= most);
            answer.ok_or_else(|| format!("Nothing at {url}"))
        })
    }
    fn zipped(word: &str) -> Vec<u8> {
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        let plain = zip::write::SimpleFileOptions::default();
        zip.start_file("pack.mcmeta", plain).unwrap();
        let text = format!(r#"{{"pack":{{"pack_format":1,"description":"{word}"}}}}"#);
        zip.write_all(text.as_bytes()).unwrap();
        zip.finish().unwrap().into_inner()
    }
    /// Modrinth with one pack, whose file says `word`.
    pub fn serve(version: &str, word: &str, sum: Option<&str>) {
        let bytes = zipped(word);
        let right: String = Sha512::digest(&bytes)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        let sum = sum.unwrap_or(&right);
        let hits = r#"{"hits":[{"project_id":"Soft1","title":"Soft","author":"Someone",
            "description":"Calm colors","downloads":18983789,"icon_url":null},
            {"project_id":"../evil","title":"No"}],"total_hits":2}"#;
        let versions = format!(
            r#"[{{"id":"{version}","files":[{{"url":"{FILES}Soft1/x.zip","filename":"../So:ft.zip",
            "primary":true,"size":{},"hashes":{{"sha512":"{sum}"}}}}]}},{{"id":"old","files":[]}}]"#,
            bytes.len()
        );
        WEB.set(vec![
            (format!("{API}/search?query=&"), hits.into()),
            (
                format!("{API}/search?"),
                br#"{"hits":[],"total_hits":0}"#.to_vec(),
            ),
            (format!("{API}/project/Soft1/version?"), versions.into()),
            (format!("{FILES}Soft1/x.zip"), bytes),
        ]);
    }

    #[test]
    fn only_the_file_that_is_listed_is_kept() {
        let dir = tempfile::tempdir().unwrap();
        let packs = dir.path().join("packs");
        serve("v1", "one", Some("00"));
        assert!(get("Soft1", &packs).unwrap_err().contains("damaged"));
        assert!(!packs.exists());
        serve("v1", "one", None);
        let kept = get("Soft1", &packs).unwrap();
        assert_eq!(kept.file, "Soft.zip");
        // The same file isn't kept twice.
        assert_eq!(get("Soft1", &packs).unwrap(), kept);
        assert_eq!(fs::read_dir(&packs).unwrap().count(), 1);
        serve("v2", "two", None);
        assert_eq!(get("Soft1", &packs).unwrap().file, "Soft 2.zip");
    }

    #[test]
    fn a_newer_version_takes_the_name_of_the_old_one() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("launcher.json"), "{}").unwrap();
        let packs = dir.path().join("packs");
        serve("v1", "one", None);
        let kept = get("Soft1", &packs).unwrap();
        assert_eq!(update("Soft1", &kept, &packs).unwrap(), None);
        serve("v2", "newer", None);
        let now = update("Soft1", &kept, &packs).unwrap().unwrap();
        assert_eq!((&*now.file, &*now.version), ("Soft.zip", "v2"));
        assert_eq!(fs::read(packs.join("Soft.zip")).unwrap(), zipped("newer"));
        let old = dir.path().join("deleted files/Soft.zip");
        assert_eq!(fs::read(old).unwrap(), zipped("one"));
    }

    #[test]
    fn names_are_safe_everywhere() {
        assert_eq!(safe("§bFaithful 32x.zip"), "§bFaithful 32x.zip");
        assert_eq!(safe("..\\..\\a|b.zip"), "ab.zip");
        assert_eq!(safe("..zip"), "Pack.zip");
        assert_eq!(line("\u{1f319} Dark mode\nMore"), "Dark mode");
        assert_eq!(many(18_983_789), "19.0 million downloads");
        assert_eq!(many(12_045), "12,045 downloads");
    }
}
