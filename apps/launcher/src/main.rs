#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
//! Kestrel's launcher. Its look comes entirely from a theme.
mod aloud;
mod bring;
mod capture;
mod designer;
mod desk;
mod desktop;
mod files;
mod home;
mod last;
mod launch;
mod library;
mod making;
mod ping;
mod shell;
mod shop;
mod shortcut;
mod sources;
mod starting;
mod talks;
mod themes;
mod update;
#[cfg(test)]
mod walk;
mod why;

use desk::Desk;
use kestrel_interface::flight;
use library::Result;
use std::path::PathBuf;

const HELP: &str = "kestrel-launcher [--data FOLDER] [--theme ID]
  --launch [--profile NAME] [--world FOLDER] [--server ADDRESS]
                              Play right away, with a profile, world or server
  --add-build NAME PROGRAM [--options TEXT] [--terminal]
                              Add a game build, or update the one with that name
  --check FOLDER              Report problems in a theme and exit
  --capture FILE [--size WxH] [--dpi N] [--set STATE=VALUE] [--hour H]
                              Draw one frame to a PNG without a window";

/// With this file beside the program, everything stays in the folder beside it.
pub const PORTABLE: &str = "portable.txt";
pub const PORTABLE_DATA: &str = "data";

pub fn data_folder() -> Result<PathBuf> {
    let program = std::env::current_exe().unwrap_or_default();
    if program.with_file_name(PORTABLE).is_file() {
        return Ok(program.with_file_name(PORTABLE_DATA));
    }
    let from = |name: &str| {
        std::env::var_os(name)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    };
    let base = if cfg!(windows) {
        from("LOCALAPPDATA")
    } else if cfg!(target_os = "macos") {
        from("HOME").map(|h| h.join("Library/Application Support"))
    } else {
        from("XDG_DATA_HOME").or_else(|| from("HOME").map(|h| h.join(".local/share")))
    };
    let base = base.ok_or("Could not find a folder for Kestrel's data. Use --data.")?;
    Ok(base.join("Kestrel"))
}

fn start() -> Result<()> {
    let mut args = std::env::args_os().skip(1);
    let (mut data, mut theme, mut file) = (None, None, None);
    let (mut build, mut options, mut terminal) = (None, String::new(), false);
    let (mut size, mut dpi, mut sets) = ([1260, 790], 1., Vec::new());
    let (mut behind, mut hour) = (None, None);
    let (mut launch, mut profile, mut way) = (false, None, None);
    let (mut edit, mut clicks) = (false, Vec::new());
    while let Some(arg) = args.next() {
        let name = arg.to_string_lossy().to_string();
        let mut value = || args.next().ok_or(format!("{name} needs a value."));
        match &*name {
            "--data" => data = Some(PathBuf::from(value()?)),
            "--launch" => launch = true,
            "--profile" => profile = Some(value()?.to_string_lossy().to_string()),
            "--world" | "--server" => {
                launch = true;
                way = Some((name == "--world", value()?.to_string_lossy().to_string()));
            }
            "--add-build" => {
                let label = value()?.to_string_lossy().to_string();
                build = Some((label, PathBuf::from(value()?)));
            }
            "--options" => options = value()?.to_string_lossy().to_string(),
            "--terminal" => terminal = true,
            "--theme" => theme = Some(value()?.to_string_lossy().to_string()),
            "--capture" => file = Some(PathBuf::from(value()?)),
            "--behind" => behind = Some(PathBuf::from(value()?)),
            "--edit" => edit = true,
            "--click" => {
                let text = value()?.to_string_lossy().to_string();
                let (x, y) = text.split_once('x').ok_or("Use a place such as 200x300.")?;
                clicks.push([number(x)?, number(y)?]);
            }
            "--set" => sets.push(value()?.to_string_lossy().to_string()),
            "--hour" => hour = Some(f64::from(number(&value()?.to_string_lossy())?)),
            "--dpi" => dpi = number(&value()?.to_string_lossy())?,
            "--size" => {
                let text = value()?.to_string_lossy().to_string();
                let (w, h) = text.split_once('x').ok_or("Use a size such as 1260x790.")?;
                size = [number(w)?, number(h)?].map(|n| n as u32);
            }
            "--check" => {
                let theme = kestrel_interface::Theme::from_folder(
                    &PathBuf::from(value()?),
                    themes::CONTRACT,
                )?;
                println!("{} is ready to use.", theme.name);
                return Ok(());
            }
            "--help" => {
                println!("{HELP}");
                return Ok(());
            }
            _ => return Err(format!("Unknown option {name}.\n{HELP}")),
        }
    }
    let home = std::env::current_exe().unwrap_or_default();
    let home = home
        .parent()
        .unwrap_or(std::path::Path::new(""))
        .to_path_buf();
    let window = file.is_none() && build.is_none();
    if window && update::begin(&home)? {
        return Ok(());
    }
    let place = data.clone();
    let data = data.map_or_else(data_folder, Ok)?;
    let data = std::path::absolute(data).map_err(|e| e.to_string())?;
    let mut desk = Desk::open(&data)?;
    if let Some((name, program)) = build {
        let program = std::path::absolute(program).map_err(|e| e.to_string())?;
        desk.library
            .set_build(&name, &program, &options, terminal)?;
        println!("{name} is ready to play.");
        return Ok(());
    }
    if let Some(profile) = profile {
        desk.use_profile(&profile)?;
    }
    if launch {
        desk.play_first(way);
    }
    if let Some(theme) = theme {
        desk.use_theme(&theme)?;
    }
    if let Some(file) = behind {
        capture::behind(&mut desk, &file)?;
    }
    if edit {
        desk.edit()?;
    }
    match file {
        Some(file) => {
            let dpi = dpi * desk.larger(size, dpi);
            capture::save(&mut desk, &file, size, dpi, &sets, &clicks, hour)
        }
        None => {
            if shell::run(desk)? {
                let same = place.map(|p| ["--data".into(), p.into_os_string()]);
                update::hand_over(&home, &same.into_iter().flatten().collect::<Vec<_>>())?;
            }
            Ok(())
        }
    }
}
fn number(text: &str) -> Result<f32> {
    let n = text
        .parse::<f32>()
        .ok()
        .filter(|n| (0.5..=8192.).contains(n));
    n.ok_or(format!("{text} is not a usable number."))
}

fn main() {
    if let Err(e) = start() {
        eprintln!("{e}");
        // Release builds have no console, so show what went wrong.
        #[cfg(not(debug_assertions))]
        if std::env::args().len() == 1 {
            rfd::MessageDialog::new()
                .set_title("Kestrel could not start")
                .set_description(&e)
                .set_level(rfd::MessageLevel::Error)
                .show();
        }
        std::process::exit(1);
    }
}
