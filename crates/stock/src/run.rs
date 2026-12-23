use crate::{Game, Result, VERSION};
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

/// Who plays. Without the `unsigned` feature, only a signed-in player can.
#[derive(Clone)]
pub struct Session {
    name: String,
    id: Option<String>,
    token: String,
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
}

impl Game {
    pub fn command(&self, launch: &Launch) -> Result<Command> {
        fs::create_dir_all(launch.folder)
            .map_err(|e| format!("Could not prepare the game folder. {e}"))?;
        let mut command = Command::new(&self.java);
        command.current_dir(launch.folder);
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
        command
            .args(["-Xmx2G", "-XX:+UseG1GC", "-XX:MaxGCPauseMillis=20"])
            .arg(setting("-Djava.library.path=", &self.natives))
            .arg(setting("-Dlog4j.configurationFile=", &self.logging))
            .arg("-Dlog4j2.formatMsgNoLookups=true")
            .arg("-cp")
            .arg(classpath)
            .arg("net.minecraft.client.main.Main")
            .args(["--version", VERSION, "--gameDir"])
            .arg(launch.folder)
            .arg("--assetsDir")
            .arg(&self.assets)
            .args(["--assetIndex", &self.index, "--userProperties", "{}"]);
        let who = &launch.session;
        command.args(["--username", &who.name, "--accessToken", &who.token]);
        command.args(["--userType", who.kind]);
        if let Some(id) = &who.id {
            command.args(["--uuid", id]);
        }
        if let Some(address) = launch.server {
            let (host, port) = address.rsplit_once(':').unwrap_or((address, "25565"));
            command.args(["--server", host, "--port", port]);
        }
        Ok(command)
    }
}
