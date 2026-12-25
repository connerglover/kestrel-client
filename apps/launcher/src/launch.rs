//! Starts a game build as its own process.
//!
//! Every build gets a small JSON file, named by the KESTREL_LAUNCH variable, with
//! the player, profile, plugins and server. Builds that don't read it still start.
use crate::{
    last::Last,
    library::{Build, Library, Result, check_program, write_whole},
};
use kestrel_account::{Account, Online, Problem};
use kestrel_stock::{Game, Launch, Session};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
};

/// How a game starts.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Way {
    /// The launcher's number of a server to join.
    pub server: Option<u64>,
    /// The folder of a world to open.
    pub world: Option<String>,
    /// Without plugins, for this game only.
    pub safe: bool,
}

pub struct Running {
    /// Taken by whoever waits for the game to close.
    pub child: Option<Child>,
    pub name: String,
    pub log: PathBuf,
    /// The game from Mojang, whose add-on tells how it ends.
    pub official: bool,
}

/// Split launch options on spaces. Double quotes keep a value together.
pub fn split(options: &str) -> Result<Vec<String>> {
    let (mut out, mut word, mut quoted, mut any) = (Vec::new(), String::new(), false, false);
    for c in options.chars() {
        match c {
            '"' => {
                quoted = !quoted;
                any = true;
            }
            c if c.is_whitespace() && !quoted => {
                if any {
                    out.push(std::mem::take(&mut word));
                    any = false;
                }
            }
            c => {
                word.push(c);
                any = true;
            }
        }
    }
    if quoted {
        return Err("Launch options are missing a closing quote.".into());
    }
    if any {
        out.push(word);
    }
    Ok(out)
}

/// Whether the original game starts without an account. Only while developing.
pub const GUESTS: bool = cfg!(feature = "unsigned");

/// Who plays the original game.
pub fn session(library: &Library) -> Result<Session> {
    if let Some(player) = &library.look.account
        && library.account().is_none_or(|a| a.id() != player.id)
    {
        let name = &player.name;
        return Err(format!(
            "This profile plays as {name}, who isn't signed in. Sign in as {name} or choose another account for the profile."
        ));
    }
    if let Some(a) = library.account() {
        return Ok(Session::signed(a.name(), a.id(), a.session()));
    }
    #[cfg(feature = "unsigned")]
    return Ok(Session::unsigned(&library.saved.player));
    #[cfg(not(feature = "unsigned"))]
    Err("Sign in with Microsoft to play Minecraft 1.8.9.".into())
}

/// What became of the saved sign-in just before playing.
pub enum Checked {
    /// It is fine, or there is none.
    Same,
    Renewed(Account),
    /// Microsoft can't be reached. Single player still works.
    Offline,
    /// The player has to sign in again.
    Ended(String),
    Failed(String),
}
pub fn check(account: Option<&Account>) -> Checked {
    let Some(account) = account.filter(|a| a.stale()) else {
        return Checked::Same;
    };
    match account.renew(&Online) {
        Ok(new) => Checked::Renewed(new),
        Err(Problem::Offline(_)) => Checked::Offline,
        Err(Problem::Ended(e)) => Checked::Ended(e),
        Err(e) => Checked::Failed(e.to_string()),
    }
}

/// Where the picture of an account's skin is kept. It is public, unlike the sign-in.
pub fn face(root: &Path, id: &str) -> PathBuf {
    root.join("faces").join(format!("{id}.png"))
}
/// Keep the skin of an account, for its face in the launcher.
pub fn keep_face(root: &Path, account: &Account) {
    let path = face(root, account.id());
    if let Some(skin) = account.skin()
        && fs::create_dir_all(root.join("faces")).is_ok()
    {
        // Without it the launcher shows a plain figure.
        let _ = write_whole(&path, &skin);
    }
}

/// Kestrel's add-on for the original game. It sits beside the launcher.
pub fn addon() -> Result<PathBuf> {
    let program = std::env::current_exe().map_err(|e| e.to_string())?;
    let beside = program.with_file_name("addon").join("kestrel.jar");
    #[cfg(feature = "unsigned")]
    if !beside.is_file() {
        let own = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../out/mod/addon/kestrel.jar"
        );
        let own = std::path::absolute(own).map_err(|e| e.to_string())?;
        if own.is_file() {
            return Ok(own);
        }
    }
    if !beside.is_file() {
        return Err(format!(
            "{} is missing. Install Kestrel again.",
            beside.display()
        ));
    }
    Ok(beside)
}

/// Start the original game after it was downloaded and checked.
pub fn start_official(library: &Library, build: &Build, game: &Game, way: &Way) -> Result<Running> {
    let address = way.server.and_then(|id| library.server(id));
    let session = session(library)?;
    library.check_out()?;
    let command = game.command(&Launch {
        folder: &library.play_folder(),
        addon: Some(addon()?),
        session,
        server: address.map(|s| &*s.address),
    })?;
    Last::begin(&library.root, library.profile().0, build.id, way.safe)?;
    begin(library, build, command, way).inspect_err(|_| {
        // It never started, so it can't have crashed.
        let _ = Last::read(&library.root).end(&library.root, None);
    })
}

pub fn start(library: &Library, way: &Way) -> Result<Running> {
    let build = library.build().ok_or("Add a game build first.")?;
    check_program(&build.program)?;
    // Fill values in after splitting, so a name can never add an option.
    let address = way.server.and_then(|id| library.server(id));
    let address = address.map_or("", |s| &s.address);
    let args = split(&build.options)?.into_iter().map(|a| {
        a.replace("{player}", library.player())
            .replace("{profile}", library.profile().1)
            .replace("{server}", address)
    });
    let mut command = Command::new(&build.program);
    command
        .args(args)
        .current_dir(build.program.parent().unwrap_or(&library.root));
    begin(library, build, command, way)
}

/// Where a build's last game wrote what happened.
pub fn log(library: &Library, build: u64) -> PathBuf {
    library.root.join("logs").join(format!("build-{build}.log"))
}

/// Write down the launch details and start the process.
fn begin(library: &Library, build: &Build, mut command: Command, way: &Way) -> Result<Running> {
    let safe = way.safe;
    let server = match way.server {
        Some(id) => Some(library.server(id).ok_or("That server was removed.")?),
        None => None,
    };
    let (profile_id, profile) = library.profile();
    let player = library.player();
    let details = serde_json::json!({
        "schema": 1,
        "player": player,
        "profile": {"id": profile_id, "name": profile, "folder": library.own_folder()},
        "safe": safe,
        "plugins": if safe { Vec::new() } else { library.active_plugins() },
        "theme": crate::themes::location(&library.root, &library.look.theme),
        "server": server.map(|s| serde_json::json!({"name": s.name, "address": s.address})),
        "world": way.world,
    });
    let failed = |e: std::io::Error| format!("Could not prepare the launch. {e}");
    let file = library.root.join("launch.json");
    write_whole(&file, details.to_string().as_bytes()).map_err(failed)?;
    let logs = library.root.join("logs");
    fs::create_dir_all(&logs).map_err(failed)?;
    let log = log(library, build.id);
    let mut output = fs::File::create(&log).map_err(failed)?;
    command.env("KESTREL_LAUNCH", &file);
    if build.terminal {
        // The game reads and prints here, so there is nothing to log.
        writeln!(output, "{} ran in its own terminal.", build.name).map_err(failed)?;
    } else {
        let errors = output.try_clone().map_err(failed)?;
        command.stdin(Stdio::null()).stdout(output).stderr(errors);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const NEW_CONSOLE: u32 = 0x10;
        const NO_CONSOLE: u32 = 0x0800_0000;
        // A little before other programs, so that their work doesn't make the game stutter.
        const ABOVE_NORMAL: u32 = 0x8000;
        command.creation_flags(
            ABOVE_NORMAL
                | if build.terminal {
                    NEW_CONSOLE
                } else {
                    NO_CONSOLE
                },
        );
    }
    let child = command
        .spawn()
        .map_err(|e| format!("Could not start {}. {e}", build.name))?;
    Ok(Running {
        child: Some(child),
        name: build.name.clone(),
        log,
        official: build.official,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn options_split_like_a_shell_would() {
        assert_eq!(split("").unwrap(), Vec::<String>::new());
        assert_eq!(
            split(r#"--a  "two words" --b="x y" """#).unwrap(),
            ["--a", "two words", "--b=x y", ""]
        );
        assert!(split("\"open").is_err());
    }

    /// Uses this test program as the game build.
    #[test]
    fn a_build_receives_its_details_and_options() {
        let dir = tempfile::tempdir().unwrap();
        let (mut lib, _) = Library::open(dir.path()).unwrap();
        lib.add_build(&std::env::current_exe().unwrap()).unwrap();
        lib.apply("server_add", &["Summit".into(), "summit.example".into()])
            .unwrap();
        // --list prints matching test names. The profile name is one argument.
        lib.apply("profile_add", &["a_build receives".into()])
            .unwrap();
        let id = lib.saved.build.unwrap() as f64;
        let options = "--list a_build_receives {profile}";
        lib.apply("build_options", &[id.into(), options.into()])
            .unwrap();
        let mut run = start(
            &lib,
            &Way {
                server: Some(lib.saved.servers[0].id),
                world: Some("Valley".into()),
                safe: true,
            },
        )
        .unwrap();
        assert!(run.child.take().unwrap().wait().unwrap().success());
        let log = fs::read_to_string(run.log).unwrap();
        assert!(
            log.contains("a_build_receives_its_details_and_options"),
            "{log}"
        );
        let details = fs::read(dir.path().join("launch.json")).unwrap();
        let details: serde_json::Value = serde_json::from_slice(&details).unwrap();
        assert_eq!(details["server"]["address"], "summit.example");
        assert_eq!(details["profile"]["name"], "a_build receives");
        assert_eq!(details["safe"], true);
        assert_eq!(details["world"], "Valley");
        let folder = details["profile"]["folder"].as_str().unwrap();
        assert!(std::path::Path::new(folder).join("profile.json").is_file());
    }
}
