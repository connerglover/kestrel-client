// SPDX-License-Identifier: GPL-3.0-only
#![forbid(unsafe_code)]
mod async_pipe;
mod budget;
mod child;
mod probe;
mod pump;
mod supervisor;
mod wire;
use kestrel_core::share;
use kestrel_core::{
    history::Editor,
    host, host_offer, kss,
    policy::{self, Destination},
    profile::{DisplaySet, ProfileStore},
};
use std::{
    env,
    io::{self, BufRead, Read, Write},
    path::Path,
    process::ExitCode,
};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const HELP: &str = "Kestrel · offline development tools
  kestrel status
  kestrel check-host hud|world        Check up to 64 KiB of declarations from stdin
    Offline comparison only. No host verification, gameplay or sign-in.
  kestrel init ROOT                   Create a new private profile directory
  kestrel list ROOT                   List local profiles (* selected)
  kestrel create ROOT NAME [PARENT]   Create a profile, optionally inheriting
  kestrel duplicate ROOT ID NAME      Copy the current effective style
  kestrel rename ROOT ID NAME         Change only the profile display name
  kestrel reparent ROOT ID PARENT|none  Move a profile or detach and keep its style
  kestrel select ROOT ID              Select by numeric ID
  kestrel displays ROOT [both|fps|keys|off]  Show or save the selected profile's HUD displays
    Use off for no display plugins. This command starts no workers.
  kestrel server-policy ROOT CONTEXT  Compare profile displays with offline restrictions
    unknown | proxy | changed | hypixel | minemen | bedwars-practice | unsupported | expired
  kestrel show ROOT                   Print the selected stylesheet
  kestrel export-style ROOT [fps|keys]       Export HUD styles as JSON
  kestrel preview-style [fps|keys]           Inspect a style document on stdin
  kestrel import-style ROOT NAME [fps|keys]  Create an unselected profile from stdin
  kestrel review-style ROOT NAME FILE [fps|keys]  Review a local file before importing
    Omit the selector to use all included styles. Imports use local defaults for omitted displays.
  kestrel inherit-style ROOT          Restore the selected child's parent style
  kestrel recover-display ROOT        Clear an interrupted probe without launching it
  kestrel recover-display ROOT off    Disable displays on all saved profiles before clearing
  kestrel apply ROOT                  Read UTF-8 KSS with at least one declaration from stdin
  kestrel set ROOT ID PROPERTY VALUE  Edit one element, e.g. fps color #ff9460
  kestrel unset ROOT ID PROPERTY      Remove the winning declaration, e.g. fps color
                                      Both set and unset save a local copy of inherited styles
  kestrel probe ROOT OUTPUT.bmp [--server CONTEXT]  Run a headless GPU and Wasm diagnostic
    Server policy contexts deny sampling before any profile access.
    If one guest fails, exit code 1 may leave a partial BMP.";

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            let _ = writeln!(io::stderr().lock(), "Kestrel: {e}");
            ExitCode::FAILURE
        }
    }
}

fn selection(args: &[&str]) -> Result<share::Selection> {
    match args {
        [] => Ok(share::Selection::Both),
        ["fps"] => Ok(share::Selection::Fps),
        ["keys"] => Ok(share::Selection::Keys),
        _ => Err("choose fps, keys, or omit the style selector".into()),
    }
}

fn preview(selected: share::Selection) -> Result<String> {
    let mut bytes = Vec::new();
    io::stdin()
        .lock()
        .take(share::MAX_BYTES as u64 + 1)
        .read_to_end(&mut bytes)?;
    Ok(share::preview_selected(&bytes, selected)?)
}

fn mode(displays: DisplaySet) -> &'static str {
    match (displays.fps, displays.keys) {
        (true, true) => "both",
        (true, false) => "fps",
        (false, true) => "keys",
        (false, false) => "off",
    }
}

fn check_host(args: &[&str]) -> Result<()> {
    let requested = match args {
        ["hud"] => host::Display::HudOnly,
        ["world"] => host::Display::WorldAndHud,
        _ => return Err("choose hud or world".into()),
    };
    let mut bytes = Vec::new();
    io::stdin()
        .lock()
        .take(host_offer::MAX_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| "cannot read host declarations")?;
    match host_offer::inspect(&bytes, requested)? {
        host::DryRun::Incompatible(reason) => {
            Err(format!("Incompatible host declarations: {reason:?}").into())
        }
        host::DryRun::CompatibleButUnverified => {
            writeln!(
                io::stdout().lock(),
                "Declarations match. Host unverified. Gameplay and sign-in unavailable."
            )?;
            Ok(())
        }
    }
}

fn worker(report: bool) -> Result<()> {
    #[cfg(windows)]
    {
        let limits = kestrel_worker_limits::restrict_current_worker()
            .map_err(|_| "display worker limits unavailable")?;
        if report {
            writeln!(
                io::stdout().lock(),
                "Kestrel limits v1 pid={} flags={} memory={} cpu={}",
                std::process::id(),
                limits.flags,
                limits.memory,
                limits.user_time
            )?;
        }
    }
    #[cfg(not(windows))]
    debug_assert!(!report);
    child::serve(io::stdin().lock(), io::stdout().lock())?;
    Ok(())
}

fn run() -> Result<()> {
    let args = env::args_os()
        .skip(1)
        .map(|arg| arg.into_string().map_err(|_| "invalid argument encoding"))
        .collect::<std::result::Result<Vec<_>, _>>()?;
    let args: Vec<_> = args.iter().map(String::as_str).collect();
    match args.as_slice() {
        ["__display-worker"] => worker(false)?,
        #[cfg(windows)]
        ["__display-worker", "--limits"] => worker(true)?,
        ["check-host", args @ ..] => check_host(args)?,
        ["preview-style", args @ ..] => {
            let style = preview(selection(args)?)?;
            io::stdout().lock().write_all(style.as_bytes())?;
        }
        ["rename", root, id, name] => {
            let id = id.parse()?;
            ProfileStore::open(Path::new(root))?.rename(id, name)?;
            println!("Renamed {id}");
        }
        ["reparent", root, id, parent] => {
            let id = id.parse()?;
            let parent = match *parent {
                "none" => None,
                value => Some(value.parse()?),
            };
            ProfileStore::open(Path::new(root))?.reparent(id, parent)?;
            match parent {
                Some(parent) => writeln!(io::stdout().lock(), "Profile {id} parent {parent}")?,
                None => writeln!(io::stdout().lock(), "Profile {id} detached")?,
            }
        }
        ["probe", root, dest] if !root.starts_with("--") && !dest.starts_with("--") => {
            probe::run(Path::new(root), Path::new(dest), None)?
        }
        ["probe", root, dest, "--server", context] => probe::run(
            Path::new(root),
            Path::new(dest),
            Some(Destination::try_from(*context)?),
        )?,
        ["displays", root, args @ ..] => {
            let requested = match args {
                [] => None,
                ["both"] => Some((true, true)),
                ["fps"] => Some((true, false)),
                ["keys"] => Some((false, true)),
                ["off"] => Some((false, false)),
                _ => return Err("choose both, fps, keys, or off".into()),
            };
            let mut store = ProfileStore::open(Path::new(root))?;
            if let Some((fps, keys)) = requested {
                store.set_displays(DisplaySet { fps, keys })?;
            }
            println!("Displays: {}", mode(store.displays()));
        }
        ["server-policy", root, context] => {
            let destination = Destination::try_from(*context)?;
            let saved = ProfileStore::open(Path::new(root))?.displays();
            let ceiling = policy::eligible_displays(destination);
            let eligible = DisplaySet {
                fps: saved.fps && ceiling.fps,
                keys: saved.keys && ceiling.keys,
            };
            let mut output = io::stdout().lock();
            writeln!(output, "Profile displays: {}", mode(saved))?;
            writeln!(output, "Eligible displays: {}", mode(eligible))?;
            writeln!(output, "{}", policy::warning(destination))?;
            writeln!(
                output,
                "Offline review only. Rules can change and server penalties remain possible."
            )?;
        }
        ["recover-display", root, "off"] => {
            ProfileStore::recover_disabled(Path::new(root))?;
            println!("Displays disabled on all saved profiles. No workers started.");
        }
        ["recover-display", root] => {
            ProfileStore::recover_display(Path::new(root))?;
            println!("Interrupted probe cleared. No workers started.");
        }
        ["inherit-style", root] => {
            ProfileStore::open(Path::new(root))?.inherit_style()?;
            println!("Parent style restored");
        }
        ["export-style", root, args @ ..] => {
            let selected = selection(args)?;
            let store = ProfileStore::open(Path::new(root))?;
            io::stdout()
                .lock()
                .write_all(share::export_selected(store.kss(), selected)?.as_bytes())?;
        }
        ["review-style", root, name, file, args @ ..] => {
            let plan = ProfileStore::open(Path::new(root))?.review_style(
                name,
                Path::new(file),
                selection(args)?,
            )?;
            let mut out = io::stdout().lock();
            writeln!(
                out,
                "New independent profile {name}. Omitted displays use built-in defaults."
            )?;
            out.write_all(plan.preview().as_bytes())?;
            writeln!(
                out,
                "Type import to create this profile, or press Enter to cancel."
            )?;
            out.flush()?;
            let mut line = Vec::new();
            io::stdin().lock().take(9).read_until(b'\n', &mut line)?;
            if matches!(line.as_slice(), b"import\n" | b"import\r\n") {
                let id = plan.commit()?;
                writeln!(out, "Created {id}")?;
            } else {
                writeln!(out, "Cancelled")?;
            }
        }
        ["import-style", root, name, args @ ..] => {
            let style = preview(selection(args)?)?;
            let mut store = ProfileStore::open(Path::new(root))?;
            println!("Created {}", store.import_preview(name, &style)?);
        }
        [] | ["--help" | "-h"] => println!("{HELP}"),
        ["status"] => println!(
            "Kestrel {} · Offline development tools\nGameplay unavailable (no verified native 1.8.9 host)\nSign-in unavailable (no verified service approval)",
            env!("CARGO_PKG_VERSION")
        ),
        ["init", root] => {
            let p = ProfileStore::init(Path::new(root))?;
            println!("Created local profile {}", p.selected());
        }
        [cmd, root, tail @ ..]
            if matches!(
                *cmd,
                "list" | "create" | "duplicate" | "select" | "show" | "apply" | "set" | "unset"
            ) =>
        {
            let mut p = ProfileStore::open(Path::new(root))?;
            match (*cmd, tail) {
                ("list", []) => {
                    for (id, name, parent) in p.list() {
                        let marker = if id == p.selected() { "*" } else { " " };
                        let from = parent
                            .map(|id| format!(" (parent {id})"))
                            .unwrap_or_default();
                        println!("{marker} {id}  {name}{from}");
                    }
                }
                ("create", [name]) => println!("Created {}", p.create(name, None)?),
                ("create", [name, id]) => {
                    println!("Created {}", p.create(name, Some(id.parse()?))?)
                }
                ("duplicate", [id, name]) => {
                    println!("Created {}", p.duplicate(id.parse()?, name)?)
                }
                ("select", [id]) => {
                    p.select(id.parse()?)?;
                    println!("Selected {}", p.selected());
                }
                ("show", []) => io::stdout().lock().write_all(p.kss().as_bytes())?,
                ("apply", []) => {
                    let mut source = String::new();
                    io::stdin()
                        .lock()
                        .take(kss::MAX_BYTES as u64 + 1)
                        .read_to_string(&mut source)?;
                    // A failed pipe can leave only a header or empty rules.
                    if source.trim().is_empty() || !kss::has_declarations(&source)? {
                        return Err("empty stylesheet input, saved style unchanged".into());
                    }
                    p.set_kss(&source)?;
                    println!("Saved style for profile {}", p.selected());
                }
                ("set", [id, key, _]) | ("unset", [id, key]) => {
                    let mut editor = Editor::new(p.kss())?;
                    if let Some(value) = tail.get(2) {
                        editor.edit(id, key, value)?;
                    } else {
                        editor.unset(id, key)?;
                    }
                    p.set_kss(editor.valid())?;
                    println!("Saved style for profile {}", p.selected());
                }
                _ => return Err(HELP.into()),
            }
        }
        _ => return Err(HELP.into()),
    }
    Ok(())
}
