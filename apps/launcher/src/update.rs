//! Newer versions of Sparrow. Nothing is asked for or replaced unless the player wants it.
//!
//! The list of versions is signed, and it names the size and SHA-256 of every file. A new
//! version waits in `next` beside the program. Using it swaps it with the old one, which
//! stays in `before`. If the new one can't draw its window, the old one comes back.
use crate::{
    installed::{self, Kind},
    library::{Result, write_whole},
    sources::{beside, get},
};
use ed25519_dalek::{Signature, VerifyingKey};
use kestrel_interface::Value;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    ffi::OsString,
    fs,
    io::{Cursor, Read},
    path::{Path, PathBuf},
    process::{Child, Command},
    thread,
    time::{Duration, Instant},
};

/// Where the versions are listed, and the key that signs the list. Builds without them
/// have no updates.
const ADDRESS: Option<&str> = option_env!("KESTREL_UPDATES");
const KEY: Option<&str> = option_env!("KESTREL_UPDATE_KEY");
pub const NOW: &str = env!("CARGO_PKG_VERSION");
const STATE: &str = "update.json";
const NEXT: &str = "next";
const BEFORE: &str = "before";
/// Beside an AppImage are the player's own files, so these three get a folder.
const ASIDE: &str = ".kestrel-update";
/// What a package may never replace, whatever it says.
const OWN: [&str; 5] = [STATE, NEXT, BEFORE, crate::PORTABLE, crate::PORTABLE_DATA];
const LIST_LIMIT: u64 = 1 << 20;
const PACKAGE_LIMIT: u64 = 400 << 20;
const UNPACKED_LIMIT: u64 = 1 << 30;
const FILES_LIMIT: usize = 4000;

#[derive(Clone, Debug, PartialEq, Deserialize)]
struct Package {
    file: String,
    sha256: String,
}
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Release {
    pub version: String,
    #[serde(default)]
    pub test: bool,
    pub date: String,
    pub notes: Vec<String>,
    /// By system, such as `windows-x86_64`.
    files: BTreeMap<String, Package>,
}
#[derive(Deserialize)]
struct List {
    kestrel: u32,
    releases: Vec<Release>,
}

/// Where updates come from, and who may sign them.
#[derive(Clone, Debug, PartialEq)]
pub struct Place {
    address: String,
    key: [u8; 32],
}
/// Work that takes a while.
#[derive(Clone, Debug, PartialEq)]
pub enum Job {
    Look(Place),
    Fetch(Place, Box<Release>, PathBuf),
}
#[derive(Debug)]
pub enum Done {
    Listed(Result<Vec<Release>>),
    /// The version that waits to be used.
    Ready(Result<String>),
}

/// What the swap is doing, kept beside the program so that a crash can't confuse it.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Step {
    Swapping,
    /// The new version hasn't shown its window yet.
    Trying,
    Works,
    /// The new one didn't work, and nobody has been told.
    CameBack,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct State {
    step: Step,
    from: String,
    to: String,
    /// What was swapped, and the folders it went to and came from.
    names: BTreeSet<String>,
    out: String,
    into: String,
    #[serde(default)]
    starts: u32,
}

fn hex<const N: usize>(text: &str) -> Option<[u8; N]> {
    let text = text.trim();
    let mut all = [0; N];
    if text.len() != N * 2 || !text.is_ascii() {
        return None;
    }
    for (i, to) in all.iter_mut().enumerate() {
        *to = u8::from_str_radix(&text[i * 2..i * 2 + 2], 16).ok()?;
    }
    Some(all)
}
/// For comparing versions. `0.2.0-beta.3` comes before `0.2.0`.
fn rank(version: &str) -> Option<([u32; 3], bool, String, u32)> {
    let (number, test) = match version.split_once('-') {
        Some((number, test)) => (number, Some(test)),
        None => (version, None),
    };
    let number = crate::sources::version(number)?;
    let Some(test) = test else {
        return Some((number, true, String::new(), 0));
    };
    let (name, count) = test.split_once('.').unwrap_or((test, "0"));
    let plain = !name.is_empty() && name.bytes().all(|b| b.is_ascii_alphanumeric());
    Some((
        number,
        false,
        plain.then(|| name.into())?,
        count.parse().ok()?,
    ))
}
fn newer(a: &str, than: &str) -> bool {
    matches!((rank(a), rank(than)), (Some(a), Some(b)) if a > b)
}
fn system() -> String {
    let kind = match installed::kind() {
        Kind::AppImage(_) => "-appimage",
        _ => "",
    };
    format!("{}-{}{kind}", std::env::consts::OS, std::env::consts::ARCH)
}
/// The folder that the player sees Sparrow in.
pub fn home() -> PathBuf {
    let program = std::env::current_exe().unwrap_or_default();
    let program = match installed::kind() {
        Kind::AppImage(image) => image,
        // Sparrow.app/Contents/MacOS/kestrel-launcher
        Kind::Mac => program.ancestors().nth(3).unwrap_or(&program).into(),
        _ => program,
    };
    program.parent().unwrap_or(Path::new("")).into()
}
/// Where one of Sparrow's own names is in that folder.
fn own(name: &str) -> String {
    match installed::kind() {
        Kind::AppImage(_) => format!("{ASIDE}/{name}"),
        _ => name.into(),
    }
}

impl Place {
    pub fn usual() -> Option<Self> {
        if matches!(installed::kind(), Kind::Store | Kind::Mac) {
            return None;
        }
        Some(Self {
            address: ADDRESS?.into(),
            key: hex(KEY?)?,
        })
    }
    fn list(&self) -> Result<Vec<Release>> {
        let bytes = get(&self.address, LIST_LIMIT)?;
        let signature = get(&format!("{}.sig", self.address), 1024)?;
        let signature = String::from_utf8_lossy(&signature);
        let signed = hex(&signature)
            .zip(VerifyingKey::from_bytes(&self.key).ok())
            .is_some_and(|(s, key)| {
                key.verify_strict(&bytes, &Signature::from_bytes(&s))
                    .is_ok()
            });
        if !signed {
            return Err("The list of versions isn't signed by Sparrow, so it wasn't used.".into());
        }
        let list: List = serde_json::from_slice(&bytes)
            .map_err(|e| format!("The list of versions can't be read. {e}"))?;
        if list.kestrel != 1 {
            return Err(
                "The list of versions is made for a newer Sparrow. Get that one by hand.".into(),
            );
        }
        Ok(list.releases)
    }
    fn fetch(&self, release: &Release, home: &Path) -> Result<()> {
        let package = release.files.get(&system());
        let package = package.ok_or("That version isn't made for this computer.")?;
        let bytes = get(&beside(&self.address, &package.file)?, PACKAGE_LIMIT)?;
        let sum = Sha256::digest(&bytes);
        let sum: String = sum.iter().map(|b| format!("{b:02x}")).collect();
        if sum != package.sha256.to_ascii_lowercase() {
            return Err("The download is damaged, so it wasn't used. Try it again.".into());
        }
        let next = home.join(own(NEXT));
        match installed::kind() {
            Kind::AppImage(_) => single(&bytes, &next),
            _ => unpack(&bytes, &next),
        }
    }
}
impl Job {
    pub fn run(self) -> Done {
        match self {
            Self::Look(place) => Done::Listed(place.list()),
            Self::Fetch(place, release, home) => {
                Done::Ready(place.fetch(&release, &home).map(|()| release.version))
            }
        }
    }
}

fn program() -> String {
    if let Kind::AppImage(image) = installed::kind() {
        return image
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into();
    }
    format!("kestrel-launcher{}", std::env::consts::EXE_SUFFIX)
}
fn clear(folder: &Path) -> Result<()> {
    match fs::remove_dir_all(folder) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(format!(
            "{} is still in use. Close Sparrow and Minecraft, then try again. {e}",
            folder.display()
        )),
        _ => Ok(()),
    }
}
/// A new AppImage, under the name that the old one has.
fn single(bytes: &[u8], to: &Path) -> Result<()> {
    clear(to)?;
    let file = to.join(program());
    let done = fs::create_dir_all(to).and_then(|()| fs::write(&file, bytes));
    #[cfg(unix)]
    let done = done.and_then(|()| {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&file, fs::Permissions::from_mode(0o755))
    });
    done.map_err(|e| format!("The new version can't be kept in {}. {e}", to.display()))
}
fn unpack(bytes: &[u8], to: &Path) -> Result<()> {
    let failed = |e: String| format!("The new version can't be unpacked. {e}");
    clear(to)?;
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).map_err(|e| failed(e.to_string()))?;
    if zip.len() > FILES_LIMIT {
        return Err(failed("It has too many files.".into()));
    }
    let mut left = UNPACKED_LIMIT;
    let done = (0..zip.len()).try_for_each(|i| {
        let mut file = zip.by_index(i).map_err(|e| failed(e.to_string()))?;
        let name = file.enclosed_name().filter(|_| !file.is_symlink());
        let name = name.ok_or_else(|| failed("A file in it has a bad name.".into()))?;
        let top = name.iter().next().unwrap_or_default().to_string_lossy();
        if OWN.iter().any(|o| o.eq_ignore_ascii_case(&top)) {
            return Err(failed(format!("It may not bring {top}.")));
        }
        let path = to.join(&name);
        if file.is_dir() {
            return fs::create_dir_all(&path).map_err(|e| failed(e.to_string()));
        }
        fs::create_dir_all(path.parent().unwrap_or(to)).map_err(|e| failed(e.to_string()))?;
        let mut out = fs::File::create(&path).map_err(|e| failed(e.to_string()))?;
        let size = std::io::copy(&mut file.by_ref().take(left + 1), &mut out);
        left = left
            .checked_sub(size.map_err(|e| failed(e.to_string()))?)
            .ok_or_else(|| failed("It is too large.".into()))?;
        #[cfg(unix)]
        if name == Path::new(&program()) || file.unix_mode().is_some_and(|m| m & 0o111 != 0) {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&path, fs::Permissions::from_mode(0o755))
                .map_err(|e| failed(e.to_string()))?;
        }
        Ok(())
    });
    let done = done.and_then(|()| match to.join(program()).is_file() {
        true => Ok(()),
        false => Err(failed("It has no launcher.".into())),
    });
    if done.is_err() {
        let _ = clear(to);
    }
    done
}

impl State {
    fn read(home: &Path) -> Option<Self> {
        serde_json::from_slice(&fs::read(home.join(own(STATE))).ok()?).ok()
    }
    fn write(&self, home: &Path) -> Result<()> {
        let bytes = serde_json::to_vec_pretty(self).map_err(|e| e.to_string())?;
        write_whole(&home.join(own(STATE)), &bytes).map_err(|e| {
            format!(
                "Sparrow can't change its own folder, {}. {e}",
                home.display()
            )
        })
    }
    /// Swap what is in use with what is in `into`. Everything goes back if a part fails.
    fn swap(&self, home: &Path) -> Result<()> {
        let (out, into) = (home.join(&self.out), home.join(&self.into));
        fs::create_dir_all(&out).map_err(|e| e.to_string())?;
        let mut done = Vec::new();
        // The program itself goes last, so that it is only missing for a moment.
        let last = program();
        let names = self.names.iter().filter(|n| **n != last);
        for name in names.chain(self.names.get(&last)) {
            for (from, to) in [
                (home.join(name), out.join(name)),
                (into.join(name), home.join(name)),
            ] {
                if !from.exists() {
                    continue;
                }
                if let Err(e) = fs::rename(&from, &to) {
                    for (from, to) in done.iter().rev() {
                        let _ = fs::rename(to, from);
                    }
                    return Err(format!(
                        "{name} is still in use, so nothing was changed. Close Minecraft and try again. {e}"
                    ));
                }
                done.push((from, to));
            }
        }
        Ok(())
    }
    /// The swap after this one, which undoes it.
    fn back(&self) -> Self {
        Self {
            step: Step::Swapping,
            from: self.to.clone(),
            to: self.from.clone(),
            names: self.names.clone(),
            out: self.into.clone(),
            into: self.out.clone(),
            starts: 0,
        }
    }
    /// Undo a swap that something interrupted.
    fn mend(&self, home: &Path) {
        for name in &self.names {
            let (here, out) = (home.join(name), home.join(&self.out).join(name));
            if out.exists() {
                let _ = fs::rename(&here, home.join(&self.into).join(name));
                let _ = fs::rename(&out, &here);
            }
        }
    }
}

fn names(folder: &Path) -> Result<BTreeSet<String>> {
    let list = fs::read_dir(folder).map_err(|e| e.to_string())?;
    let names = list.flatten().map(|f| f.file_name().into_string());
    names
        .collect::<std::result::Result<_, _>>()
        .map_err(|_| "A file has a bad name.".into())
}
/// Use the version that waits in `next`. The one in use stays in `before`.
fn put(home: &Path, to: &str) -> Result<()> {
    let state = State {
        step: Step::Swapping,
        from: NOW.into(),
        to: to.into(),
        names: names(&home.join(own(NEXT)))?,
        out: own(BEFORE),
        into: own(NEXT),
        starts: 0,
    };
    clear(&home.join(own(BEFORE)))?;
    turn(home, state, Step::Trying)
}
fn turn(home: &Path, mut state: State, then: Step) -> Result<()> {
    let old = State::read(home);
    state.write(home)?;
    if let Err(e) = state.swap(home) {
        match old {
            Some(old) => old.write(home)?,
            None => fs::remove_file(home.join(own(STATE))).map_err(|e| e.to_string())?,
        }
        return Err(e);
    }
    // What was in use is always found in `before`.
    if state.out != own(BEFORE) {
        clear(&home.join(own(BEFORE)))?;
        fs::rename(home.join(&state.out), home.join(own(BEFORE))).map_err(|e| e.to_string())?;
        (state.out, state.into) = (own(BEFORE), own(NEXT));
    }
    state.step = then;
    state.write(home)
}
/// The version that the player can go back to.
fn before(home: &Path) -> Option<String> {
    let there = home.join(own(BEFORE)).join(program()).is_file();
    State::read(home).filter(|_| there).map(|s| s.from)
}

/// Called before anything else. Returns whether another version runs instead of this one.
pub fn begin(home: &Path) -> Result<bool> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let Some(mut state) = State::read(home) else {
        return Ok(false);
    };
    match state.step {
        Step::Swapping => {
            state.mend(home);
            let _ = fs::remove_file(home.join(own(STATE)));
            start(home, &args)?;
            Ok(true)
        }
        // Something stopped the version before it could show itself, twice.
        Step::Trying if state.starts >= 2 => {
            turn(home, state.back(), Step::CameBack)?;
            start(home, &args)?;
            Ok(true)
        }
        Step::Trying => {
            state.starts += 1;
            state.write(home).map(|()| false)
        }
        Step::Works | Step::CameBack => Ok(false),
    }
}
/// The window is there, so this version works. Returns what to tell the player.
pub fn works(home: &Path) -> Option<String> {
    let mut state = State::read(home)?;
    let say = match state.step {
        Step::Trying => format!("Sparrow is now version {}.", state.to),
        Step::CameBack => format!(
            "Version {} didn't start, so version {} is back.",
            state.from, state.to
        ),
        _ => return None,
    };
    state.step = Step::Works;
    state.write(home).ok()?;
    Some(say)
}
fn start(home: &Path, args: &[OsString]) -> Result<Child> {
    Command::new(home.join(program()))
        .args(args)
        .spawn()
        .map_err(|e| format!("The other version can't start. {e}"))
}
/// Start the version that was just put here and stay until its window is there. If it
/// closes before that, bring this one back.
pub fn hand_over(home: &Path, args: &[OsString]) -> Result<()> {
    let until = Instant::now() + Duration::from_secs(120);
    let mut child = start(home, args);
    while Instant::now() < until {
        if State::read(home).is_none_or(|s| s.step != Step::Trying) {
            return Ok(());
        }
        let over = match &mut child {
            Ok(child) => child.try_wait().map_err(|e| e.to_string())?.is_some(),
            Err(_) => true,
        };
        if over {
            let state = State::read(home).filter(|s| s.step == Step::Trying);
            let Some(state) = state else { return Ok(()) };
            turn(home, state.back(), Step::CameBack)?;
            return start(home, args).map(drop);
        }
        thread::sleep(Duration::from_millis(100));
    }
    Ok(())
}

/// What the launcher knows about newer versions.
pub struct Updates {
    pub place: Option<Place>,
    pub home: PathBuf,
    pub busy: bool,
    found: Option<Vec<Release>>,
    ready: String,
}
impl Updates {
    pub fn new() -> Self {
        Self {
            place: Place::usual(),
            home: home(),
            busy: false,
            found: None,
            ready: String::new(),
        }
    }
    /// The newest version for this computer that the player may want.
    fn next(&self, test: bool) -> Option<&Release> {
        let all = self.found.iter().flatten();
        all.filter(|r| (test || !r.test) && r.files.contains_key(&system()))
            .filter(|r| newer(&r.version, NOW))
            .max_by_key(|r| rank(&r.version))
    }
    /// Who is asked for updates.
    pub fn host(&self) -> String {
        let address = self.place.as_ref().map_or("", |p| &p.address);
        address.split('/').nth(2).unwrap_or(address).into()
    }
    pub fn look(&mut self) -> Result<Job> {
        let place = self.place.clone();
        let place = place.ok_or("This Sparrow was built without a place for updates.")?;
        self.busy = true;
        Ok(Job::Look(place))
    }
    /// Get the version that is shown.
    pub fn get(&mut self, test: bool) -> Result<Job> {
        let release = self.next(test).ok_or("There is no newer version.")?.clone();
        let place = self.place.clone().ok_or("There is no place for updates.")?;
        self.busy = true;
        Ok(Job::Fetch(place, Box::new(release), self.home.clone()))
    }
    pub fn done(&mut self, done: Done) -> Result<()> {
        self.busy = false;
        match done {
            Done::Listed(all) => self.found = Some(all?),
            Done::Ready(version) => self.ready = version?,
        }
        Ok(())
    }
    /// Swap versions. The launcher has to `hand_over` after it.
    pub fn use_it(&mut self) -> Result<()> {
        if self.ready.is_empty() {
            return Err("Get the new version first.".into());
        }
        put(&self.home, &self.ready)
    }
    pub fn go_back(&mut self) -> Result<()> {
        let state = State::read(&self.home).filter(|_| before(&self.home).is_some());
        let state = state.ok_or("There is no version to go back to.")?;
        // The version in use goes there, so one that waits has to be fetched again.
        self.ready.clear();
        clear(&self.home.join(own(NEXT)))?;
        turn(&self.home, state.back(), Step::Trying)
    }
    pub fn data(&self, test: bool, skipped: &str) -> Value {
        let next = self.next(test);
        let shown = next.map_or(Value::Null, |r| {
            Value::map([
                ("version", r.version.as_str().into()),
                ("date", crate::desk::long_date(&r.date).as_str().into()),
                ("notes", r.notes.iter().map(|n| n.as_str().into()).collect()),
                ("skipped", (r.version == skipped).into()),
            ])
        });
        let ready = next.is_some_and(|r| r.version == self.ready);
        let by = match installed::kind() {
            Kind::Store => "store",
            Kind::Mac => "mac",
            _ => "",
        };
        Value::map([
            ("version", NOW.into()),
            ("on", self.place.is_some().into()),
            ("by", by.into()),
            ("busy", self.busy.into()),
            ("looked", self.found.is_some().into()),
            ("next", shown),
            ("ready", ready.into()),
            (
                "before",
                before(&self.home).unwrap_or_default().as_str().into(),
            ),
        ])
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use ed25519_dalek::{Signer, SigningKey};
    use std::io::Write;

    fn package(files: &[(&str, &str)]) -> Vec<u8> {
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        for (name, text) in files {
            let plain = zip::write::SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Stored);
            zip.start_file(*name, plain).unwrap();
            zip.write_all(text.as_bytes()).unwrap();
        }
        zip.finish().unwrap().into_inner()
    }
    /// A signed list with one version, in a folder on this computer.
    pub fn shelf(folder: &Path, version: &str) -> Place {
        let bytes = package(&[(&program(), "new"), ("addon/kestrel.jar", "new")]);
        let sum: String = Sha256::digest(&bytes)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        fs::write(folder.join("new.zip"), bytes).unwrap();
        let list = serde_json::json!({"kestrel": 1, "releases": [{
            "version": version, "date": "2026-12-25", "notes": ["Faster chunks"],
            "files": {system(): {"file": "new.zip", "sha256": sum}},
        }]});
        let list = list.to_string();
        let key = SigningKey::from_bytes(&[7; 32]);
        let sign: String = key
            .sign(list.as_bytes())
            .to_bytes()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        fs::write(folder.join("updates.json"), list).unwrap();
        fs::write(folder.join("updates.json.sig"), sign).unwrap();
        Place {
            address: folder.join("updates.json").to_string_lossy().into(),
            key: key.verifying_key().to_bytes(),
        }
    }
    /// An installed Sparrow.
    pub fn installed(home: &Path) {
        fs::create_dir_all(home.join("addon")).unwrap();
        fs::write(home.join(program()), "old").unwrap();
        fs::write(home.join("addon/kestrel.jar"), "old").unwrap();
        fs::write(home.join("addon/gone.txt"), "old").unwrap();
    }
    fn text(home: &Path) -> [String; 2] {
        [program(), "addon/kestrel.jar".into()]
            .map(|n| fs::read_to_string(home.join(n)).unwrap_or_default())
    }

    #[test]
    fn versions_are_in_order() {
        let all = [
            "0.1.0-dev.1",
            "0.1.0-dev.10",
            "0.1.0",
            "0.2.0-beta.2",
            "0.2.0",
            "0.10.0",
        ];
        for pair in all.windows(2) {
            assert!(
                newer(pair[1], pair[0]) && !newer(pair[0], pair[1]),
                "{pair:?}"
            );
        }
        assert!(!newer("latest", "0.1.0") && !newer("0.1.0", "0.1.0"));
    }

    #[test]
    fn only_a_signed_list_and_an_intact_package_count() {
        let (shelf_at, home) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        installed(home.path());
        let place = shelf(shelf_at.path(), "9.0.0");
        let release = place.list().unwrap().remove(0);
        place.fetch(&release, home.path()).unwrap();
        assert_eq!(text(home.path()), ["old", "old"]);
        assert_eq!(text(&home.path().join(NEXT)), ["new", "new"]);

        fs::write(shelf_at.path().join("new.zip"), "damaged").unwrap();
        assert!(place.fetch(&release, home.path()).is_err());
        let list = shelf_at.path().join("updates.json");
        let changed = fs::read_to_string(&list).unwrap().replace("9.0.0", "9.0.1");
        fs::write(&list, changed).unwrap();
        assert!(place.list().unwrap_err().contains("isn't signed"));
        // A package can't touch what isn't its own.
        for bad in ["data/x", "Before/x", "../x", "update.json"] {
            let bytes = package(&[(&program(), "new"), (bad, "x")]);
            assert!(unpack(&bytes, &home.path().join(NEXT)).is_err(), "{bad}");
            assert!(!home.path().join(NEXT).exists());
        }
        assert!(unpack(&package(&[("other", "x")]), &home.path().join(NEXT)).is_err());
    }

    #[test]
    fn a_new_version_takes_over_and_the_old_one_can_return() {
        let (shelf_at, home) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let home = home.path();
        installed(home);
        fs::create_dir(home.join(crate::PORTABLE_DATA)).unwrap();
        let place = shelf(shelf_at.path(), "9.0.0");
        let mut updates = Updates {
            place: Some(place),
            home: home.into(),
            busy: false,
            found: None,
            ready: String::new(),
        };
        assert!(updates.use_it().is_err() && updates.go_back().is_err());
        let done = updates.look().unwrap().run();
        updates.done(done).unwrap();
        let done = updates.get(false).unwrap().run();
        updates.done(done).unwrap();
        updates.use_it().unwrap();
        assert_eq!(text(home), ["new", "new"]);
        assert!(!home.join("addon/gone.txt").exists());
        assert_eq!(before(home).as_deref(), Some(NOW));
        assert!(!begin(home).unwrap());
        assert!(works(home).unwrap().contains("9.0.0"));
        assert!(works(home).is_none());
        // Back, and forward again.
        updates.go_back().unwrap();
        assert_eq!(text(home), ["old", "old"]);
        assert_eq!(before(home).as_deref(), Some("9.0.0"));
        assert!(home.join("addon/gone.txt").exists());
        works(home).unwrap();
        // Also while another version waits.
        let done = updates.get(false).unwrap().run();
        updates.done(done).unwrap();
        updates.go_back().unwrap();
        assert_eq!(text(home), ["new", "new"]);
        assert_eq!(text(&home.join(BEFORE)), ["old", "old"]);
        assert!(updates.use_it().is_err());
        assert!(home.join(crate::PORTABLE_DATA).exists());
    }

    #[test]
    fn a_swap_that_was_cut_off_is_undone() {
        let home = tempfile::tempdir().unwrap();
        let home = home.path();
        installed(home);
        unpack(
            &package(&[(&program(), "new"), ("addon/kestrel.jar", "new")]),
            &home.join(NEXT),
        )
        .unwrap();
        put(home, "9.0.0").unwrap();
        // As if the power went away after the first part.
        let state = State {
            step: Step::Swapping,
            ..State::read(home).unwrap()
        };
        fs::rename(home.join(program()), home.join(NEXT).join(program())).unwrap();
        fs::rename(home.join(BEFORE).join(program()), home.join(program())).unwrap();
        state.mend(home);
        assert_eq!(text(home), ["old", "old"]);
        assert_eq!(text(&home.join(NEXT)), ["new", "new"]);
    }

    /// Real programs: a version that closes at once, and one that shows itself.
    #[cfg(unix)]
    #[test]
    fn a_version_that_does_not_start_gives_way_to_the_old_one() {
        use std::os::unix::fs::PermissionsExt;
        let home = tempfile::tempdir().unwrap();
        let home = home.path();
        let write = |folder: &Path, text: &str| {
            fs::create_dir_all(folder).unwrap();
            let file = folder.join(program());
            fs::write(&file, format!("#!/bin/sh\n{text}\n")).unwrap();
            fs::set_permissions(&file, fs::Permissions::from_mode(0o755)).unwrap();
        };
        let back = home.join("ran");
        write(home, &format!("touch '{}'", back.display()));
        write(&home.join(NEXT), "exit 3");
        put(home, "9.0.0").unwrap();
        hand_over(home, &[]).unwrap();
        while !back.exists() {
            thread::sleep(Duration::from_millis(20));
        }
        assert!(works(home).unwrap().contains("didn't start"));
        assert_eq!(before(home).as_deref(), Some("9.0.0"));

        // The power went away while it was starting, more than once.
        write(&home.join(NEXT), "exit 3");
        put(home, "9.0.0").unwrap();
        assert!(!begin(home).unwrap() && !begin(home).unwrap());
        assert!(begin(home).unwrap());
        assert!(works(home).unwrap().contains("is back"));
    }
}
