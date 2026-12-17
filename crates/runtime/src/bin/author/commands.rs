//! Developer-only workflow for the author's own trusted, single-file source.
//! A compiler can access the machine. Repository builds must never call this.
#[path = "project.rs"]
mod project;

use kestrel_runtime::{
    Capability, MAX_MODULE_BYTES, Plugin,
    package::{self, Metadata},
};
use kestrel_store::{check_new_file, read_selected_file, selected_directory, write_new_file};
use std::{
    env,
    error::Error,
    ffi::{OsStr, OsString},
    fs,
    io::{self, Read},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::mpsc,
    thread,
    time::Duration,
};

type Result<T> = std::result::Result<T, Box<dyn Error>>;
const USAGE: &str = "Invalid authoring arguments. Run kestrel --help for usage.";
const TRUST: &str = "Only compile your own trusted source. Rust compilation can read local files. Use --trusted-local to confirm. Downloaded projects require an isolated builder.";

fn argument(text: &OsStr) -> Result<&Path> {
    if text.is_empty() || text.as_encoded_bytes().starts_with(b"--") {
        return Err(USAGE.into());
    }
    Ok(Path::new(text))
}

pub(super) fn run(command: &OsStr, args: &[OsString], session: &super::Session) -> Result<()> {
    let (root, output, flags) = match (command.to_str(), args) {
        (Some("new"), [dir, flag, id]) if flag == "--id" => {
            project::new(argument(dir)?, id.to_str().ok_or(USAGE)?)?;
            println!(
                "Created a local FPS project. Edit src/lib.rs and kestrel.json. No guest has been started."
            );
            return Ok(());
        }
        (Some("dev"), [dir, flags @ ..]) => (argument(dir)?, None, flags),
        (Some("compile"), [dir, out, flags @ ..]) => (argument(dir)?, Some(argument(out)?), flags),
        _ => return Err(USAGE.into()),
    };
    let (mut trusted, mut watch, mut sysroot) = (false, false, None);
    let mut flags = flags.iter();
    while let Some(flag) = flags.next() {
        match flag.to_str() {
            Some("--trusted-local") if !trusted => trusted = true,
            Some("--watch") if !watch && output.is_none() => watch = true,
            Some("--sysroot") if sysroot.is_none() => {
                sysroot = Some(argument(flags.next().ok_or(USAGE)?)?)
            }
            _ => return Err(USAGE.into()),
        }
    }
    if !trusted {
        return Err(TRUST.into());
    }
    if let Some(out) = output {
        super::require_extension(out, "kplugin")?;
        check_new_file(out)?;
    }
    let root = selected_directory(root)?;
    let sysroot = sysroot.map(selected_directory).transpose()?;
    if watch {
        return watch_project(&root, sysroot.as_deref(), session);
    }
    let (metadata, source) = project::read(&root)?;
    let bytes = compile(&metadata, &source, sysroot.as_deref(), session)?;
    session.require_active()?;
    let checked = package::inspect(&bytes)?;
    if let Some(out) = output {
        Plugin::load(checked.module(), Capability::Fps)?;
        session.require_active()?;
        write_new_file(out, &bytes)?;
        println!(
            "Compiled {} {}. No installation or grant.",
            metadata.id, metadata.version
        );
        println!("Package SHA-256 {}", package::sha256_hex(&bytes));
        Ok(())
    } else {
        super::test_package(&checked, session)
    }
}

// Select a tool from the developer's absolute PATH entries. Skip relative
// entries and Windows network prefixes before checking for the compiler.
fn compiler() -> Result<PathBuf> {
    let name = format!("rustc{}", env::consts::EXE_SUFFIX);
    let path = env::var_os("PATH").ok_or("Rust compiler unavailable.")?;
    env::split_paths(&path)
        .filter(|dir| dir.is_absolute())
        .filter(|dir| {
            use std::path::{Component, Prefix};
            match dir.components().next() {
                Some(Component::Prefix(prefix)) => {
                    matches!(prefix.kind(), Prefix::Disk(_) | Prefix::VerbatimDisk(_))
                }
                _ => true,
            }
        })
        .map(|dir| dir.join(&name))
        .find(|exe| exe.is_file())
        .ok_or_else(|| {
            "Install a trusted rustc with wasm32-unknown-unknown support on PATH.".into()
        })
}

fn compile(
    metadata: &Metadata,
    source: &[u8],
    sysroot: Option<&Path>,
    session: &super::Session,
) -> Result<Vec<u8>> {
    let rustc = compiler()?;
    let scratch = tempfile::Builder::new()
        .prefix("kestrel-build-")
        .tempdir()?;
    // Some platforms use a symlink for the OS temporary directory. Resolve
    // only the private directory just created, never a project-supplied path.
    let work = selected_directory(&scratch.path().canonicalize()?)?;
    fs::write(work.join("sdk.rs"), project::SDK_SOURCE)?;
    fs::create_dir(work.join("src"))?;
    fs::write(work.join("src/lib.rs"), source)?;

    let build = |args: &[&str], failure: &'static str| -> Result<()> {
        let mut cmd = Command::new(&rustc);
        cmd.current_dir(&work).stdin(Stdio::null()).env_clear();
        for key in [
            "PATH",
            "SystemRoot",
            "WINDIR",
            "TMP",
            "TEMP",
            "TMPDIR",
            "HOME",
            "USERPROFILE",
            "RUSTUP_HOME",
            "CARGO_HOME",
        ] {
            if let Some(value) = env::var_os(key) {
                cmd.env(key, value);
            }
        }
        cmd.env("RUSTUP_AUTO_INSTALL", "0");
        cmd.args([
            "--edition=2024",
            "--target=wasm32-unknown-unknown",
            "-Cpanic=abort",
            "-Copt-level=s",
            "-Cstrip=symbols",
        ]);
        if let Some(root) = sysroot {
            cmd.arg("--sysroot").arg(root);
        }
        session.require_active()?;
        if !cmd.args(args).status()?.success() {
            return Err(failure.into());
        }
        Ok(())
    };
    build(
        &[
            "--crate-type=rlib",
            "--crate-name=kestrel_sdk",
            "sdk.rs",
            "-o",
            "libkestrel_sdk.rlib",
        ],
        "SDK compilation failed. Check the wasm32-unknown-unknown target or --sysroot.",
    )?;
    build(
        &[
            "--crate-type=cdylib",
            "--crate-name=kestrel_plugin",
            "--extern",
            "kestrel_sdk=libkestrel_sdk.rlib",
            "-Clink-arg=--max-memory=8388608",
            "src/lib.rs",
            "-o",
            "plugin.wasm",
        ],
        "Plugin compilation failed. Check src/lib.rs.",
    )?;
    let wasm = read_selected_file(&work.join("plugin.wasm"), MAX_MODULE_BYTES)?;
    Ok(package::encode(metadata, &wasm)?)
}

fn watch_project(root: &Path, sysroot: Option<&Path>, session: &super::Session) -> Result<()> {
    let (stop, stopped) = mpsc::channel();
    thread::Builder::new()
        .name("end-author-preview".into())
        .spawn(move || {
            let _ = io::stdin().read(&mut [0u8]);
            let _ = stop.send(());
        })?;
    println!("Watching src/lib.rs and kestrel.json. Press Enter to stop.");
    let mut previous = None;
    let mut passed = false;
    loop {
        session.require_active()?;
        // Compare bounded snapshots, so timestamp resolution and atomic saves
        // cannot silently skip edits. Repeated failures are reported once.
        let next = project::read(root).map_err(|e| e.to_string());
        if previous.as_ref() != Some(&next) {
            passed = false;
            match &next {
                Err(error) => eprintln!("Project unavailable. {error}"),
                Ok((metadata, source)) => {
                    println!("Testing {} {}", metadata.id, metadata.version);
                    let compiled = compile(metadata, source, sysroot, session);
                    session.require_active()?;
                    let result = compiled
                        .and_then(|bytes| super::test_package(&package::inspect(&bytes)?, session));
                    match result {
                        Ok(()) => passed = true,
                        Err(e) => eprintln!("Preview failed. {e}"),
                    }
                }
            }
            previous = Some(next);
        }
        if !matches!(
            stopped.recv_timeout(Duration::from_millis(350)),
            Err(mpsc::RecvTimeoutError::Timeout)
        ) {
            return if passed {
                Ok(())
            } else {
                Err("The last preview failed.".into())
            };
        }
    }
}
