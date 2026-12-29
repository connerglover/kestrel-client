use crate::{Game, Result, VERSION};
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

/// Who plays. Without the `unsigned` feature, only a signed-in player can.
#[derive(Clone)]
pub struct Session {
    pub(crate) name: String,
    pub(crate) id: Option<String>,
    pub(crate) token: String,
    kind: &'static str,
}
impl Session {
    /// Someone who signed in and owns the game.
    pub fn signed(name: &str, id: &str, token: &str) -> Self {
        Self {
            name: name.into(),
            id: Some(id.into()),
            token: token.into(),
            kind: "mojang",
        }
    }
    /// Development only. Works in single player, and signed-in servers refuse it.
    #[cfg(feature = "unsigned")]
    pub fn unsigned(name: &str) -> Self {
        Self {
            name: name.into(),
            id: None,
            token: "0".into(),
            kind: "legacy",
        }
    }
}

pub struct Launch<'a> {
    /// The player's own worlds, options and screenshots.
    pub folder: &'a Path,
    /// Kestrel's add-on, or none for the plain game.
    pub addon: Option<PathBuf>,
    pub session: Session,
    pub server: Option<&'a str>,
    /// More options for Java. They come after Kestrel's own.
    pub java: Vec<String>,
    /// The window's size, or zeros for Minecraft's own.
    pub size: [u32; 2],
}

impl Game {
    pub fn command(&self, launch: &Launch) -> Result<Command> {
        let mut command = begin(&self.java, launch)?;
        if let Some(addon) = &launch.addon {
            let mut agent = std::ffi::OsString::from("-javaagent:");
            agent.push(addon);
            command.arg(agent);
        }
        let classpath = std::env::join_paths(&self.classpath)
            .map_err(|_| "The game folder's path has a character Java can't use.")?;
        let setting = |name: &str, value: &Path| {
            let mut arg = std::ffi::OsString::from(name);
            arg.push(value);
            arg
        };
        command.arg("-Xmx2G");
        // Java refuses to start with two ways to free memory.
        let own = |o: &String| o.starts_with("-XX:+Use") && o.ends_with("GC");
        if !launch.java.iter().any(own) {
            command.args(["-XX:+UseG1GC", "-XX:MaxGCPauseMillis=20"]);
        }
        command
            .args(&launch.java)
            .arg(setting("-Djava.library.path=", &self.natives))
            .arg(setting("-Dlog4j.configurationFile=", &self.logging))
            .arg("-Dlog4j2.formatMsgNoLookups=true")
            .arg("-cp")
            .arg(classpath)
            .arg("net.minecraft.client.main.Main");
        self.arguments(&mut command, launch, &launch.session.token);
        Ok(command)
    }
    /// The same for the Rust client, which reads the session from its input, since
    /// everybody can read the arguments of a program. Returns that session too.
    pub fn port(&self, program: &Path, launch: &Launch) -> Result<(Command, String)> {
        let mut command = begin(program, launch)?;
        self.arguments(&mut command, launch, "-");
        let jar = self
            .classpath
            .last()
            .ok_or("Minecraft's file is missing.")?;
        command.arg("--clientJar").arg(jar);
        Ok((command, launch.session.token.clone()))
    }
    /// What Minecraft itself reads.
    fn arguments(&self, command: &mut Command, launch: &Launch, token: &str) {
        command
            .args(["--version", VERSION, "--gameDir"])
            .arg(launch.folder)
            .arg("--assetsDir")
            .arg(&self.assets)
            .args(["--assetIndex", &self.index, "--userProperties", "{}"]);
        let who = &launch.session;
        command.args(["--username", &who.name, "--accessToken", token]);
        command.args(["--userType", who.kind]);
        if let Some(id) = &who.id {
            command.args(["--uuid", id]);
        }
        let [width, height] = launch.size;
        if width > 0 && height > 0 {
            command.args(["--width", &width.to_string()]);
            command.args(["--height", &height.to_string()]);
        }
        if let Some(address) = launch.server {
            let (host, port) = address.rsplit_once(':').unwrap_or((address, "25565"));
            command.args(["--server", host, "--port", port]);
        }
    }
}
pub(crate) fn begin(program: &Path, launch: &Launch) -> Result<Command> {
    fs::create_dir_all(launch.folder)
        .map_err(|e| format!("Could not prepare the game folder. {e}"))?;
    let mut command = Command::new(program);
    command.current_dir(launch.folder);
    Ok(command)
}

#[test]
fn only_java_gets_the_session_as_an_argument() {
    let folder = tempfile::tempdir().unwrap();
    let game = Game {
        java: "java".into(),
        classpath: vec!["library.jar".into(), "client.jar".into()],
        natives: "natives".into(),
        assets: "assets".into(),
        index: "1.8".into(),
        logging: "log.xml".into(),
    };
    let launch = Launch {
        folder: folder.path(),
        addon: None,
        session: Session::signed("Player", "0123", "top.secret"),
        server: Some("example.org"),
        java: vec!["-Xmx3G".into()],
        size: [0, 0],
    };
    let told = |c: &Command| {
        c.get_args()
            .map(|a| a.to_string_lossy().into())
            .collect::<Vec<String>>()
    };
    let java = told(&game.command(&launch).unwrap());
    assert!(java.join(" ").contains("--accessToken top.secret"));
    let (port, session) = game.port(Path::new("port.exe"), &launch).unwrap();
    let port = told(&port);
    assert_eq!(session, "top.secret");
    assert!(!port.join(" ").contains("secret"), "{port:?}");
    // Everything after Java's own options is the same.
    let from = java.iter().position(|a| a == "--version").unwrap();
    let hidden = java[from..]
        .iter()
        .map(|a| if a == "top.secret" { "-" } else { a });
    assert_eq!(port[..port.len() - 2], hidden.collect::<Vec<_>>());
    assert_eq!(port[port.len() - 2..], ["--clientJar", "client.jar"]);
}
