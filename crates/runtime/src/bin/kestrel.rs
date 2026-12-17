#![forbid(unsafe_code)]

#[path = "author/commands.rs"]
mod author;
#[path = "catalog/commands.rs"]
mod catalog;
#[path = "profile/timing.rs"]
mod timing;
#[path = "profile/transfer.rs"]
mod transfer;

use kestrel_runtime::{
    Capability, Display, Frame, MAX_MODULE_BYTES, Plugin, bundled,
    library::{Library, State},
    package::{
        self, FORMAT_VERSION, FPS_PERMISSION, HOST_VERSION, MAX_PACKAGE_BYTES, Metadata,
        SDK_VERSION,
    },
    safety::Session,
};
use kestrel_store::{Store, read_selected_file, write_new_file};
use std::{env, error::Error, ffi::OsString, fmt::Write as _, path::Path, process::ExitCode};

const HELP: &str = "Usage\n  \
kestrel new <new-directory> --id <dotted-id>\n  \
kestrel dev <directory> --trusted-local [--sysroot <dir>] [--watch]\n  \
kestrel compile <directory> <new.kplugin> --trusted-local [--sysroot <dir>]\n  \
kestrel package <module.wasm> <output.kplugin> --id <id> --name <name> --publisher <publisher> --version <semver>\n  \
kestrel lockdown [status | release --generation <number> --confirm RESUME]\n  \
kestrel inspect <package.kplugin>\n  \
kestrel theme export <id> <new.ktheme> --elements <ids> --data <dir> [--preview <file.png>] [--fps-image <file.png>] [--keystrokes-image <file.png>]\n  \
kestrel theme inspect <folder-or-archive> [--preview <new.png>]\n  \
kestrel theme import <id> <folder-or-archive> --name <new-name> --elements <ids> --data <dir> [--confirm <digest>]\n  \
kestrel test <package.kplugin>\n  \
kestrel plugin install <package.kplugin> --dir <library> --sha256 <reviewed-digest>\n  \
kestrel plugin list --dir <library>\n  \
kestrel plugin remove <installed-digest> --dir <library> [--sha256 <current-digest>]\n  \
kestrel catalog init|list --dir <sources>\n  \
kestrel catalog create <new.json> --id <dotted-id> --revision <n> <package.kplugin> ...\n  \
kestrel catalog inspect <source.json>\n  \
kestrel catalog diff <source.json> --dir <sources>\n  \
kestrel catalog add|refresh <source.json> --dir <sources> --sha256 <source-digest>\n  \
kestrel catalog remove <source-id> --dir <sources>\n  \
kestrel catalog updates <source-id> --dir <sources> --library <library>\n  \
kestrel catalog restore <fps|keystrokes> --dir <sources> --from <distribution> --to <plugins>\n  \
kestrel catalog install <source-id> <package.kplugin> --dir <sources> --library <library> --sha256 <package-digest>\n  \
kestrel timings <file.json>\n  \
kestrel profile list --data <studio-data-dir>\n  \
kestrel profile select <id> --data <studio-data-dir>\n  \
kestrel profile duplicate <id> --name <new-name> --data <studio-data-dir>\n  \
kestrel profile export <id> <new.kprofile> --name <public-name> --parts <list> --data <dir>\n  \
kestrel profile import <id> <file.kprofile> --name <new-name> --parts <list> --data <dir> [--confirm <digest>]\n  \
kestrel profile migrate <id> <options.txt> --name <new-name> --parts <list> --data <dir> [--confirm <digest>]\n  \
kestrel profile undo-copy <id> --receipt <digest> --data <dir>\n  \
kestrel profile backup <new.kbackup> --data <dir>\n  \
kestrel profile recover <file.kbackup> --data <empty-dir> [--confirm <digest>]\n  \
kestrel restore --list\n  \
kestrel restore <fps|keystrokes> --from <distribution-root> --to <existing-plugins-dir>\n\n\
Use dev and compile only for your own trusted source. Rust compilation can read local files.\n\
Dev runs four synthetic FPS samples. Watch reruns after edits until you press Enter.\n\
Compile writes one package. Neither command installs it or authorizes a session.\n\
Choose files in a trusted, stable local directory. Package accepts a compiled FPS Wasm module.\n\
Inspect checks package metadata and integrity. Test runs fixed synthetic FPS samples.\n\
Themes use fps, keystrokes or fps,keystrokes. Preview the changes before confirming a copy.\n\
Plugin install copies verified bytes into an existing folder without activating anything.\n\
Plugin remove deletes only the selected managed copy. Close Studio before removal.\n\
List shows saved profile IDs and names. Close Studio before changing profiles.\n\
Select sets the profile for next launch. Undo-copy removes an imported copy before the next save.\n\
Duplicate copies effective settings and dependency IDs to a new profile in the same folder.\n\
It leaves the selection unchanged. Reopen Studio with the same --data directory to switch.\n\
Choose comma-separated parts from style,preferences,bindings,plugins,resources,shader.\n\
Export writes a new local file. Check it before sharing. KSS comments are omitted.\n\
Migrate accepts preferences and bindings from a selected 1.8.9 options.txt only.\n\
Import and migrate preview a new copy. Review the result, then repeat with --confirm\n\
and the displayed digest. Close Studio before confirming. No dependencies are installed.\n\
Backup saves private profile data including KSS comments. Keep this unencrypted file local.\n\
Recover previews your own backup. Repeat with --confirm to write to an empty directory.\n\
Restore lists the built-in inventory or copies one missing guest from a matching offline\n\
distribution with official.json and plugins/. It never replaces files or runs guests.";

fn main() -> ExitCode {
    // Keep one extra argument so a valid prefix never hides unexpected input.
    let args: Vec<_> = env::args_os().skip(1).take(72).collect();
    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("kestrel: {error}");
            ExitCode::FAILURE
        }
    }
}

fn lockdown(root: &Path, args: &[OsString]) -> Result<(), Box<dyn Error>> {
    use kestrel_store::LockdownState;
    let state =
        match args {
            [] => LockdownState::engage(root)?,
            [status] if status == "status" => LockdownState::read(root).map_err(
                |_| "Lockdown state unreadable. Plugins disabled. Check the installation folder.",
            )?,
            [action, flag, number, confirm, phrase]
                if action == "release"
                    && flag == "--generation"
                    && confirm == "--confirm"
                    && phrase == "RESUME" =>
            {
                let generation = number
                    .to_str()
                    .ok_or("Invalid generation")?
                    .parse::<u64>()?;
                LockdownState::release(root, generation)?
            }
            _ => return Err(
                "Use lockdown, lockdown status or lockdown release --generation N --confirm RESUME"
                    .into(),
            ),
        };
    println!("Lockdown {}", if state.locked() { "active" } else { "off" });
    println!("Lockdown generation {}", state.generation());
    if state.locked() {
        println!(
            "Plugins and source access suspended. Remove unwanted packages or sources before release."
        );
        println!(
            "To resume on a fresh start: kestrel lockdown release --generation {} --confirm RESUME",
            state.generation()
        );
    }
    Ok(())
}

fn run(args: &[OsString]) -> Result<(), Box<dyn Error>> {
    let exe = env::current_exe()?;
    let root = exe.parent().ok_or("Missing install directory")?;
    let command = args.first().and_then(|s| s.to_str());
    if command == Some("lockdown") {
        return lockdown(root, &args[1..]);
    }
    let session = Session::at(root);
    let sub = args.get(1).and_then(|s| s.to_str());
    match (command, sub) {
        (Some("catalog"), Some("list" | "remove" | "restore"))
        | (Some("plugin"), Some("list" | "remove")) => {}
        (Some("dev" | "compile" | "test" | "package" | "plugin" | "catalog"), _) => {
            session.require_active()?
        }
        _ => {}
    }
    match args {
        [] => println!("{HELP}"),
        [help] if matches!(help.to_str(), Some("--help" | "-h" | "help")) => {
            println!("{HELP}");
        }
        [command, rest @ ..] if matches!(command.to_str(), Some("new" | "dev" | "compile")) => {
            author::run(command, rest, &session)?;
        }
        [command, file] if command == "timings" => timing::run(Path::new(file))?,
        [command, list, data, root]
            if command == "profile" && list == "list" && data == "--data" =>
        {
            let store = Store::open_existing(root)?;
            for profile in store.profiles() {
                let selected = if profile.id == store.selected().id {
                    " (selected)"
                } else {
                    ""
                };
                let folder = profile
                    .folder
                    .map(|id| format!(" [folder {id}]"))
                    .unwrap_or_default();
                println!("{} {:?}{folder}{selected}", profile.id, profile.name);
            }
        }
        [command, select, id, data, root]
            if command == "profile" && select == "select" && data == "--data" =>
        {
            let id = profile_id(id)?;
            let mut store = Store::open_existing(root)?;
            let selected = store.resolved(id)?;
            kestrel_styles::Sheet::parse(&selected.kss)?;
            if id != store.selected().id {
                store.save_changes(|draft| draft.select(id))?;
            }
            println!("Selected profile {id} {:?} for next launch.", selected.name);
        }
        [command, duplicate, id, name_flag, name, data, root]
            if command == "profile"
                && duplicate == "duplicate"
                && name_flag == "--name"
                && data == "--data" =>
        {
            let id = profile_id(id)?;
            let name = name.to_str().ok_or("Profile name must be valid Unicode.")?;
            let mut store = Store::open_existing(root)?;
            let copy = store.save_changes(|draft| {
                let folder = draft
                    .profiles()
                    .iter()
                    .find(|p| p.id == id)
                    .ok_or(kestrel_store::Error::Invalid("Unknown profile ID."))?
                    .folder;
                draft.duplicate(id, name, folder)
            })?;
            println!("Created profile {copy} {name:?}. Selection unchanged.");
        }
        [command, fields @ ..] if command == "profile" => transfer::run(fields)?,
        [command, fields @ ..] if command == "theme" => transfer::theme(fields)?,
        [command, fields @ ..] if command == "catalog" => catalog::run(fields)?,
        [command, fields @ ..] if command == "plugin" => manage_plugins(fields)?,
        [command, list] if command == "restore" && list == "--list" => {
            println!("{}", bundled::manifest());
        }
        [command, id, from, source, to, destination]
            if command == "restore" && from == "--from" && to == "--to" =>
        {
            let guest = bundled::GUESTS
                .iter()
                .find(|guest| id == guest.id)
                .ok_or("Unknown guest. Run kestrel restore --list for available IDs.")?;
            guest.restore(Path::new(source), Path::new(destination))?;
            println!("Restored {}. Profile settings are unchanged.", guest.id);
        }
        [command, module, output, fields @ ..] if command == "package" => {
            package_module(Path::new(module), Path::new(output), fields)?;
        }
        [command, input] if command == "inspect" || command == "test" => {
            let input = Path::new(input);
            require_extension(input, "kplugin")?;
            let bytes = read_selected_file(input, MAX_PACKAGE_BYTES)?;
            let package = package::inspect(&bytes)?;
            if command == "inspect" {
                inspect_package(&package);
            } else {
                test_package(&package, &session)?;
            }
        }
        _ => return Err("Invalid command or arguments. Run kestrel --help for usage.".into()),
    }
    Ok(())
}

fn manage_plugins(fields: &[OsString]) -> Result<(), Box<dyn Error>> {
    let digest = |arg: &OsString| {
        arg.clone()
            .into_string()
            .map_err(|_| "Invalid package SHA-256.")
    };
    match fields {
        [op, input, dir, root, pin, hash]
            if op == "install" && dir == "--dir" && pin == "--sha256" =>
        {
            let name = Library::open(Path::new(root))?.install(Path::new(input), &digest(hash)?)?;
            println!("Installed {name} without activation or permissions.");
            println!(
                "Unverified publisher. Only approve a session after reviewing the package and server rules."
            );
        }
        [op, dir, root] if op == "list" && dir == "--dir" => {
            let entries = Library::open(Path::new(root))?.list()?;
            println!(
                "{} managed packages. No automatic activation. All publisher labels are unverified.",
                entries.len()
            );
            for entry in entries {
                println!("Package SHA-256 {}", entry.digest);
                match entry.state {
                    State::Inspected(m) => println!(
                        "  {} {} {:?} by {:?} requests {FPS_PERMISSION}",
                        m.id, m.version, m.name, m.publisher
                    ),
                    State::Damaged { current } => println!("  Damaged. Current SHA-256 {current}"),
                    State::Unsupported => println!("  Unsupported or invalid package."),
                    State::Unreadable => {
                        println!("  Unreadable, linked or too large. Check the file manually.")
                    }
                }
            }
        }
        [op, installed, dir, root, extra @ ..] if op == "remove" && dir == "--dir" => {
            let current = match extra {
                [] => None,
                [pin, hash] if pin == "--sha256" => Some(digest(hash)?),
                _ => return Err("Expected an optional --sha256 and the current digest.".into()),
            };
            Library::open(Path::new(root))?.remove(&digest(installed)?, current.as_deref())?;
            println!(
                "Removed the managed copy. Close any running Studio session to end its grant."
            );
        }
        _ => return Err("Invalid plugin command. Run kestrel --help for usage.".into()),
    }
    Ok(())
}

fn profile_id(id: &std::ffi::OsStr) -> Result<u64, Box<dyn Error>> {
    id.to_str()
        .and_then(|s| s.parse::<u64>().ok())
        .filter(|&id| id != 0)
        .ok_or_else(|| "Use a positive profile ID from profile list.".into())
}

fn require_extension(path: &Path, extension: &str) -> Result<(), Box<dyn Error>> {
    if path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case(extension))
    {
        return Ok(());
    }
    Err(format!("Select a .{extension} file.").into())
}

fn package_module(module: &Path, output: &Path, fields: &[OsString]) -> Result<(), Box<dyn Error>> {
    require_extension(module, "wasm")?;
    require_extension(output, "kplugin")?;
    let metadata = parse_metadata(fields)?;
    let module = read_selected_file(module, MAX_MODULE_BYTES)?;
    let bytes = package::encode(&metadata, &module)?;
    Plugin::load(&module, Capability::Fps)?;
    write_new_file(output, &bytes)?;
    println!("FPS plugin package created.");
    Ok(())
}

fn parse_metadata(fields: &[OsString]) -> Result<Metadata, Box<dyn Error>> {
    let error = "Provide --id, --name, --publisher and --version exactly once.";
    if fields.len() != 8 {
        return Err(error.into());
    }
    let (mut id, mut name, mut publisher, mut version) = (None, None, None, None);
    for [flag, value] in fields.as_chunks::<2>().0 {
        let value = value.to_str().ok_or("Metadata must be valid Unicode.")?;
        let slot = match flag.to_str() {
            Some("--id") => &mut id,
            Some("--name") => &mut name,
            Some("--publisher") => &mut publisher,
            Some("--version") => &mut version,
            _ => return Err(error.into()),
        };
        if slot.replace(value.to_owned()).is_some() {
            return Err(error.into());
        }
    }
    Ok(Metadata {
        id: id.ok_or(error)?,
        name: name.ok_or(error)?,
        publisher: publisher.ok_or(error)?,
        version: version.ok_or(error)?,
        sdk_version: SDK_VERSION.to_owned(),
        host_requirement: format!("={HOST_VERSION}"),
    })
}

fn hex(digest: [u8; 32]) -> String {
    let mut output = String::with_capacity(64);
    for byte in digest {
        write!(output, "{byte:02x}").expect("writing to a String cannot fail");
    }
    output
}

fn inspect_package(package: &package::Package<'_>) {
    let metadata = package.metadata();
    let digest = hex(package.package_sha256());
    println!("Package format {FORMAT_VERSION}");
    println!("ID {}", metadata.id);
    println!("Name {:?}", metadata.name);
    println!("Publisher (self-declared) {:?}", metadata.publisher);
    println!("Version {}", metadata.version);
    println!("SDK version {}", metadata.sdk_version);
    println!("Required host {}", metadata.host_requirement);
    println!("Requested permission {FPS_PERMISSION}");
    println!("Module SHA-256 {}", hex(package.module_sha256()));
    println!("Package SHA-256 {digest}");
    println!(
        "Studio session command\n  kestrel-studio --fps-plugin FILE.kplugin --sha256 {digest}"
    );
}

fn test_package(package: &package::Package<'_>, session: &Session) -> Result<(), Box<dyn Error>> {
    session.require_active()?;
    let mut plugin = Plugin::load(package.module(), Capability::Fps)?;
    for fps in [0, 60, 144, u16::MAX] {
        session.require_active()?;
        let frame = Frame {
            fps,
            ..Frame::default()
        };
        let result = plugin
            .update(frame)
            .map_err(|error| format!("Synthetic FPS sample {fps} failed. {error}"))?;
        let Display::Fps(display) = result else {
            return Err("FPS grant produced a different display type.".into());
        };
        session.require_active()?;
        println!("Synthetic FPS {fps} -> {display}");
    }
    println!("FPS plugin passed 4 synthetic samples.");
    Ok(())
}
