//! How Minecraft starts on this computer: memory, window, graphics card and what
//! players who know Java want to add.
use crate::{launch::split, library::Result};
use kestrel_interface::Value;
use serde::{Deserialize, Serialize};
use std::{path::PathBuf, process::Command};

/// What the memory list offers, in gigabytes. 0 lets Kestrel decide.
const MEMORY: [u32; 7] = [0, 1, 2, 3, 4, 6, 8];
/// What the window list offers. Nothing is Minecraft's own size.
const SIZES: [[u32; 2]; 6] = [
    [0, 0],
    [1280, 720],
    [1366, 768],
    [1600, 900],
    [1920, 1080],
    [2560, 1440],
];

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Start {
    /// In gigabytes, or 0 for Kestrel's choice.
    memory: u32,
    /// The window, or zeros for Minecraft's own size.
    pub size: [u32; 2],
    /// Ask for the strongest graphics card.
    strong: bool,
    /// The Java program that Windows was told about, to take it back.
    told: Option<PathBuf>,
    /// GameMode and MangoHud, on Linux.
    gamemode: bool,
    overlay: bool,
    java: String,
    /// NAME=VALUE, separated by spaces.
    environment: String,
    /// A program that starts the game.
    through: String,
}

fn pairs(text: &str) -> Result<Vec<(String, String)>> {
    let pair = |word: String| match word.split_once('=') {
        Some((name, value)) if !name.is_empty() && !word.contains('\0') => {
            Ok((name.into(), value.into()))
        }
        _ => Err(format!("Write {word} as NAME=VALUE.")),
    };
    split(text)?.into_iter().map(pair).collect()
}
fn installed(program: &str) -> bool {
    let path = std::env::var_os("PATH").unwrap_or_default();
    cfg!(target_os = "linux") && std::env::split_paths(&path).any(|p| p.join(program).is_file())
}

impl Start {
    pub fn set(&mut self, name: &str, value: &Value) -> Result<()> {
        let text = value.text().trim().to_string();
        match name {
            "memory" => {
                let n = value.num().unwrap_or(-1.);
                let known = MEMORY.iter().find(|m| f64::from(**m) == n);
                self.memory = *known.ok_or("There is no such amount of memory.")?;
            }
            "size" => {
                let known = SIZES.iter().find(|s| words(**s) == text);
                self.size = *known.ok_or("There is no such window size.")?;
            }
            "strong" => self.strong = value.truthy(),
            "gamemode" => self.gamemode = value.truthy(),
            "overlay" => self.overlay = value.truthy(),
            "java" => {
                split(&text)?;
                self.java = text;
            }
            "environment" => {
                pairs(&text)?;
                self.environment = text;
            }
            "through" => {
                split(&text)?;
                self.through = text;
            }
            _ => return Err(format!("There is no start option {name}.")),
        }
        Ok(())
    }

    /// What Java gets. What the player wrote comes last and wins.
    pub fn java(&self) -> Result<Vec<String>> {
        let memory = (self.memory > 0).then(|| format!("-Xmx{}G", self.memory));
        Ok(memory.into_iter().chain(split(&self.java)?).collect())
    }

    /// Add what isn't Java's: the environment, and programs that start the game.
    pub fn dress(&self, command: Command) -> Result<Command> {
        let mut first = Vec::new();
        if self.gamemode && installed("gamemoderun") {
            first.push("gamemoderun".into());
        }
        if self.overlay && installed("mangohud") {
            first.extend(["mangohud".into(), "--dlsym".into()]);
        }
        first.extend(split(&self.through)?);
        let mut command = match first.split_first() {
            None => command,
            Some((program, rest)) => {
                let mut outer = Command::new(program);
                outer.args(rest).arg(command.get_program());
                outer.args(command.get_args());
                if let Some(folder) = command.get_current_dir() {
                    outer.current_dir(folder);
                }
                outer
            }
        };
        if self.strong && cfg!(target_os = "linux") {
            // Mesa reads the first and NVIDIA's driver the other two.
            command.envs([
                ("DRI_PRIME", "1"),
                ("__NV_PRIME_RENDER_OFFLOAD", "1"),
                ("__GLX_VENDOR_LIBRARY_NAME", "nvidia"),
            ]);
        }
        command.envs(pairs(&self.environment)?);
        Ok(command)
    }

    /// Windows keeps a list of which programs use which graphics card. Put the
    /// game's Java in it, or take it out again. Returns whether this changed.
    pub fn tell_windows(&mut self, java: &std::path::Path) -> bool {
        let wanted = (cfg!(windows) && self.strong).then(|| java.to_path_buf());
        if wanted == self.told {
            return false;
        }
        const LIST: &str = r"HKCU\Software\Microsoft\DirectX\UserGpuPreferences";
        let registry = |args: &[&std::ffi::OsStr]| {
            let mut command = Command::new("reg");
            command.args(args);
            #[cfg(windows)]
            std::os::windows::process::CommandExt::creation_flags(&mut command, 0x0800_0000);
            command.output().is_ok_and(|o| o.status.success())
        };
        if let Some(old) = &self.told {
            registry(&[
                "delete".as_ref(),
                LIST.as_ref(),
                "/v".as_ref(),
                old.as_ref(),
                "/f".as_ref(),
            ]);
        }
        let done = wanted.as_ref().is_none_or(|new| {
            let value = ["/t", "REG_SZ", "/d", "GpuPreference=2;", "/f"].map(AsRef::as_ref);
            let place = ["add".as_ref(), LIST.as_ref(), "/v".as_ref(), new.as_ref()];
            registry(&[&place[..], &value[..]].concat())
        });
        self.told = wanted.filter(|_| done);
        true
    }

    pub fn data(&self) -> Value {
        Value::map([
            ("memory", f64::from(self.memory).into()),
            (
                "memories",
                MEMORY.iter().map(|m| Value::from(f64::from(*m))).collect(),
            ),
            ("size", words(self.size).as_str().into()),
            (
                "sizes",
                SIZES.iter().map(|s| Value::from(&*words(*s))).collect(),
            ),
            ("strong", self.strong.into()),
            ("cards", (!cfg!(target_os = "macos")).into()),
            ("gamemode", self.gamemode.into()),
            ("has_gamemode", installed("gamemoderun").into()),
            ("overlay", self.overlay.into()),
            ("has_overlay", installed("mangohud").into()),
            ("java", self.java.as_str().into()),
            ("environment", self.environment.as_str().into()),
            ("through", self.through.as_str().into()),
        ])
    }
}
fn words([w, h]: [u32; 2]) -> String {
    match w {
        0 => String::new(),
        _ => format!("{w} x {h}"),
    }
}

#[test]
fn the_game_starts_the_way_the_player_wrote() {
    let mut start = Start::default();
    assert!(start.java().unwrap().is_empty());
    let plain = || {
        let mut c = Command::new("java");
        c.arg("Main").current_dir("/games");
        c
    };
    assert_eq!(start.dress(plain()).unwrap().get_program(), "java");
    start.set("memory", &4.0.into()).unwrap();
    assert!(start.set("memory", &5.0.into()).is_err());
    start.set("size", &"1600 x 900".into()).unwrap();
    assert_eq!(start.size, [1600, 900]);
    start.set("java", &r#"-Da="b c" -Xmx3G"#.into()).unwrap();
    assert_eq!(start.java().unwrap(), ["-Xmx4G", "-Da=b c", "-Xmx3G"]);
    assert!(start.set("environment", &"NONSENSE".into()).is_err());
    start.set("environment", &r#"A=1 B="x y""#.into()).unwrap();
    start.set("through", &"wrap --fast".into()).unwrap();
    let c = start.dress(plain()).unwrap();
    assert_eq!(c.get_program(), "wrap");
    assert_eq!(c.get_args().collect::<Vec<_>>(), ["--fast", "java", "Main"]);
    assert_eq!(c.get_current_dir(), Some("/games".as_ref()));
    let given = |name: &str| c.get_envs().find(|e| e.0 == name).and_then(|e| e.1);
    assert_eq!(given("B"), Some("x y".as_ref()));
    // What was written comes back from the file, and old files have none of it.
    let text = serde_json::to_string(&start).unwrap();
    assert_eq!(serde_json::from_str::<Start>(&text).unwrap(), start);
    assert_eq!(
        serde_json::from_str::<Start>("{}").unwrap(),
        Start::default()
    );
}
