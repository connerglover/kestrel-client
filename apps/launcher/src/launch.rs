//! Starts a game build as its own process.
//!
//! Every build gets a small JSON file, named by the KESTREL_LAUNCH variable, with
//! the player, profile, plugins and server. Builds that don't read it still start.
use crate::{
    last::Last,
    library::{Build, Library, Result, check_program, write_whole},
};
use kestrel_account::{Account, Online, Problem};
use kestrel_stock::{Game, Launch, Newer, Session};
use std::{
    fs,
    io::Write,
    path::PathBuf,
    process::{Child, Command, Stdio},
};

/// Minecraft's files, complete and checked.
pub enum Ready {
    Old(Game),
    Newer(Newer),
}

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
    /// What started it, without the sign-in, to show the player.
    pub command: String,
    /// How much memory Java got, such as `2048M`.
    pub memory: String,
}

/// A command as text. The sign-in and the long list of libraries are left out.
fn told(command: &Command) -> (String, String) {
    let mut out = command.get_program().to_string_lossy().into_owned();
    let (mut memory, mut before) = (String::new(), String::new());
    for arg in command.get_args().map(|a| a.to_string_lossy()) {
        if let Some(most) = arg.strip_prefix("-Xmx") {
            memory = most.into();
        }
        let hidden = |a: &str| matches!(a, "--accessToken" | "--uuid");
        match &*before {
            "-cp" => out += " (libraries)",
            _ if hidden(&arg) || hidden(&before) => {}
            _ => out += &format!(" {arg}"),
        }
        before = arg.into_owned();
    }
    (out, memory)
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
    Err("Sign in with Microsoft to play Minecraft.".into())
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

/// Kestrel's add-on for the original game. It sits beside the launcher, or where an app
/// of a Mac keeps what isn't a program.
pub fn addon() -> Result<PathBuf> {
    let program = std::env::current_exe().map_err(|e| e.to_string())?;
    let beside = match crate::installed::kind() {
        crate::installed::Kind::Mac => program.with_file_name("../Resources/addon"),
        _ => program.with_file_name("addon"),
    };
    let beside = beside.join("kestrel.jar");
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
        java: library.saved.start.java(library.automatic_memory())?,
        size: library.saved.start.size,
    })?;
    let command = library.saved.start.dress(command)?;
    Last::begin(&library.root, library.profile().0, build.id, way.safe)?;
    begin(library, build, command, way, None).inspect_err(|_| {
        // It never started, so it can't have crashed.
        let _ = Last::read(&library.root).end(&library.root, &log(library, build.id), None);
    })
}

/// Start the Rust port with the player's account, after Minecraft's files were checked.
pub fn start_port(library: &Library, build: &Build, game: &Game, way: &Way) -> Result<Running> {
    check_program(&build.program)?;
    let address = way.server.and_then(|id| library.server(id));
    let (mut command, token) = game.port(
        &build.program,
        &Launch {
            folder: &library.port_folder(),
            addon: None,
            session: session(library)?,
            server: address.map(|s| &*s.address),
            java: Vec::new(),
            size: library.saved.start.size,
        },
    )?;
    command.args(options(library, build, way)?);
    let command = library.saved.start.dress(command)?;
    begin(library, build, command, way, Some(token))
}

/// Start Minecraft 26.4.1 after its files were downloaded and prepared.
pub fn start_newer(library: &Library, build: &Build, game: &Newer, way: &Way) -> Result<Running> {
    check_program(&build.program)?;
    let address = way.server.and_then(|id| library.server(id));
    let addon = addon()?.parent().map(Into::into);
    let (mut command, token) = game.command(
        &build.program,
        &Launch {
            folder: &library.newer_folder(),
            addon,
            session: session(library)?,
            server: address.map(|s| &*s.address),
            java: Vec::new(),
            size: library.saved.start.size,
        },
        way.world.as_deref(),
    )?;
    command.args(options(library, build, way)?);
    let command = library.saved.start.dress(command)?;
    begin(library, build, command, way, Some(token))
}

/// The options that the player wrote for a build.
fn options(library: &Library, build: &Build, way: &Way) -> Result<Vec<String>> {
    // Fill values in after splitting, so a name can never add an option.
    let address = way.server.and_then(|id| library.server(id));
    let address = address.map_or("", |s| &s.address);
    let fill = |a: String| {
        a.replace("{player}", library.player())
            .replace("{profile}", library.profile().1)
            .replace("{server}", address)
    };
    Ok(split(&build.options)?.into_iter().map(fill).collect())
}

pub fn start(library: &Library, way: &Way) -> Result<Running> {
    let build = library.build().ok_or("Add a game build first.")?;
    check_program(&build.program)?;
    let mut command = Command::new(&build.program);
    command
        .args(options(library, build, way)?)
        .current_dir(build.program.parent().unwrap_or(&library.root));
    begin(library, build, command, way, None)
}

/// Where a build's last game wrote what happened.
pub fn log(library: &Library, build: u64) -> PathBuf {
    library.root.join("logs").join(format!("build-{build}.log"))
}

/// Write down the launch details and start the process, which can read `token`.
fn begin(
    library: &Library,
    build: &Build,
    mut command: Command,
    way: &Way,
    token: Option<String>,
) -> Result<Running> {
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
    if token.is_some() {
        command.stdin(Stdio::piped());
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
    #[cfg(unix)]
    if !build.terminal {
        // So a frozen game can be ended together with a program around it.
        std::os::unix::process::CommandExt::process_group(&mut command, 0);
    }
    let (told, memory) = told(&command);
    let mut child = command
        .spawn()
        .map_err(|e| format!("Could not start {}. {e}", build.name))?;
    if let (Some(token), Some(mut input)) = (token, child.stdin.take()) {
        // A program that never reads would hold up the launcher. If it closed, its code tells.
        std::thread::spawn(move || drop(writeln!(input, "{token}")));
    }
    Ok(Running {
        child: Some(child),
        name: build.name.clone(),
        log,
        official: build.official,
        command: told,
        memory,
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

    #[test]
    fn the_command_is_told_without_the_sign_in() {
        let mut c = Command::new("java");
        c.args(["-Xmx2G", "-Xmx3072M", "-cp", "a:b", "Main"]);
        c.args(["--username", "Player", "--accessToken", "top.secret"]);
        c.args(["--userType", "msa", "--uuid", "1234"]);
        let (text, memory) = told(&c);
        assert_eq!(
            text,
            "java -Xmx2G -Xmx3072M -cp (libraries) Main --username Player --userType msa"
        );
        assert_eq!(memory, "3072M");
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
