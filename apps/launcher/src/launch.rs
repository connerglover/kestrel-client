//! Starts a game build as its own process.
//!
//! Every build gets a small JSON file, named by the KESTREL_LAUNCH variable, with
//! the player, profile, plugins and server. Builds that don't read it still start.
use crate::library::{Library, Result, check_program, write_whole};
use std::{
    fs,
    io::Write,
    path::PathBuf,
    process::{Child, Command, Stdio},
};

pub struct Running {
    /// Taken by whoever waits for the game to close.
    pub child: Option<Child>,
    pub name: String,
    pub log: PathBuf,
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

pub fn start(library: &Library, server: Option<u64>) -> Result<Running> {
    let build = library.build().ok_or("Add a game build first.")?;
    check_program(&build.program)?;
    let server = match server {
        Some(id) => Some(library.server(id).ok_or("That server was removed.")?),
        None => None,
    };
    let (profile_id, profile) = library.profile();
    let player = &library.saved.player;
    let details = serde_json::json!({
        "schema": 1,
        "player": player,
        "profile": {"id": profile_id, "name": profile},
        "plugins": library.active_plugins(),
        "theme": crate::themes::location(&library.root, &library.saved.theme),
        "server": server.map(|s| serde_json::json!({"name": s.name, "address": s.address})),
    });
    let failed = |e: std::io::Error| format!("Could not prepare the launch. {e}");
    let file = library.root.join("launch.json");
    write_whole(&file, details.to_string().as_bytes()).map_err(failed)?;
    let logs = library.root.join("logs");
    fs::create_dir_all(&logs).map_err(failed)?;
    let log = logs.join(format!("build-{}.log", build.id));
    let mut output = fs::File::create(&log).map_err(failed)?;
    // Fill values in after splitting, so a name can never add an option.
    let address = server.map_or("", |s| &s.address);
    let args = split(&build.options)?.into_iter().map(|a| {
        a.replace("{player}", player)
            .replace("{profile}", profile)
            .replace("{server}", address)
    });
    let mut command = Command::new(&build.program);
    command
        .args(args)
        .current_dir(build.program.parent().unwrap_or(&library.root))
        .env("KESTREL_LAUNCH", &file);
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
        command.creation_flags(if build.terminal {
            NEW_CONSOLE
        } else {
            NO_CONSOLE
        });
    }
    let child = command
        .spawn()
        .map_err(|e| format!("Could not start {}. {e}", build.name))?;
    Ok(Running {
        child: Some(child),
        name: build.name.clone(),
        log,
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
        assert!(start(&lib, None).is_err());
        lib.add_build(&std::env::current_exe().unwrap()).unwrap();
        lib.apply("server_add", &["Summit".into(), "summit.example".into()])
            .unwrap();
        // --list prints matching test names. The profile name is one argument.
        lib.apply("profile_add", &["a_build receives".into()])
            .unwrap();
        let id = lib.saved.builds[0].id as f64;
        let options = "--list a_build_receives {profile}";
        lib.apply("build_options", &[id.into(), options.into()])
            .unwrap();
        let mut run = start(&lib, Some(lib.saved.servers[0].id)).unwrap();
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
    }
}
