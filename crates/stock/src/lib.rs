//! The original Minecraft 1.8.9, downloaded from Mojang on the player's computer.
//!
//! Kestrel ships none of these files. Every file is checked against Mojang's
//! checksums and stays unmodified on disk. The add-on changes classes in
//! memory while the game starts.
mod fetch;
mod newer;
mod news;
mod run;

pub use fetch::{page, share_log};
pub use newer::{Newer, install_newer, is_newer};
pub use news::{Story, news, old_news};
pub use run::{Launch, Session};

use fetch::{Job, fetch, get, sha1_of};
use run::begin;
use serde::Deserialize;
use std::{
    collections::BTreeMap,
    fs,
    path::{Component, Path, PathBuf},
};

pub type Result<T> = std::result::Result<T, String>;

const VERSION: &str = "1.8.9";
const VERSION_URL: &str = "https://piston-meta.mojang.com/v1/packages/d546f1707a3f2b7d034eece5ea2e311eda875787/1.8.9.json";
const VERSION_SHA1: &str = "d546f1707a3f2b7d034eece5ea2e311eda875787";
const CLIENT_SHA1: &str = "3870888a6c3d349d3771a3e9d16c9bf5e076b908";
const RUNTIMES: &str = "https://piston-meta.mojang.com/v1/products/java-runtime/2ec0cc96c44e5a76b9c8b7c39df7210883d12871/all.json";
const ASSETS: &str = "https://resources.download.minecraft.net";

const SYSTEM: &str = if cfg!(windows) {
    "windows"
} else if cfg!(target_os = "macos") {
    "osx"
} else {
    "linux"
};
const RUNTIME: &str = if cfg!(windows) {
    "windows-x64"
} else if cfg!(target_os = "macos") {
    "mac-os"
} else {
    "linux"
};

/// Mojang has nothing of this version for Apple's processors, so there these come from
/// elsewhere. The checksums pin what was looked at.
const APPLE: bool = cfg!(all(target_os = "macos", target_arch = "aarch64"));
const APPLE_JAVA: &str = "zulu8.98.0.201-ca-jre8.0.514-macosx_aarch64";
/// Azul's Java 8. The name is its download's too.
fn apple_java() -> Download {
    Download {
        path: String::new(),
        sha1: "4fc56bd4f5e5cb10e9f0aa21f2b07e64569b36d8".into(),
        size: 40_356_165,
        url: format!("https://cdn.azul.com/zulu/bin/{APPLE_JAVA}.zip"),
    }
}
/// The game's library for the window, input and sound, the same build that Prism Launcher uses.
fn apple_window() -> Download {
    const BUILD: &str =
        "https://github.com/MinecraftMachina/lwjgl/releases/download/2.9.4-20150209-mmachina.2";
    Download {
        path: "org/lwjgl/lwjgl/lwjgl-platform/lwjgl-platform-natives-osx-arm64.jar".into(),
        sha1: "eff546c0b319d6ffc7a835652124c18089c67f36".into(),
        size: 488_316,
        url: format!("{BUILD}/lwjgl-platform-2.9.4-nightly-20150209-natives-osx.jar"),
    }
}

/// How far the download is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Progress {
    pub done: u64,
    pub total: u64,
    /// Something really came from Mojang, and wasn't here already.
    pub online: bool,
    /// The same for the parts from Azul and GitHub.
    pub apple: bool,
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct Download {
    #[serde(default)]
    path: String,
    sha1: String,
    size: u64,
    url: String,
}
#[derive(Deserialize)]
struct Version {
    downloads: BTreeMap<String, Download>,
    libraries: Vec<Library>,
    #[serde(rename = "assetIndex")]
    assets: AssetIndex,
    logging: Logging,
}
#[derive(Deserialize)]
struct AssetIndex {
    id: String,
    #[serde(flatten)]
    file: Download,
}
#[derive(Deserialize)]
struct Logging {
    client: LogConfig,
}
#[derive(Deserialize)]
struct LogConfig {
    file: LogFile,
}
#[derive(Deserialize)]
struct LogFile {
    id: String,
    #[serde(flatten)]
    file: Download,
}
#[derive(Deserialize)]
struct Library {
    downloads: LibraryFiles,
    #[serde(default)]
    natives: BTreeMap<String, String>,
    rules: Option<Vec<Rule>>,
}
#[derive(Deserialize)]
struct LibraryFiles {
    artifact: Option<Download>,
    #[serde(default)]
    classifiers: BTreeMap<String, Download>,
}
#[derive(Deserialize)]
struct Rule {
    action: String,
    os: Option<RuleSystem>,
}
#[derive(Deserialize)]
struct RuleSystem {
    name: String,
}
#[derive(Deserialize)]
struct Assets {
    objects: BTreeMap<String, Asset>,
}
#[derive(Deserialize)]
struct Asset {
    hash: String,
    size: u64,
}
#[derive(Deserialize)]
struct Runtime {
    manifest: Download,
}
#[derive(Deserialize)]
struct RuntimeFiles {
    files: BTreeMap<String, RuntimeFile>,
}
#[derive(Deserialize)]
struct RuntimeFile {
    #[serde(rename = "type")]
    kind: String,
    downloads: Option<BTreeMap<String, Download>>,
}

impl Library {
    fn wanted(&self) -> bool {
        let Some(rules) = &self.rules else {
            return true;
        };
        let mut allowed = false;
        for rule in rules {
            if rule.os.as_ref().is_none_or(|os| os.name == SYSTEM) {
                allowed = rule.action == "allow";
            }
        }
        allowed
    }
}

/// A complete, checked copy of the game.
#[derive(Clone, Debug)]
pub struct Game {
    pub java: PathBuf,
    pub(crate) classpath: Vec<PathBuf>,
    pub(crate) natives: PathBuf,
    pub(crate) assets: PathBuf,
    pub(crate) index: String,
    pub(crate) logging: PathBuf,
}

/// Join a relative path from a downloaded list, refusing any that lead elsewhere
/// on any system.
fn inside(root: &Path, path: &str) -> Result<PathBuf> {
    let drive = path.contains(':');
    let path = Path::new(path);
    let plain = path.components().all(|c| matches!(c, Component::Normal(_)));
    if !plain || drive || path.as_os_str().is_empty() {
        return Err("The download list has an unexpected file path.".into());
    }
    Ok(root.join(path))
}

fn parse<T: for<'a> Deserialize<'a>>(bytes: &[u8]) -> Result<T> {
    serde_json::from_slice(bytes).map_err(|e| format!("A download list could not be read. {e}"))
}

/// Read a small list, from disk if an intact copy is there.
fn list(path: &Path, from: &Download) -> Result<Vec<u8>> {
    if let Ok(bytes) = fs::read(path)
        && sha1_of(&bytes) == from.sha1
    {
        return Ok(bytes);
    }
    let bytes = get(&from.url, from.size.max(1 << 20))?;
    if sha1_of(&bytes) != from.sha1 {
        return Err("A download list arrived damaged. Try again.".into());
    }
    fetch::store(path, &bytes)?;
    Ok(bytes)
}

/// Download whatever is missing or damaged below `root`. This can run again at any time.
pub fn install(root: &Path, progress: &(dyn Fn(Progress) + Sync)) -> Result<Game> {
    let version = Download {
        path: String::new(),
        sha1: VERSION_SHA1.into(),
        size: 0,
        url: VERSION_URL.into(),
    };
    let place = root.join("versions").join(VERSION);
    let version: Version = parse(&list(&place.join("1.8.9.json"), &version)?)?;
    let client = version.downloads.get("client");
    let client = client.ok_or("The download list has no game file.")?;
    if client.sha1 != CLIENT_SHA1 {
        return Err("The download list names a different game file.".into());
    }
    let jar = place.join("client.jar");
    let mut jobs = vec![Job::new(jar.clone(), client)];

    let libraries = root.join("libraries");
    let (mut classpath, mut packed) = (Vec::new(), Vec::new());
    for library in version.libraries.iter().filter(|l| l.wanted()) {
        if let Some(file) = &library.downloads.artifact {
            let path = inside(&libraries, &file.path)?;
            jobs.push(Job::new(path.clone(), file));
            classpath.push(path);
        }
        if let Some(name) = library.natives.get(SYSTEM).filter(|_| !APPLE) {
            let name = name.replace("${arch}", "64");
            if let Some(file) = library.downloads.classifiers.get(&name) {
                let path = inside(&libraries, &file.path)?;
                jobs.push(Job::new(path.clone(), file));
                packed.push(path);
            }
        }
    }
    classpath.push(jar);
    if APPLE {
        let file = apple_window();
        let path = inside(&libraries, &file.path)?;
        jobs.push(Job::new(path.clone(), &file));
        packed.push(path);
    }

    let assets = root.join("assets");
    let index = &version.assets;
    sounds(&assets, index, &mut jobs)?;
    // This file also closes a known hole in the logging library of old versions.
    let log = &version.logging.client.file;
    let logging = inside(&assets.join("log_configs"), &log.id)?;
    jobs.push(Job::new(logging.clone(), &log.file));

    let home = root.join("java");
    let zip = home.join(format!("{APPLE_JAVA}.zip"));
    let java = if APPLE {
        jobs.push(Job::new(zip.clone(), &apple_java()));
        home.join(APPLE_JAVA).join("Contents/Home/bin/java")
    } else {
        // Without a terminal of its own.
        let program = if cfg!(windows) { "javaw" } else { "java" };
        runtime(&home, "jre-legacy", program, &mut jobs)?
    };
    jobs.sort_by(|a, b| a.path.cmp(&b.path));
    jobs.dedup_by(|a, b| a.path == b.path);
    fetch(&jobs, root, &others(), progress)?;

    if APPLE {
        unpack(&zip, &home)?;
    }
    // Java made for the other processor can't use these.
    let natives = if APPLE { "1.8.9-arm64" } else { VERSION };
    let natives = root.join("natives").join(natives);
    for file in packed {
        unpack(&file, &natives)?;
    }
    runnable(&java)?;
    let logging = quiet(&logging, root)?;
    Ok(Game {
        java,
        classpath,
        natives,
        assets,
        index: index.id.clone(),
        logging,
    })
}

/// The game's sounds and languages, which every version names in a list.
fn sounds(assets: &Path, index: &AssetIndex, jobs: &mut Vec<Job>) -> Result<()> {
    let place = inside(&assets.join("indexes"), &format!("{}.json", index.id))?;
    let objects: Assets = parse(&list(&place, &index.file)?)?;
    for asset in objects.objects.values() {
        let hash = &asset.hash;
        if hash.len() != 40 || !hash.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err("The sound list has an unexpected file name.".into());
        }
        let path = format!("{}/{hash}", &hash[..2]);
        let file = Download {
            url: format!("{ASSETS}/{path}"),
            path,
            sha1: hash.clone(),
            size: asset.size,
        };
        jobs.push(Job::new(assets.join("objects").join(&file.path), &file));
    }
    Ok(())
}

/// This version writes the player's session to its log, where anyone who gets the
/// log could use it. Leave that line out.
fn quiet(mojang: &Path, root: &Path) -> Result<PathBuf> {
    let failed = |e: std::io::Error| format!("Could not prepare the game's log. {e}");
    let text = fs::read_to_string(mojang).map_err(failed)?;
    let own = root.join("log.xml");
    let text = without_session(&text)?;
    // Another game may be reading it, and then Windows doesn't let it be replaced.
    if fs::read(&own).ok().as_deref() != Some(text.as_bytes()) {
        fetch::store(&own, text.as_bytes())?;
    }
    Ok(own)
}
fn without_session(text: &str) -> Result<String> {
    const LIST: &str = "<filters>";
    if text.matches(LIST).count() != 1 {
        return Err("Mojang changed how the game writes its log.".into());
    }
    let rule =
        r#"<RegexFilter regex="(?s).*Session ID is.*" onMatch="DENY" onMismatch="NEUTRAL"/>"#;
    let text = text.replace(LIST, &format!("{LIST}\n                {rule}"));
    // Write on a thread of its own, so that a busy chat doesn't hold up the game.
    let shown = r#"<AppenderRef ref="SysOut"/>"#;
    let kept = r#"<AppenderRef ref="File"/>"#;
    if text.matches(shown).count() == 1 && text.matches(kept).count() == 1 {
        let both = format!("<Async name=\"Aside\">{shown}{kept}</Async>\n    </Appenders>");
        let text = text
            .replace(kept, "")
            .replace(shown, r#"<AppenderRef ref="Aside"/>"#);
        return Ok(text.replace("</Appenders>", &both));
    }
    Ok(text)
}

/// Folders of other launchers that keep the same files in the same places.
fn others() -> Vec<PathBuf> {
    let (base, own) = if cfg!(windows) {
        ("APPDATA", ".minecraft")
    } else if cfg!(target_os = "macos") {
        ("HOME", "Library/Application Support/minecraft")
    } else {
        ("HOME", ".minecraft")
    };
    let Some(base) = std::env::var_os(base).map(PathBuf::from) else {
        return Vec::new();
    };
    vec![base.join(own), base.join("PrismLauncher")]
}

/// A downloaded file isn't a program yet on a Mac and on Linux.
#[cfg_attr(windows, allow(unused_variables, clippy::unnecessary_wraps))]
fn runnable(program: &Path) -> Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(program, fs::Permissions::from_mode(0o755))
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Mojang's build of the Java that a version of the game was made for. `program` is the file in
/// its `bin` to find.
fn runtime(home: &Path, component: &str, program: &str, jobs: &mut Vec<Job>) -> Result<PathBuf> {
    let known = home.join("runtime.json");
    let find = || -> Result<Download> {
        let mut all: BTreeMap<String, BTreeMap<String, Vec<Runtime>>> =
            parse(&get(RUNTIMES, 4 << 20)?)?;
        let list = all.remove(RUNTIME).and_then(|mut r| r.remove(component));
        let first = list.and_then(|l| l.into_iter().next());
        Ok(first.ok_or("Mojang has no Java for this system.")?.manifest)
    };
    // The manifest on disk still works offline, once every file was fetched.
    let bytes = match find() {
        Ok(from) => list(&known, &from)?,
        Err(e) => fs::read(&known).map_err(|_| e)?,
    };
    let files: RuntimeFiles = parse(&bytes)?;
    let end = format!("bin/{program}{}", std::env::consts::EXE_SUFFIX);
    let mut java = None;
    for (path, file) in &files.files {
        if file.kind != "file" {
            continue;
        }
        let Some(raw) = file.downloads.as_ref().and_then(|d| d.get("raw")) else {
            continue;
        };
        let place = inside(home, path)?;
        if path.ends_with(&end)
            && java
                .as_ref()
                .is_none_or(|j: &PathBuf| j.as_os_str().len() > place.as_os_str().len())
        {
            java = Some(place.clone());
        }
        jobs.push(Job::new(place, raw));
    }
    java.ok_or_else(|| "The Java download is missing its program.".into())
}

fn unpack(file: &Path, to: &Path) -> Result<()> {
    let failed = |e: String| format!("Could not unpack {}. {e}", file.display());
    let source = fs::File::open(file).map_err(|e| failed(e.to_string()))?;
    let mut zip = zip::ZipArchive::new(source).map_err(|e| failed(e.to_string()))?;
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i).map_err(|e| failed(e.to_string()))?;
        let name = entry.name().map_err(|e| failed(e.to_string()))?.to_string();
        if !entry.is_file() || name.starts_with("META-INF") {
            continue;
        }
        let place = inside(to, &name)?;
        if fs::metadata(&place).is_ok_and(|m| m.len() == entry.size()) {
            continue;
        }
        let mut bytes = Vec::new();
        std::io::Read::read_to_end(&mut entry, &mut bytes).map_err(|e| failed(e.to_string()))?;
        fetch::store(&place, &bytes)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parts_for_apples_processors_come_from_known_servers() {
        for file in [apple_java(), apple_window()] {
            assert!(fetch::allowed(&file.url) && file.sha1.len() == 40);
        }
        assert!(apple_java().url.contains(APPLE_JAVA));
    }

    #[test]
    fn listed_paths_stay_inside_their_folder() {
        let root = Path::new("root");
        assert!(inside(root, "a/b.jar").is_ok());
        for bad in ["", "../b", "/b", "a/../../b", "C:/b", "."] {
            assert!(inside(root, bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn the_log_leaves_the_session_out() {
        let mojang = "<filters>\n<MarkerFilter/>\n</filters>";
        let text = without_session(mojang).unwrap();
        assert!(text.contains("Session ID is") && text.contains("<MarkerFilter/>"));
        assert!(text.find("Session ID").unwrap() < text.find("<MarkerFilter").unwrap());
        assert!(without_session("<Root/>").is_err());
        // Mojang's two ways out both go through one that writes on its own thread.
        let mojang = r#"<Appenders></Appenders><filters></filters><AppenderRef ref="SysOut"/><AppenderRef ref="File"/>"#;
        let text = without_session(mojang).unwrap();
        let (made, used) = text.split_once("</Appenders>").unwrap();
        assert!(made.contains(r#"ref="SysOut""#) && made.contains(r#"ref="File""#));
        assert_eq!(used.matches("AppenderRef").count(), 1);
    }

    #[test]
    fn a_log_in_use_does_not_stop_the_next_game() {
        let root = tempfile::tempdir().unwrap();
        let mojang = root.path().join("mojang.xml");
        fs::write(&mojang, "<filters></filters>").unwrap();
        let own = quiet(&mojang, root.path()).unwrap();
        let lock = |on| {
            let mut may = fs::metadata(&own).unwrap().permissions();
            may.set_readonly(on);
            fs::set_permissions(&own, may).unwrap();
        };
        // Windows refuses to replace such a file, as it does one that is being read.
        lock(true);
        let again = quiet(&mojang, root.path());
        lock(false);
        assert_eq!(again.unwrap(), own);
        fs::write(&own, "old").unwrap();
        quiet(&mojang, root.path()).unwrap();
        assert!(fs::read_to_string(&own).unwrap().contains("Session ID"));
    }

    #[test]
    fn library_rules_follow_the_last_match() {
        let library = |rules: &str| -> Library {
            parse(format!(r#"{{"downloads":{{}},"rules":{rules}}}"#).as_bytes()).unwrap()
        };
        assert!(library(r#"[{"action":"allow"}]"#).wanted());
        let other =
            format!(r#"[{{"action":"allow"}},{{"action":"disallow","os":{{"name":"{SYSTEM}"}}}}]"#);
        assert!(!library(&other).wanted());
        assert!(!library(r#"[{"action":"allow","os":{"name":"none"}}]"#).wanted());
    }
}
