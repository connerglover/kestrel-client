//! Minecraft 26.4.1, for the Rust build of it. Its files come from Mojang like those of 1.8.9,
//! and the build's own program, `horizon-prepare`, then turns them into what the build reads.
use crate::{
    AssetIndex, Download, Launch, Library, Progress, Result, begin,
    fetch::{Job, fetch},
    inside, list, others, parse, runtime, sounds,
};
use serde::Deserialize;
use std::{
    collections::BTreeMap,
    io::{BufRead, BufReader, Read},
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

const VERSION: &str = "26.4.1";
/// The same that the build's `research-lock.json` pins.
const VERSION_SHA1: &str = "2e78ccd27d8b41f8450ba452a9d47689ee544578";
const CLIENT_SHA1: &str = "c51ee711a01fe08367403248f57ab6be85b372ac";
const SERVER_SHA1: &str = "20079a472e74225dc17f924ae69eb7710b372f58";
/// Steps of the progress bar for the preparation, as fine as the bar can show.
const STEPS: u64 = 1000;

#[derive(Deserialize)]
struct Version {
    downloads: BTreeMap<String, Download>,
    libraries: Vec<Library>,
    #[serde(rename = "assetIndex")]
    assets: AssetIndex,
    #[serde(rename = "javaVersion")]
    java: Java,
}
#[derive(Deserialize)]
struct Java {
    component: String,
}

/// What `horizon-prepare` says while it works, one line at a time.
#[derive(Default, Deserialize)]
#[serde(default)]
struct Said {
    fraction: Option<f64>,
    error: Option<String>,
}

/// The files that the Rust build of 26.4.1 reads.
#[derive(Clone, Debug)]
pub struct Newer {
    resources: PathBuf,
}

/// Download whatever is missing below `root` and prepare it with the program in `tools`.
/// This can run again at any time.
pub fn install_newer(
    root: &Path,
    tools: &Path,
    progress: &(dyn Fn(Progress) + Sync),
) -> Result<Newer> {
    let place = root.join("versions").join(VERSION);
    let lists = place.join(format!("{VERSION}.json"));
    let from = Download {
        path: String::new(),
        sha1: VERSION_SHA1.into(),
        size: 0,
        url: format!("https://piston-meta.mojang.com/v1/packages/{VERSION_SHA1}/{VERSION}.json"),
    };
    let version: Version = parse(&list(&lists, &from)?)?;
    let mut jobs = Vec::new();
    let mut main = |name: &str, sha1: &str, file: String| -> Result<PathBuf> {
        let from = version.downloads.get(name).filter(|f| f.sha1 == sha1);
        let from = from.ok_or("The download list names a different game file.")?;
        let path = place.join(file);
        jobs.push(Job::new(path.clone(), from));
        Ok(path)
    };
    // Named the way other launchers name it, so that their copy can be used.
    let client = main("client", CLIENT_SHA1, format!("{VERSION}.jar"))?;
    let server = main("server", SERVER_SHA1, "server.jar".into())?;
    let libraries = root.join("libraries");
    for library in version.libraries.iter().filter(|l| l.wanted()) {
        if let Some(file) = &library.downloads.artifact {
            jobs.push(Job::new(inside(&libraries, &file.path)?, file));
        }
    }
    let assets = root.join("assets");
    sounds(&assets, &version.assets, &mut jobs)?;
    let home = root.join(&version.java.component);
    let java = runtime(&home, &version.java.component, "java", &mut jobs)?;
    jobs.sort_by(|a, b| a.path.cmp(&b.path));
    jobs.dedup_by(|a, b| a.path == b.path);
    // The download is the first half of the bar, and the preparation the second.
    fetch(&jobs, root, &others(), &|p| {
        progress(Progress {
            total: p.total * 2,
            ..p
        });
    })?;
    crate::runnable(&java)?;

    let resources = root.join("prepared").join(VERSION);
    let program = tools.join(format!("horizon-prepare{}", std::env::consts::EXE_SUFFIX));
    let command = |first: &str| {
        let mut command = Command::new(&program);
        command.arg(first).arg("--output").arg(&resources);
        command.stdin(Stdio::null());
        #[cfg(windows)]
        std::os::windows::process::CommandExt::creation_flags(&mut command, 0x0800_0000);
        command
    };
    let failed = |e: std::io::Error| format!("Could not prepare Minecraft {VERSION}. {e}");
    let checked = command("--check").output().map_err(failed)?;
    if !checked.status.success() {
        let mut command = command("--prepare");
        command.args(["--complete", "--progress", "json"]);
        for (name, path) in [
            ("--version-json", &lists),
            ("--client-jar", &client),
            ("--server-jar", &server),
            ("--libraries-dir", &libraries),
            ("--assets-dir", &assets),
        ] {
            command.arg(name).arg(path);
        }
        // Java's own folder, above `bin`.
        command.arg("--java-home");
        command.arg(java.ancestors().nth(2).unwrap_or(&home));
        prepare(command, progress)?;
    }
    Ok(Newer { resources })
}

/// Run the preparation and pass on how far it is.
fn prepare(mut command: Command, progress: &(dyn Fn(Progress) + Sync)) -> Result<()> {
    let failed = |e: String| format!("Could not prepare Minecraft {VERSION}. {e}");
    let mut child = command
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| failed(e.to_string()))?;
    // Read aside, or a full pipe would stop the program.
    let errors = child.stderr.take().map(|mut from| {
        std::thread::spawn(move || {
            let mut text = Vec::new();
            let _ = from.read_to_end(&mut text);
            String::from_utf8_lossy(&text).trim().to_string()
        })
    });
    let mut problem = None;
    let lines = child.stdout.take().map(BufReader::new);
    for line in lines.into_iter().flat_map(BufRead::lines) {
        let line = line.map_err(|e| failed(e.to_string()))?;
        let said: Said = serde_json::from_str(&line).unwrap_or_default();
        if let Some(part) = said.fraction {
            progress(Progress {
                done: STEPS + (part.clamp(0., 1.) * STEPS as f64) as u64,
                total: STEPS * 2,
                ..Progress::default()
            });
        }
        problem = said.error.or(problem);
    }
    let ended = child.wait().map_err(|e| failed(e.to_string()))?;
    let errors = errors.and_then(|e| e.join().ok()).unwrap_or_default();
    if ended.success() {
        return Ok(());
    }
    // The end of what it wrote says why.
    let last = errors.lines().last().unwrap_or_default().to_string();
    Err(failed(problem.unwrap_or(last)))
}

impl Newer {
    /// The build's own command, and the sign-in that it reads from its input. `addon` is the
    /// folder with Sparrow's plugins and looks, and `world` one to open at once.
    pub fn command(
        &self,
        program: &Path,
        launch: &Launch,
        world: Option<&str>,
    ) -> Result<(Command, String)> {
        let mut command = begin(program, launch)?;
        command.arg("--resources").arg(&self.resources);
        for name in ["--game-dir", "--home"] {
            command.arg(name).arg(launch.folder);
        }
        if let Some(addon) = &launch.addon {
            command.env("KESTREL_ADDON", addon);
        }
        let [width, height] = launch.size;
        if width > 0 && height > 0 {
            command.args(["--width", &width.to_string()]);
            command.args(["--height", &height.to_string()]);
        }
        if let Some(world) = world {
            command.args(["--quickPlaySingleplayer", world]);
        } else if let Some(address) = launch.server {
            command.args(["--quickPlayMultiplayer", address]);
        }
        let who = &launch.session;
        let Some(id) = &who.id else {
            command.args(["--name", &who.name]);
            return Ok((command, String::new()));
        };
        command.arg("--session-stdin");
        let session = serde_json::json!({
            "name": who.name, "uuid": id, "access_token": who.token, "user_type": "msa",
        });
        Ok((command, session.to_string()))
    }
}

/// Whether a program is that build, by its name.
pub fn is_newer(program: &Path) -> bool {
    // Not the stem: without ".exe", as on Mac and Linux, that would be "kestrel-26.4".
    program
        .file_name()
        .is_some_and(|n| n == "kestrel-26.4.1" || n == "kestrel-26.4.1.exe")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Session;

    #[test]
    fn the_sign_in_never_shows_in_the_command() {
        let folder = tempfile::tempdir().unwrap();
        let program = folder.path().join("kestrel-26.4.1.exe");
        assert!(is_newer(&program) && !is_newer(Path::new("mc189-client.exe")));
        assert!(is_newer(Path::new("26.4.1/kestrel-26.4.1")));
        let game = Newer {
            resources: "ready".into(),
        };
        let mut launch = Launch {
            folder: folder.path(),
            addon: Some("addon".into()),
            session: Session::signed("Robin_1", "0123", "not-a-real-session"),
            server: Some("summit.example"),
            java: Vec::new(),
            size: [0; 2],
        };
        let (command, input) = game.command(&program, &launch, None).unwrap();
        let text = format!("{command:?}");
        assert!(!text.contains("not-a-real-session") && !text.contains("--width"));
        assert!(text.contains("--session-stdin") && text.contains("summit.example"));
        let input: serde_json::Value = serde_json::from_str(&input).unwrap();
        assert_eq!(input["access_token"], "not-a-real-session");
        assert_eq!(
            (&input["name"], &input["uuid"]),
            (&"Robin_1".into(), &"0123".into())
        );
        // A world goes before a server.
        launch.size = [1280, 720];
        let (command, _) = game.command(&program, &launch, Some("My world")).unwrap();
        let args: Vec<_> = command.get_args().collect();
        assert!(
            args.windows(2)
                .any(|a| a == ["--quickPlaySingleplayer", "My world"])
        );
        assert!(!args.contains(&"summit.example".as_ref()));
        assert!(args.windows(2).any(|a| a == ["--height", "720"]));
    }

    #[test]
    fn what_the_preparation_says_is_understood() {
        let said = |t| serde_json::from_str::<Said>(t).unwrap_or_default();
        assert_eq!(said(r#"{"fraction":0.5}"#).fraction, Some(0.5));
        assert_eq!(said(r#"{"error":"No Java"}"#).error.unwrap(), "No Java");
        assert!(said(r#"{"message":"Hello"}"#).error.is_none());
        assert!(said("not a list").fraction.is_none());
    }
}
