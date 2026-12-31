//! Every profile's own files: how the launcher looks, Sparrow's options, its part
//! of Minecraft's options, and the HUD and menus the player arranged.
//!
//! ```text
//! profiles/<id>/        one folder for each profile, with the files in `FILES`
//! backups/<name>/       a copy of one profile and `backup.json`, which describes it
//! backups/before-profiles-<time>/   everything as it was before the first of these
//! minecraft/game/options.txt        belongs to the profile in `kestrel-profile` there
//! ```
use crate::{Error, Result, disk, looks, minecraft};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value as Json, json};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs, io,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

pub const FOLDER: &str = "profiles";
pub const BACKUPS: &str = "backups";
const LOOK: &str = "profile.json";
const KESTREL: &str = "kestrel-options.json";
const MINECRAFT: &str = "options.txt";
const FILES: [&str; 7] = [LOOK, KESTREL, MINECRAFT, HUD[0], HUD[1], HUD[2], HUD[3]];
/// The player's own HUD and menus, and what each was made from.
const HUD: [&str; 4] = ["hud.kui", "game.kui", "from-hud.kui", "from-game.kui"];
/// A picture beside the profile's own HUD, which shows it.
pub(crate) fn is_picture(name: &str) -> bool {
    let end = [".png", ".jpg", ".jpeg"].iter().any(|e| name.ends_with(e));
    end && !name.contains('/') && crate::share::valid_path(name)
}
const ABOUT: &str = "backup.json";
/// Names the profile whose settings are in the game's folder.
const MARK: &str = "kestrel-profile";
const LIMIT: usize = 8 << 20;
/// How many backups Sparrow keeps that it made by itself, for each profile,
/// unless the player wants more.
pub const AUTOMATIC: usize = 10;
const DAY: u64 = 24 * 60 * 60;

/// Who a profile plays as. This only names the account. It holds no sign-in.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Player {
    pub id: String,
    pub name: String,
}

/// What the launcher keeps for one profile.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Look {
    schema: u32,
    pub theme: String,
    #[serde(default)]
    pub light: bool,
    /// Without one, the profile plays as whoever is signed in.
    #[serde(default)]
    pub account: Option<Player>,
}
impl Look {
    pub fn new(theme: &str, light: bool) -> Self {
        Self {
            schema: 1,
            theme: theme.into(),
            light,
            account: None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Why {
    /// The player asked for it.
    Made,
    /// Before profiles had their own files.
    Update,
    /// Before another backup took its place.
    Restore,
    /// Before the profile was deleted.
    Delete,
    /// Once a day, when something changed.
    Daily,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct About {
    schema: u32,
    profile: u64,
    name: String,
    why: Why,
    /// Seconds since 1970.
    made: u64,
    /// Plugin choices, the way the plugins' own file has them.
    plugins: serde_json::Value,
    /// Every file and its checksum.
    files: BTreeMap<String, String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Backup {
    /// Its folder's name.
    pub id: String,
    pub profile: u64,
    pub name: String,
    pub why: Why,
    pub made: u64,
    pub bytes: u64,
}

/// A backup whose files were all checked.
#[derive(Debug)]
pub struct Checked {
    about: About,
    files: BTreeMap<String, Vec<u8>>,
}
/// Camera settings. They are the player's own, so they go with the game settings
/// and not with the look they are saved beside.
pub const CAMERA: [&str; 6] = ["fov", "bobbing", "distance", "shoulder", "hand", "hand_fov"];
/// What Sparrow's options hold about the look, and about the game.
const LOOKS: [&str; 7] = ["pack", "preset", "shader", "looks", "own", "last", "taken"];
/// Of these, what says nothing about how the look is.
const ASIDE: [&str; 3] = ["shader", "last", "taken"];
const GAME: [&str; 3] = ["game", "favorites", "recent"];

/// A part of a profile that another one can take over.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Game,
    Look,
    Hud,
}
pub(crate) type Files = BTreeMap<String, Vec<u8>>;

/// What to show about a profile.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Facts {
    pub fov: f64,
    pub chunks: u32,
    /// How many keys aren't the ones Minecraft starts with.
    pub keys: usize,
    /// The name of its look, and whether the player changed it.
    pub look: String,
    pub changed: bool,
    /// Whether the player changed the HUD, and the menus.
    pub hud: bool,
    pub menu: bool,
}

fn kestrel(files: &Files) -> Option<Map<String, Json>> {
    let mut all = serde_json::from_slice(files.get(KESTREL)?).ok()?;
    looks::renew(&mut all);
    Some(all)
}
fn fresh() -> Map<String, Json> {
    Map::from_iter([("schema".into(), looks::SCHEMA.into())])
}
pub(crate) fn facts(files: &Files) -> Facts {
    let game = minecraft::own(files.get(MINECRAFT).map_or(&[], |b| b));
    let number = |key: &str| game.get(key).and_then(|v| v.parse::<f64>().ok());
    let kestrel = kestrel(files).unwrap_or_default();
    let look = looks::now(&kestrel).1;
    let fresh = minecraft::own(&[]);
    let keys = game.iter().filter(|(k, v)| {
        let first = fresh.get(*k);
        k.starts_with("key_") && first.is_some_and(|f| f != *v)
    });
    let shader = kestrel.get("shader").and_then(Json::as_object);
    let mut edits = shader.into_iter().flatten();
    Facts {
        keys: keys.count(),
        changed: edits.any(|e| !CAMERA.contains(&&**e.0)),
        // Minecraft keeps the angle as a place on its slider.
        fov: (number("fov").unwrap_or(0.) * 40. + 70.).round(),
        chunks: number("renderDistance").unwrap_or(12.) as u32,
        look,
        hud: files.contains_key("hud.kui"),
        menu: files.contains_key("game.kui"),
    }
}
/// Everything a part consists of, to see whether two are the same.
fn contents(files: &Files, part: Part) -> Json {
    let all = kestrel(files).unwrap_or_default();
    let camera = |inside: bool| -> Map<String, Json> {
        let shader = all.get("shader").and_then(Json::as_object);
        let wanted = shader
            .into_iter()
            .flatten()
            .filter(|s| CAMERA.contains(&&**s.0) == inside);
        wanted.map(|(k, v)| (k.clone(), v.clone())).collect()
    };
    match part {
        // What was used last says nothing about the settings.
        Part::Game => json!([
            minecraft::own(files.get(MINECRAFT).map_or(&[], |b| b)),
            all.get("game"),
            camera(true)
        ]),
        Part::Look => {
            let rest = LOOKS.iter().filter(|k| !ASIDE.contains(k));
            let rest: Vec<_> = rest.map(|k| all.get(*k)).collect();
            json!([rest, camera(false)])
        }
        Part::Hud => json!([files.get("hud.kui"), files.get("game.kui")]),
    }
}
fn move_part(from: &Files, to: &mut Files, part: Part) -> Result<()> {
    let mut whole: Vec<&str> = Vec::new();
    match part {
        Part::Hud => whole.extend(HUD),
        Part::Game => whole.push(MINECRAFT),
        Part::Look => {}
    }
    if part == Part::Hud {
        to.retain(|name, _| !is_picture(name));
        let pictures = from.iter().filter(|f| is_picture(f.0));
        to.extend(pictures.map(|(n, b)| (n.clone(), b.clone())));
    }
    for name in whole {
        match from.get(name) {
            Some(bytes) => to.insert(name.into(), bytes.clone()),
            None => to.remove(name),
        };
    }
    let keys = match part {
        Part::Hud => return Ok(()),
        Part::Game => &GAME[..],
        Part::Look => &LOOKS[..],
    };
    let read = |files: &Files| match files.get(KESTREL) {
        None => Ok(fresh()),
        Some(_) => kestrel(files).ok_or(Error::Invalid(
            "The options of one of the profiles are damaged, so nothing was changed.",
        )),
    };
    let (theirs, mut mine) = (read(from)?, read(to)?);
    let shader = |all: &Map<String, Json>| {
        let found = all.get("shader").and_then(Json::as_object);
        found.cloned().unwrap_or_default()
    };
    // The camera sits among the look's values, but goes with the game.
    let taken = |id: &str| CAMERA.contains(&id) == (part == Part::Game);
    let mut values = shader(&mine);
    values.retain(|id, _| !taken(id));
    values.extend(shader(&theirs).into_iter().filter(|(id, _)| taken(id)));
    for key in keys {
        match theirs.get(*key) {
            Some(value) => mine.insert((*key).into(), value.clone()),
            None => mine.remove(*key),
        };
    }
    mine.insert("shader".into(), values.into());
    let text = serde_json::to_vec_pretty(&mine)
        .map_err(|_| Error::Invalid("Could not write the options."))?;
    to.insert(KESTREL.into(), text);
    Ok(())
}
/// What a file for other people can have.
pub(crate) const SHARED_FILES: [&str; 4] = [KESTREL, MINECRAFT, "hud.kui", "game.kui"];
/// Take out everything that says something about the player or their computer, or
/// that Sparrow doesn't know.
pub(crate) fn clean(files: &mut Files) -> Result<()> {
    files.retain(|name, _| SHARED_FILES.contains(&&**name) || is_picture(name));
    if let Some(lines) = files.get_mut(MINECRAFT) {
        *lines = minecraft::known(lines);
    }
    if files.contains_key(KESTREL) {
        let mut all = kestrel(files).ok_or(Error::Invalid("These options are damaged."))?;
        let known = |k: &str| k != "recent" && (GAME.contains(&k) || LOOKS.contains(&k));
        all.retain(|k, _| k == "schema" || known(k));
        let text = serde_json::to_vec_pretty(&all)
            .map_err(|_| Error::Invalid("Could not write the options."))?;
        files.insert(KESTREL.into(), text);
    }
    Ok(())
}
/// The folder of the shader pack that a look uses. Empty for Sparrow's.
pub(crate) fn pack_of(files: &Files) -> String {
    let all = kestrel(files).unwrap_or_default();
    let pack = all.get("pack").and_then(Json::as_str);
    let pack = pack.filter(|p| !looks::PACKS.contains(p));
    pack.unwrap_or_default().into()
}
/// The folder of a personal theme in the themes folder. Shipped ones have none.
pub fn theme_folder(root: &Path, id: &str) -> Option<PathBuf> {
    let allowed = |c: char| c.is_alphanumeric() || " -_".contains(c);
    let simple =
        |id: &&str| !id.is_empty() && id.len() <= 80 && id.trim() == *id && id.chars().all(allowed);
    let name = id.strip_prefix("my/").filter(simple)?;
    Some(root.join("themes").join(name))
}

impl Checked {
    pub fn facts(&self) -> Facts {
        facts(&self.files)
    }
    /// The theme, tone and account it has.
    pub fn look(&self) -> Option<Look> {
        serde_json::from_slice(self.files.get(LOOK)?).ok()
    }
    pub fn name(&self) -> &str {
        &self.about.name
    }
    pub fn plugins(&self) -> &serde_json::Value {
        &self.about.plugins
    }
    /// Whether a profile still has everything the way it is in here.
    fn same(&self, files: &Files) -> bool {
        let look = |f: &Files| {
            f.get(LOOK)
                .and_then(|b| serde_json::from_slice::<Look>(b).ok())
        };
        let parts = [Part::Game, Part::Look, Part::Hud];
        look(files) == look(&self.files)
            && parts
                .iter()
                .all(|p| contents(files, *p) == contents(&self.files, *p))
    }
}

pub struct Own {
    root: PathBuf,
    game: PathBuf,
    /// The game is another version. Its options have other names and values than those that
    /// profiles keep, so neither side may take over the other's.
    pub other: bool,
    /// How many of its own backups Sparrow keeps for a profile.
    pub keep: usize,
}

/// How long ago something happened, in words.
pub fn ago(what: &str, seconds: u64) -> String {
    let minutes = seconds / 60;
    let count =
        |n: u64, unit: &str| format!("{what} {n} {unit}{} ago", if n == 1 { "" } else { "s" });
    match minutes {
        0 => format!("{what} just now"),
        1..60 => count(minutes, "minute"),
        60..1440 => count(minutes / 60, "hour"),
        _ => count(minutes / 1440, "day"),
    }
}
pub fn now() -> u64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    since.map_or(0, |d| d.as_secs())
}
fn sum(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}
/// The bytes of a file, or `None` if there is no such file.
fn read(path: &Path) -> Result<Option<Vec<u8>>> {
    disk::snapshot_bytes(path, LIMIT)
}
fn clear(folder: &Path) -> io::Result<()> {
    match fs::remove_dir_all(folder) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        done => done,
    }
}
/// Finish or undo a replacement of this profile. What the player keeps there, such as an
/// earlier HUD, moves to the new folder first. If that fails, the old folder stays.
fn finish(folder: &Path) -> io::Result<()> {
    let old = folder.with_extension("old");
    if !old.exists() {
        return Ok(());
    }
    if !folder.exists() {
        return fs::rename(&old, folder);
    }
    for entry in fs::read_dir(&old)? {
        let entry = entry?;
        let to = folder.join(entry.file_name());
        if !FILES.iter().any(|f| entry.file_name() == *f) && !to.exists() {
            fs::rename(entry.path(), to)?;
        }
    }
    clear(&old)
}
/// A name in `folder` that nothing has yet.
fn free(folder: &Path, name: &str) -> PathBuf {
    let mut path = folder.join(name);
    for n in 2.. {
        if !path.exists() {
            break;
        }
        path = folder.join(format!("{name}-{n}"));
    }
    path
}
/// Move a file that can't be used out of the way, and return its new place.
pub fn set_aside(path: &Path) -> Result<PathBuf> {
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    let end = path.extension().unwrap_or_default().to_string_lossy();
    let folder = path.parent().unwrap_or(Path::new("."));
    let mut to = folder.join(format!("{stem}.damaged-{}.{end}", now()));
    for n in 2.. {
        if !to.exists() {
            break;
        }
        to = folder.join(format!("{stem}.damaged-{}-{n}.{end}", now()));
    }
    fs::rename(path, &to)?;
    Ok(to)
}

impl Own {
    /// Open the folders of these profiles. The first time, every profile gets
    /// the settings they all shared until then, after a copy of the old files is
    /// safe. `old` is the look they shared and `plugins` finds a profile's choices.
    /// Returns whether settings were taken over.
    pub fn open(
        root: &Path,
        game: &Path,
        profiles: &[(u64, &str)],
        selected: u64,
        old: &Look,
        plugins: impl Fn(u64) -> serde_json::Value,
    ) -> Result<(Self, bool)> {
        let own = Self {
            root: root.into(),
            game: game.into(),
            other: false,
            keep: AUTOMATIC,
        };
        let all = root.join(FOLDER);
        if all.is_dir() {
            own.recover()?;
            for (id, _) in profiles {
                if !own.folder(*id).is_dir() {
                    own.fresh(*id, old)?;
                }
            }
            return Ok((own, false));
        }
        let had = own.keep_originals()?;
        // Build everything beside its place, so an interruption changes nothing.
        let staged = root.join("profiles.new");
        clear(&staged)?;
        let shared = [
            (KESTREL, game.join(KESTREL)),
            ("hud.kui", root.join("hud.kui")),
            ("game.kui", root.join("game.kui")),
        ];
        let live = read(&game.join(MINECRAFT))?;
        for (id, _) in profiles {
            let to = staged.join(id.to_string());
            fs::create_dir_all(&to)?;
            for (name, from) in &shared {
                if let Some(bytes) = read(from)? {
                    disk::write_whole(&to.join(name), &bytes)?;
                }
            }
            if let Some(live) = &live {
                disk::write_whole(&to.join(MINECRAFT), &minecraft::take(&[], live))?;
            }
            put_look(&to, old)?;
        }
        if live.is_some() {
            own.mark(selected)?;
        }
        fs::rename(&staged, &all)?;
        if had {
            for (id, name) in profiles {
                own.backup(*id, name, Why::Update, plugins(*id))?;
            }
        }
        Ok((own, had))
    }

    /// Copy everything that is about to become part of a profile.
    fn keep_originals(&self) -> Result<bool> {
        let here = ["launcher.json", "profiles.json", "plugins.json"];
        let here = here.iter().chain(&["hud.kui", "game.kui"]);
        let here = here.map(|n| self.root.join(n));
        let game = [KESTREL, MINECRAFT].map(|n| self.game.join(n));
        let mut found = Vec::new();
        for from in here.chain(game) {
            if let Some(bytes) = read(&from)? {
                found.push((from.file_name().unwrap_or_default().to_owned(), bytes));
            }
        }
        if found.is_empty() {
            return Ok(false);
        }
        let backups = self.root.join(BACKUPS);
        fs::create_dir_all(&backups)?;
        let to = free(&backups, &format!("before-profiles-{}", now()));
        fs::create_dir(&to)?;
        for (name, bytes) in found {
            let to = to.join(name);
            disk::write_whole(&to, &bytes)?;
            if read(&to)?.as_deref() != Some(&bytes) {
                return Err(Error::Invalid("Could not keep a copy of your old files."));
            }
        }
        Ok(true)
    }

    /// Finish or undo a replacement that was interrupted.
    fn recover(&self) -> Result<()> {
        for entry in fs::read_dir(self.root.join(FOLDER))? {
            let path = entry?.path();
            match path.extension().and_then(|e| e.to_str()) {
                Some("old") => {
                    let folder = path.with_extension("");
                    // A file that is in use can wait, but a profile can't be missing.
                    let done = finish(&folder);
                    if !folder.exists() {
                        done?;
                    }
                }
                Some("new") => clear(&path)?,
                _ => {}
            }
        }
        Ok(())
    }

    pub fn folder(&self, id: u64) -> PathBuf {
        self.root.join(FOLDER).join(id.to_string())
    }
    /// The launcher's part. A damaged file is set aside, and the message says so.
    pub fn look(&self, id: u64, fallback: &Look) -> Result<(Look, Option<String>)> {
        let path = self.folder(id).join(LOOK);
        let Some(bytes) = read(&path)? else {
            return Ok((fallback.clone(), None));
        };
        match serde_json::from_slice::<Look>(&bytes) {
            Ok(look) if look.schema == 1 => Ok((look, None)),
            Ok(_) => Err(Error::UnsupportedSchema),
            Err(_) => {
                let aside = set_aside(&path)?;
                let say = format!(
                    "This profile's theme and account choice were damaged, so they were reset. The old file is now called {}.",
                    aside.file_name().unwrap_or_default().to_string_lossy()
                );
                Ok((fallback.clone(), Some(say)))
            }
        }
    }
    /// The launcher's part as it is on disk, without repairing anything.
    pub fn peek(&self, id: u64) -> Option<Look> {
        let bytes = read(&self.folder(id).join(LOOK)).ok()??;
        serde_json::from_slice(&bytes).ok()
    }
    pub fn set_look(&self, id: u64, look: &Look) -> Result<()> {
        let folder = self.folder(id);
        fs::create_dir_all(&folder)?;
        put_look(&folder, look)
    }

    /// A profile with Sparrow's and Minecraft's own defaults.
    pub fn fresh(&self, id: u64, look: &Look) -> Result<()> {
        self.replace(id, &BTreeMap::new())?;
        self.set_look(id, look)
    }
    /// Give a new profile everything another one has.
    pub fn copy(&self, from: u64, to: u64) -> Result<()> {
        self.settle()?;
        self.replace(to, &self.files(from)?)
    }
    /// Profiles that were already moved here. The game uses this, because only the
    /// launcher moves old settings.
    pub fn at(root: &Path, game: &Path) -> Option<Self> {
        let (root, game) = (root.to_path_buf(), game.to_path_buf());
        let keep = AUTOMATIC;
        root.join(FOLDER).is_dir().then_some(Self {
            root,
            game,
            other: false,
            keep,
        })
    }
    pub fn facts(&self, id: u64) -> Result<Facts> {
        Ok(facts(&self.files(id)?))
    }
    /// Which parts of a profile a backup would change.
    pub fn differs(&self, backup: &Checked, id: u64) -> Result<Vec<Part>> {
        let now = self.files(id)?;
        let all = [Part::Game, Part::Look, Part::Hud].into_iter();
        let other = |p: &Part| contents(&now, *p) != contents(&backup.files, *p);
        Ok(all.filter(other).collect())
    }
    /// Whether a day went by since the last backup and something is different.
    pub fn due(&self, id: u64, plugins: &Json) -> Result<bool> {
        let (all, _) = self.backups();
        let Some(last) = all.iter().find(|b| b.profile == id) else {
            // A profile that nobody changed yet needs none.
            let files = self.files(id)?;
            return Ok(!plugins.is_null() || files.keys().any(|f| f != LOOK));
        };
        if now().saturating_sub(last.made) < DAY {
            return Ok(false);
        }
        let same = |b: Checked| Ok(b.plugins() == plugins && b.same(&self.files(id)?));
        // A damaged one doesn't count.
        self.check(&last.id)
            .map_or(Ok(false), same)
            .map(|same| !same)
    }
    /// Give a profile one part of another.
    pub fn copy_part(&self, from: u64, to: u64, part: Part) -> Result<()> {
        self.change(to, |files| move_part(&self.files(from)?, files, part))
    }
    /// Parts of a profile for other people, without anything private.
    pub fn share(&self, id: u64, parts: &[Part]) -> Result<crate::share::Shared> {
        let all = self.files(id)?;
        let mut files = Files::new();
        for part in parts {
            move_part(&all, &mut files, *part)?;
        }
        clean(&mut files)?;
        Ok(crate::share::Shared {
            whole: true,
            game: parts.contains(&Part::Game),
            look: parts.contains(&Part::Look),
            hud: parts.contains(&Part::Hud),
            files,
            ..Default::default()
        })
    }
    /// Give a profile parts that someone shared.
    pub fn take_shared(
        &self,
        to: u64,
        shared: &crate::share::Shared,
        parts: &[Part],
    ) -> Result<()> {
        self.change(to, |files| {
            let mut parts = parts.iter();
            parts.try_for_each(|p| move_part(&shared.files, files, *p))
        })
    }
    /// Change some of Minecraft's settings. Not while the game uses the profile.
    pub fn set_game(&self, id: u64, lines: &[(String, String)]) -> Result<()> {
        self.change(id, |files| {
            let old = files.get(MINECRAFT).map_or(&[][..], |b| b);
            let new = minecraft::with(old, lines);
            files.insert(MINECRAFT.into(), new);
            Ok(())
        })
    }
    /// A profile's settings of Minecraft by name.
    pub fn game(&self, id: u64) -> Result<BTreeMap<String, String>> {
        let own = read(&self.folder(id).join(MINECRAFT))?;
        Ok(minecraft::own(&own.unwrap_or_default()))
    }
    /// Change Sparrow's options of a profile.
    pub fn set_kestrel(&self, id: u64, edit: impl FnOnce(&mut Map<String, Json>)) -> Result<()> {
        self.change(id, |files| {
            let mut all = match files.get(KESTREL) {
                None => fresh(),
                Some(_) => kestrel(files).ok_or(Error::Invalid(
                    "This profile's options are damaged, so nothing was changed.",
                ))?,
            };
            edit(&mut all);
            let text = serde_json::to_vec_pretty(&all)
                .map_err(|_| Error::Invalid("Could not write the options."))?;
            files.insert(KESTREL.into(), text);
            Ok(())
        })
    }
    /// Sparrow's options of a profile.
    pub fn kestrel(&self, id: u64) -> Map<String, Json> {
        let files = self.files(id).unwrap_or_default();
        kestrel(&files).unwrap_or_default()
    }
    /// Go back to Sparrow's own HUD and menus.
    pub fn plain_hud(&self, id: u64) -> Result<()> {
        self.change(id, |files| move_part(&Files::new(), files, Part::Hud))
    }
    fn change(&self, id: u64, edit: impl FnOnce(&mut Files) -> Result<()>) -> Result<()> {
        let mut files = self.files(id)?;
        looks::keep_old(&self.folder(id).join(KESTREL))?;
        edit(&mut files)?;
        self.replace(id, &files)?;
        if self.live() == Some(id) {
            self.put_live(id)?;
        }
        Ok(())
    }
    pub fn remove(&self, id: u64) -> Result<()> {
        let folder = self.folder(id);
        clear(&folder.with_extension("old"))?;
        Ok(clear(&folder)?)
    }
    fn files(&self, id: u64) -> Result<BTreeMap<String, Vec<u8>>> {
        let folder = self.folder(id);
        let mut files = BTreeMap::new();
        for name in FILES {
            if let Some(bytes) = read(&folder.join(name))? {
                files.insert(name.into(), bytes);
            }
        }
        for entry in fs::read_dir(&folder).into_iter().flatten().flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            let small = entry.metadata().is_ok_and(|m| m.len() <= LIMIT as u64);
            if is_picture(&name)
                && small
                && files.len() < 100
                && let Some(bytes) = read(&entry.path())?
            {
                files.insert(name, bytes);
            }
        }
        Ok(files)
    }
    /// Swap all of a profile's files at once.
    fn replace(&self, id: u64, files: &BTreeMap<String, Vec<u8>>) -> Result<()> {
        let folder = self.folder(id);
        let (new, old) = (folder.with_extension("new"), folder.with_extension("old"));
        clear(&new)?;
        finish(&folder)?;
        fs::create_dir_all(&new)?;
        for (name, bytes) in files {
            disk::write_whole(&new.join(name), bytes)?;
        }
        if folder.exists() {
            fs::rename(&folder, &old)?;
        }
        if let Err(e) = fs::rename(&new, &folder) {
            // Put the profile back the way it was.
            let _ = fs::rename(&old, &folder);
            return Err(e.into());
        }
        // The profile is in use already. What fails here is tried again next time.
        let _ = finish(&folder);
        Ok(())
    }

    fn mark(&self, id: u64) -> Result<()> {
        Ok(disk::write_whole(
            &self.game.join(MARK),
            id.to_string().as_bytes(),
        )?)
    }
    /// The profile whose settings are in the game's folder.
    pub fn live(&self) -> Option<u64> {
        if self.other {
            return None;
        }
        let text = fs::read_to_string(self.game.join(MARK)).ok()?;
        text.trim().parse().ok()
    }
    /// Take over what the game wrote into its options. Not while it runs.
    pub fn settle(&self) -> Result<()> {
        let Some(id) = self.live().filter(|id| self.folder(*id).is_dir()) else {
            return Ok(());
        };
        let Some(live) = read(&self.game.join(MINECRAFT))? else {
            return Ok(());
        };
        let path = self.folder(id).join(MINECRAFT);
        let old = read(&path)?.unwrap_or_default();
        let new = minecraft::take(&old, &live);
        if new != old {
            disk::write_whole(&path, &new)?;
        }
        Ok(())
    }
    /// Put a profile's settings where the game reads them. Not while it runs.
    pub fn check_out(&self, id: u64) -> Result<()> {
        if self.live() == Some(id) {
            return self.settle();
        }
        self.settle()?;
        self.put_live(id)
    }
    fn put_live(&self, id: u64) -> Result<()> {
        if self.other {
            return Ok(());
        }
        fs::create_dir_all(&self.game)?;
        let path = self.game.join(MINECRAFT);
        let live = read(&path)?.unwrap_or_default();
        let own = read(&self.folder(id).join(MINECRAFT))?.unwrap_or_default();
        // Without a mark, an interruption can't make one profile take another's.
        match fs::remove_file(self.game.join(MARK)) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e.into()),
            _ => {}
        }
        disk::write_whole(&path, &minecraft::give(&live, &own))?;
        self.mark(id)
    }

    pub fn backup(
        &self,
        id: u64,
        name: &str,
        why: Why,
        plugins: serde_json::Value,
    ) -> Result<String> {
        let files = self.files(id)?;
        let made = now();
        let about = About {
            schema: 1,
            profile: id,
            name: name.into(),
            why,
            made,
            plugins,
            files: files.iter().map(|(n, b)| (n.clone(), sum(b))).collect(),
        };
        let all = self.root.join(BACKUPS);
        fs::create_dir_all(&all)?;
        let staged = tempfile::Builder::new().prefix(".new-").tempdir_in(&all)?;
        for (name, bytes) in &files {
            disk::write_whole(&staged.path().join(name), bytes)?;
        }
        let text = serde_json::to_vec_pretty(&about)
            .map_err(|_| Error::Invalid("Could not describe the backup."))?;
        disk::write_whole(&staged.path().join(ABOUT), &text)?;
        let place = free(&all, &format!("{made}-{id}"));
        fs::rename(staged.path(), &place)?;
        // It has moved, so there is nothing left to clean up.
        let _ = staged.keep();
        if why != Why::Made {
            self.thin(id);
        }
        Ok(place
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into())
    }
    /// Let go of the oldest backups that nobody asked for.
    pub fn thin(&self, id: u64) {
        let (all, _) = self.backups();
        let own = all.iter().filter(|b| b.profile == id);
        let own: Vec<_> = own.collect();
        for why in [Why::Restore, Why::Daily] {
            for old in own.iter().filter(|b| b.why == why).skip(self.keep) {
                let _ = clear(&self.root.join(BACKUPS).join(&old.id));
            }
        }
    }
    /// All backups, newest first, and how many folders there can't be read.
    pub fn backups(&self) -> (Vec<Backup>, usize) {
        let (mut all, mut damaged) = (Vec::new(), 0);
        let entries = fs::read_dir(self.root.join(BACKUPS)).into_iter().flatten();
        for entry in entries.flatten() {
            let id = entry.file_name().to_string_lossy().into_owned();
            if id.starts_with('.') || id.starts_with("before-profiles") || !entry.path().is_dir() {
                continue;
            }
            let Ok(about) = about(&entry.path()) else {
                damaged += 1;
                continue;
            };
            let size = |n: &String| fs::metadata(entry.path().join(n)).map_or(0, |m| m.len());
            all.push(Backup {
                bytes: about.files.keys().map(size).sum(),
                id,
                profile: about.profile,
                name: about.name,
                why: about.why,
                made: about.made,
            });
        }
        all.sort_by(|a, b| (b.made, &b.id).cmp(&(a.made, &a.id)));
        (all, damaged)
    }
    fn backup_folder(&self, id: &str) -> Result<PathBuf> {
        // Names come from themes, so only those in the list count.
        let known = self.backups().0.iter().any(|b| b.id == id);
        let folder = self.root.join(BACKUPS).join(id);
        known
            .then_some(folder)
            .ok_or(Error::Invalid("That backup is no longer there."))
    }
    /// Read a backup and make sure that every file in it is whole.
    pub fn check(&self, id: &str) -> Result<Checked> {
        let folder = self.backup_folder(id)?;
        let damaged = || Error::Invalid("This backup is damaged, so nothing was changed.");
        let about = about(&folder)?;
        let mut files = BTreeMap::new();
        for (name, sum_was) in &about.files {
            if !FILES.contains(&&**name) && !is_picture(name) {
                return Err(damaged());
            }
            let bytes = read(&folder.join(name))?.ok_or_else(damaged)?;
            if sum(&bytes) != *sum_was {
                return Err(damaged());
            }
            files.insert(name.clone(), bytes);
        }
        Ok(Checked { about, files })
    }
    /// Give a profile the files of a backup. Back the profile up first.
    pub fn restore(&self, backup: &Checked, to: u64) -> Result<()> {
        self.replace(to, &backup.files)?;
        if self.live() == Some(to) {
            // What the game has now is older than the backup's choice.
            self.put_live(to)?;
        }
        Ok(())
    }
    pub fn remove_backup(&self, id: &str) -> Result<()> {
        Ok(clear(&self.backup_folder(id)?)?)
    }
}

fn put_look(folder: &Path, look: &Look) -> Result<()> {
    let text = serde_json::to_vec_pretty(look)
        .map_err(|_| Error::Invalid("Could not write the profile."))?;
    Ok(disk::write_whole(&folder.join(LOOK), &text)?)
}
fn about(folder: &Path) -> Result<About> {
    let damaged = || Error::Invalid("This backup is damaged, so nothing was changed.");
    let bytes = read(&folder.join(ABOUT))?.ok_or_else(damaged)?;
    let about: About = serde_json::from_slice(&bytes).map_err(|_| damaged())?;
    if about.schema != 1 {
        return Err(Error::UnsupportedSchema);
    }
    Ok(about)
}

#[cfg(test)]
mod tests {
    use super::*;

    const OPTIONS: &[u8] =
        b"fov:0.5\nlang:de_DE\nkey_key.jump:57\nresourcePacks:[\"Caf\xe9.zip\"]\n";

    fn old_player(root: &Path) -> PathBuf {
        let game = root.join("minecraft/game");
        fs::create_dir_all(&game).unwrap();
        fs::write(game.join(MINECRAFT), OPTIONS).unwrap();
        fs::write(game.join(KESTREL), "{\"schema\":1}").unwrap();
        fs::write(root.join("hud.kui"), "my hud").unwrap();
        fs::write(root.join("launcher.json"), "{}").unwrap();
        fs::write(root.join("account.bin"), "secret").unwrap();
        game
    }
    fn open(root: &Path, game: &Path) -> (Own, bool) {
        let look = Look::new("my/Mine", true);
        let plugins = |id: u64| json!({"on": {"zoom": id == 1}});
        let list = [(1, "Default"), (2, "Bed Wars")];
        Own::open(root, game, &list, 1, &look, plugins).unwrap()
    }
    fn names(folder: &Path) -> Vec<String> {
        let all = fs::read_dir(folder).unwrap().flatten();
        let mut all: Vec<_> = all
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        all.sort();
        all
    }

    #[test]
    fn old_settings_reach_every_profile_after_a_copy() {
        let dir = tempfile::tempdir().unwrap();
        let game = old_player(dir.path());
        let (own, had) = open(dir.path(), &game);
        assert!(had);
        // The game's file is the same to the byte, and so are the originals.
        assert_eq!(fs::read(game.join(MINECRAFT)).unwrap(), OPTIONS);
        let kept = names(&dir.path().join(BACKUPS));
        let kept = kept.iter().find(|n| n.starts_with("before")).unwrap();
        let kept = dir.path().join(BACKUPS).join(kept);
        assert_eq!(
            names(&kept),
            ["hud.kui", KESTREL, "launcher.json", MINECRAFT]
        );
        assert_eq!(fs::read(kept.join(MINECRAFT)).unwrap(), OPTIONS);
        for id in [1, 2] {
            let look = own.look(id, &Look::new("", false)).unwrap().0;
            assert_eq!(look, Look::new("my/Mine", true));
            assert_eq!(fs::read(own.folder(id).join("hud.kui")).unwrap(), b"my hud");
            let own = fs::read(own.folder(id).join(MINECRAFT)).unwrap();
            assert!(!own.windows(4).any(|w| w == b"lang") && own.contains(&0xe9));
        }
        assert_eq!(own.live(), Some(1));
        assert_eq!(own.backups().0.len(), 2);
        assert_eq!(own.check(&own.backups().0[0].id).unwrap().files.len(), 4);
        // It happens once.
        assert!(!open(dir.path(), &game).1);
        assert_eq!(own.backups().0.len(), 2);
    }

    #[test]
    fn an_interrupted_move_starts_again() {
        let dir = tempfile::tempdir().unwrap();
        let game = old_player(dir.path());
        fs::create_dir_all(dir.path().join("profiles.new/1")).unwrap();
        fs::write(dir.path().join("profiles.new/1/hud.kui"), "half").unwrap();
        let (own, had) = open(dir.path(), &game);
        assert!(had);
        assert_eq!(fs::read(own.folder(1).join("hud.kui")).unwrap(), b"my hud");
        assert!(!dir.path().join("profiles.new").exists());
        // The same for a profile that was being replaced.
        fs::rename(own.folder(2), own.folder(2).with_extension("old")).unwrap();
        fs::create_dir(own.folder(2).with_extension("new")).unwrap();
        open(dir.path(), &game);
        assert_eq!(names(&dir.path().join(FOLDER)), ["1", "2"]);
        assert_eq!(fs::read(own.folder(2).join("hud.kui")).unwrap(), b"my hud");
        // Cut off after the swap, before the player's own files moved over.
        let old = own.folder(2).with_extension("old");
        fs::create_dir(&old).unwrap();
        fs::write(old.join("hud.kui"), "replaced").unwrap();
        fs::write(old.join("hud.old.kui"), "earlier").unwrap();
        open(dir.path(), &game);
        assert_eq!(names(&dir.path().join(FOLDER)), ["1", "2"]);
        assert_eq!(fs::read(own.folder(2).join("hud.kui")).unwrap(), b"my hud");
        let earlier = fs::read(own.folder(2).join("hud.old.kui")).unwrap();
        assert_eq!(earlier, b"earlier");
    }

    #[test]
    fn the_game_gets_the_settings_of_the_profile_it_starts_with() {
        let dir = tempfile::tempdir().unwrap();
        let game = old_player(dir.path());
        let (own, _) = open(dir.path(), &game);
        let live = || {
            let bytes = fs::read(game.join(MINECRAFT)).unwrap();
            String::from_utf8_lossy(&bytes).into_owned()
        };
        own.check_out(2).unwrap();
        assert_eq!(own.live(), Some(2));
        // The player changes one of each kind in the game.
        let changed = live().replace("fov:0.5", "fov:1.0");
        let changed = changed.replace("de_DE", "fr_FR");
        fs::write(game.join(MINECRAFT), changed).unwrap();
        own.check_out(1).unwrap();
        assert!(live().contains("fov:0.5\n") && live().contains("lang:fr_FR\n"));
        own.check_out(2).unwrap();
        assert!(live().contains("fov:1.0\n") && live().contains("lang:fr_FR\n"));
        // Nothing of the last profile stays in one that starts from scratch.
        own.fresh(3, &Look::new("kestrel", false)).unwrap();
        own.check_out(3).unwrap();
        // Nothing of the profile before it stays.
        assert!(
            live().starts_with("lang:fr_FR\nfov:0.0\n") && live().contains("key_key.jump:57\n")
        );
        // Half a file, from a crash while saving, doesn't take settings away.
        own.check_out(2).unwrap();
        fs::write(game.join(MINECRAFT), "fov:0.2\nkey_key.ju").unwrap();
        own.settle().unwrap();
        let kept = fs::read(own.folder(2).join(MINECRAFT)).unwrap();
        let kept = String::from_utf8_lossy(&kept);
        assert!(kept.contains("fov:0.2\n") && kept.contains("key_key.jump:57\n"));
    }

    #[test]
    fn another_version_keeps_its_own_options() {
        let dir = tempfile::tempdir().unwrap();
        let (root, game) = (dir.path().join("root"), dir.path().join("other"));
        fs::create_dir_all(root.join(FOLDER)).unwrap();
        fs::create_dir_all(&game).unwrap();
        let theirs = "key_key.jump:key.keyboard.space\n";
        fs::write(game.join(MINECRAFT), theirs).unwrap();
        // Even a mark from somewhere else changes nothing.
        fs::write(game.join(MARK), "1").unwrap();
        let mut own = Own::at(&root, &game).unwrap();
        own.other = true;
        for id in [1, 2] {
            own.fresh(id, &Look::new("kestrel", false)).unwrap();
            own.check_out(id).unwrap();
        }
        own.settle().unwrap();
        assert_eq!(fs::read_to_string(game.join(MINECRAFT)).unwrap(), theirs);
        assert!(!own.folder(1).join(MINECRAFT).exists());
    }

    #[test]
    fn backups_bring_a_profile_back() {
        let dir = tempfile::tempdir().unwrap();
        let game = old_player(dir.path());
        let (own, _) = open(dir.path(), &game);
        own.settle().unwrap();
        let choices = json!({"on": {"zoom": true}});
        let id = own
            .backup(1, "Default", Why::Made, choices.clone())
            .unwrap();
        let place = dir.path().join(BACKUPS).join(&id);
        assert!(!names(&place).iter().any(|n| n.contains("account")));
        fs::write(own.folder(1).join("hud.kui"), "worse").unwrap();
        fs::write(own.folder(1).join("old-hud.kui"), "earlier").unwrap();
        fs::write(game.join(MINECRAFT), "fov:0.9\nlang:de_DE\n").unwrap();
        let found = own.check(&id).unwrap();
        assert_eq!((found.name(), found.plugins()), ("Default", &choices));
        own.restore(&found, 1).unwrap();
        assert_eq!(fs::read(own.folder(1).join("hud.kui")).unwrap(), b"my hud");
        assert!(own.folder(1).join("old-hud.kui").exists());
        // The game has them right away too.
        let live = fs::read(game.join(MINECRAFT)).unwrap();
        assert!(live.windows(8).any(|w| w == b"fov:0.5\n"));
        // A changed file makes a backup useless, and says so.
        fs::write(place.join("hud.kui"), "changed").unwrap();
        assert!(own.check(&id).unwrap_err().to_string().contains("damaged"));
        fs::write(place.join(ABOUT), "{").unwrap();
        assert_eq!(own.backups().1, 1);
        assert!(own.check("../profiles/1").is_err());
        assert!(own.remove_backup("..").is_err());
    }

    #[test]
    fn parts_move_on_their_own() {
        let dir = tempfile::tempdir().unwrap();
        let game = old_player(dir.path());
        let (own, _) = open(dir.path(), &game);
        let put = |id: u64, name: &str, text: &str| {
            fs::write(own.folder(id).join(name), text).unwrap();
        };
        put(
            2,
            KESTREL,
            r#"{"schema":1,"game":{"calm":true},"preset":"mine","shader":{"fov":90,"rays":true},
            "own":[{"id":"mine","label":"Evening","from":"balanced","values":{}}]}"#,
        );
        put(2, MINECRAFT, "fov:0.5\nrenderDistance:16\n");
        put(2, "hud.kui", "tidy");
        let first = own.facts(1).unwrap();
        assert_eq!(
            (first.fov, first.chunks, &*first.look),
            (90., 12, "Classic fancy")
        );
        assert!(first.hud && !first.menu);
        let backup = own.backup(1, "Default", Why::Made, json!({})).unwrap();
        own.copy_part(2, 1, Part::Look).unwrap();
        let options = || kestrel(&own.files(1).unwrap()).unwrap();
        assert_eq!(own.facts(1).unwrap().look, "Evening");
        assert_eq!(options()["shader"], json!({"rays": true}));
        assert!(!options().contains_key("game"));
        let checked = own.check(&backup).unwrap();
        assert_eq!(own.differs(&checked, 1).unwrap(), [Part::Look]);
        own.copy_part(2, 1, Part::Game).unwrap();
        assert_eq!(options()["shader"], json!({"rays": true, "fov": 90}));
        assert_eq!(options()["game"]["calm"], true);
        // It is the one in the game, which reads its own file.
        let live = fs::read_to_string(game.join(MINECRAFT)).unwrap_or_default();
        assert!(live.contains("renderDistance:16\n") && live.contains("lang:de_DE\n"));
        own.copy_part(2, 1, Part::Hud).unwrap();
        assert_eq!(fs::read(own.folder(1).join("hud.kui")).unwrap(), b"tidy");
        let all = [Part::Game, Part::Look, Part::Hud];
        assert_eq!(own.differs(&checked, 1).unwrap(), all);
        own.plain_hud(1).unwrap();
        assert!(!own.facts(1).unwrap().hud && own.facts(2).unwrap().hud);
        own.restore(&checked, 1).unwrap();
        assert!(own.differs(&checked, 1).unwrap().is_empty());
        put(2, KESTREL, "{oops");
        assert!(own.copy_part(2, 1, Part::Look).is_err());
        assert!(own.differs(&checked, 1).unwrap().is_empty());
    }

    #[test]
    fn only_backups_nobody_asked_for_go_away() {
        let dir = tempfile::tempdir().unwrap();
        let (own, had) = open(dir.path(), &dir.path().join("game"));
        assert!(!had && own.backups().0.is_empty());
        for _ in 0..AUTOMATIC + 3 {
            own.backup(1, "Default", Why::Restore, json!({})).unwrap();
            own.backup(1, "Default", Why::Made, json!({})).unwrap();
        }
        let all = own.backups().0;
        let count = |why| all.iter().filter(|b| b.why == why).count();
        assert_eq!(count(Why::Restore), AUTOMATIC);
        assert_eq!(count(Why::Made), AUTOMATIC + 3);
    }

    #[test]
    fn a_day_later_a_change_is_worth_a_backup() {
        let dir = tempfile::tempdir().unwrap();
        let game = old_player(dir.path());
        let (own, _) = open(dir.path(), &game);
        let none = json!(null);
        own.fresh(3, &Look::new("kestrel", false)).unwrap();
        assert!(!own.due(3, &none).unwrap());
        fs::write(own.folder(3).join("hud.kui"), "mine").unwrap();
        assert!(own.due(3, &none).unwrap());
        let id = own.backup(3, "New", Why::Daily, none.clone()).unwrap();
        fs::write(own.folder(3).join("hud.kui"), "newer").unwrap();
        assert!(!own.due(3, &none).unwrap());
        // Make it a day old.
        let about = dir.path().join(BACKUPS).join(&id).join(ABOUT);
        let mut old: Json = serde_json::from_slice(&fs::read(&about).unwrap()).unwrap();
        old["made"] = (now() - DAY).into();
        fs::write(&about, old.to_string()).unwrap();
        assert!(own.due(3, &none).unwrap());
        fs::write(own.folder(3).join("hud.kui"), "mine").unwrap();
        assert!(!own.due(3, &none).unwrap());
        assert!(own.due(3, &json!({"on": {"zoom": true}})).unwrap());
    }

    #[test]
    fn a_damaged_choice_is_set_aside() {
        let dir = tempfile::tempdir().unwrap();
        let (own, _) = open(dir.path(), &dir.path().join("game"));
        fs::write(own.folder(1).join(LOOK), "{oops").unwrap();
        let (look, say) = own.look(1, &Look::new("kestrel", false)).unwrap();
        assert_eq!(look.theme, "kestrel");
        assert!(say.unwrap().contains("profile.damaged-"));
        let kept = names(&own.folder(1));
        let kept = kept.iter().find(|n| n.contains("damaged")).unwrap();
        assert_eq!(fs::read(own.folder(1).join(kept)).unwrap(), b"{oops");
    }
}
