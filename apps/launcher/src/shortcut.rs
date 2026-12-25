//! Shortcuts that open Kestrel, or start a profile, world or server right away.
use crate::library::Result;
use std::path::{Path, PathBuf};

/// The player's desktop.
pub fn desktop() -> Result<PathBuf> {
    #[cfg(windows)]
    let found = known(&windows::Win32::UI::Shell::FOLDERID_Desktop);
    #[cfg(not(windows))]
    let found = {
        // Its name depends on the language.
        let asked = std::process::Command::new("xdg-user-dir")
            .arg("DESKTOP")
            .output();
        let asked = asked.ok().and_then(|o| String::from_utf8(o.stdout).ok());
        let asked = asked.map(|t| PathBuf::from(t.trim()));
        let home = std::env::var_os("HOME").map(|h| PathBuf::from(h).join("Desktop"));
        asked.filter(|p| p.is_absolute()).or(home)
    };
    let found = found.filter(|p| p.is_dir());
    found.ok_or("Could not find your desktop.".into())
}
/// A folder that Windows knows by a number.
#[cfg(windows)]
pub fn known(id: &windows::core::GUID) -> Option<PathBuf> {
    use windows::Win32::{
        System::Com::CoTaskMemFree,
        UI::Shell::{KF_FLAG_DEFAULT, SHGetKnownFolderPath},
    };
    // SAFETY: The text ends with a zero and is freed once, after it was copied.
    unsafe {
        let text = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None).ok()?;
        let path = text.to_string();
        CoTaskMemFree(Some(text.0.cast()));
        path.ok().map(PathBuf::from)
    }
}

/// A file name that every system takes.
fn file_name(name: &str) -> String {
    let safe = |c: char| {
        if c.is_control() || r#"<>:"/\|?*"#.contains(c) {
            ' '
        } else {
            c
        }
    };
    let name: String = name.chars().map(safe).take(80).collect();
    match name.trim_matches([' ', '.']) {
        "" => "Kestrel".into(),
        name => name.into(),
    }
}

/// Put a shortcut to `program` in a folder. It never replaces a file.
pub fn make(folder: &Path, name: &str, program: &Path, args: &[String]) -> Result<PathBuf> {
    let end = if cfg!(windows) { "lnk" } else { "desktop" };
    let file = folder.join(format!("{}.{end}", file_name(name)));
    if file.exists() {
        return Err(format!("{} is there already.", file.display()));
    }
    write(&file, name, program, args).map_err(|e| format!("Could not make the shortcut. {e}"))?;
    Ok(file)
}

#[cfg(windows)]
fn write(file: &Path, _: &str, program: &Path, args: &[String]) -> windows::core::Result<()> {
    use windows::{
        Win32::{
            System::Com::{
                CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
                IPersistFile,
            },
            UI::Shell::{IShellLinkW, ShellLink},
        },
        core::{HSTRING, Interface},
    };
    let args: Vec<_> = args.iter().map(|a| quoted(a)).collect();
    // SAFETY: Every text lives until its call returns.
    unsafe {
        // The window may have done this for the thread already, which is fine.
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        link.SetPath(&HSTRING::from(program))?;
        link.SetArguments(&HSTRING::from(args.join(" ")))?;
        if let Some(folder) = program.parent() {
            link.SetWorkingDirectory(&HSTRING::from(folder))?;
        }
        link.cast::<IPersistFile>()?
            .Save(&HSTRING::from(file), true)
    }
}
/// One word of a command line, the way Windows programs take it apart.
#[cfg(any(windows, test))]
fn quoted(word: &str) -> String {
    let mut out = String::from('"');
    let mut slashes = 0;
    for c in word.chars() {
        match c {
            '\\' => slashes += 1,
            '"' => {
                // Slashes count double before a quote.
                out.extend(std::iter::repeat_n('\\', slashes + 1));
                slashes = 0;
            }
            _ => slashes = 0,
        }
        out.push(c);
    }
    out.extend(std::iter::repeat_n('\\', slashes));
    out + "\""
}

#[cfg(not(windows))]
fn write(file: &Path, name: &str, program: &Path, args: &[String]) -> std::io::Result<()> {
    use std::io::Write;
    let program = program.to_string_lossy();
    let words = std::iter::once(&*program).chain(args.iter().map(|a| &**a));
    let words: Vec<_> = words.map(word).collect();
    let name = name.replace(char::is_control, " ").replace('\\', r"\\");
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    // Desktops only start files that may run.
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o755);
    write!(
        options.open(file)?,
        "[Desktop Entry]\nType=Application\nName={name}\nExec={}\nIcon=kestrel\nTerminal=false\nCategories=Game;\n",
        words.join(" ")
    )
}
/// One word of the Exec line. The file has rules for texts, and the line has its own.
#[cfg(not(windows))]
fn word(text: &str) -> String {
    let mut out = String::from('"');
    for c in text.chars() {
        match c {
            '\\' => out.push_str(r"\\\\"),
            '"' | '`' | '$' => out.extend([r"\\".chars().collect(), String::from(c)]),
            '%' => out.push_str("%%"),
            c if c.is_control() => out.push(' '),
            c => out.push(c),
        }
    }
    out + "\""
}

#[test]
fn shortcuts_keep_odd_names_together() {
    assert_eq!(quoted("two words"), r#""two words""#);
    assert_eq!(quoted(r#"a\"b\"#), r#""a\\\"b\\""#);
    assert_eq!(quoted(r"C:\x y"), r#""C:\x y""#);
    assert_eq!(file_name("a/b: \"c\"."), "a b   c");
    assert_eq!(file_name(".."), "Kestrel");
    let dir = tempfile::tempdir().unwrap();
    let program = dir.path().join("my kestrel");
    let args = ["--profile".to_string(), "50% \"$HOME\"".into()];
    let file = make(dir.path(), "PvP", &program, &args).unwrap();
    assert!(make(dir.path(), "PvP", &program, &args).is_err());
    assert!(std::fs::metadata(&file).unwrap().len() > 60);
    #[cfg(not(windows))]
    {
        let text = std::fs::read_to_string(file).unwrap();
        assert!(
            text.contains(r#"my kestrel" "--profile" "50%% \\"\\$HOME\\"""#),
            "{text}"
        );
    }
}
