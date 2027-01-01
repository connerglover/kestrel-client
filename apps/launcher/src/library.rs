//! Everything the launcher remembers. Themes see it as data and change it through actions.
use crate::{
    files::{self, Listing},
    last::{self, Last, Now},
    launch,
    sources::{self, Offer, Sources},
    themes,
};
use kestrel_account::Account;
use kestrel_interface::Value;
use kestrel_plugins::{
    About, Choices, Kind, Setting,
    about::{self, Found},
    choices, panel,
};
pub use kestrel_store::write_whole;
use kestrel_store::{
    Kept, Store, cosmetics, looks,
    machine::Mine,
    own::{self, Backup, Checked, Facts, Look, Own, Part, Player, Why},
    rules::{At, Rules},
    share::Shared,
};
use serde::{Deserialize, Serialize};
use serde_json::Map;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs, io,
    path::{Path, PathBuf},
};

pub type Result<T> = std::result::Result<T, String>;
const FILE: &str = "launcher.json";
const LIMIT: u64 = 1 << 20;
const MOST: usize = 64;
/// Settings of the game itself, by the names that themes use for them.
const SENSITIVITY: &str = "game.sensitivity";
const QUICK_KEY: &str = "game.quick";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Build {
    pub id: u64,
    pub name: String,
    pub program: PathBuf,
    #[serde(default)]
    pub options: String,
    /// Open a terminal with the game, for builds that take typed commands.
    #[serde(default)]
    pub terminal: bool,
    /// The game from Mojang with Sparrow added, which the launcher downloads itself.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub official: bool,
}
impl Build {
    /// The private Rust port, which plays with the player's account. No package knows it.
    pub fn port(&self) -> bool {
        let named = self
            .program
            .file_stem()
            .is_some_and(|n| n == "mc189-client");
        cfg!(feature = "port") && !self.official && named
    }
    /// The Rust build of Minecraft 26.4.1.
    pub fn newer(&self) -> bool {
        !self.official && kestrel_stock::is_newer(&self.program)
    }
    /// Whether it needs Minecraft's files and someone who is signed in.
    pub fn signed(&self) -> bool {
        self.official || self.port() || self.newer()
    }
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Server {
    pub id: u64,
    pub name: String,
    pub address: String,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum After {
    #[default]
    Hide,
    Stay,
    Close,
}

/// Code and own name of every language the launcher speaks.
fn languages() -> impl Iterator<Item = (&'static str, &'static str)> {
    let others = kestrel_interface::words::LANGUAGES.iter();
    std::iter::once(("en", "English")).chain(others.map(|l| (l.0, l.1)))
}

/// Something that was taken out of a list, with its place in there.
#[derive(Clone, Debug)]
pub enum Taken {
    Server(usize, Server),
    /// Also says whether it was in use.
    Build(usize, Build, bool),
    Rule(usize, kestrel_store::rules::Rule),
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Saved {
    schema: u32,
    next: u64,
    pub player: String,
    /// The tone and theme from before every profile had its own.
    light: bool,
    pub calm: bool,
    /// Clicks when something is pressed.
    pub sounds: bool,
    /// Launch control opens by itself after Play.
    pub launch: bool,
    /// How large the launcher is, in percent.
    pub larger: u32,
    /// The code of the language it speaks, such as "de".
    pub language: String,
    pub after: After,
    /// Back up profiles once a day.
    daily: bool,
    /// Offer to start without plugins after a crash.
    offer: bool,
    /// How many backups Sparrow keeps that nobody asked for. 0 is all of them.
    keep: usize,
    /// The first setup isn't finished yet.
    #[serde(default)]
    pub setup: bool,
    /// Look for a new version of Sparrow when the launcher opens.
    pub updates: bool,
    /// Offer versions that are still being tested.
    pub tests: bool,
    /// The version that the player doesn't want.
    pub skip: String,
    /// How Minecraft starts on this computer.
    pub start: crate::starting::Start,
    theme: String,
    pub builds: Vec<Build>,
    pub build: Option<u64>,
    /// The Rust build to return to after using the Java game.
    rust: Option<u64>,
    pub servers: Vec<Server>,
    /// Saved states by theme.
    pub states: BTreeMap<String, BTreeMap<String, serde_json::Value>>,
}
impl Default for Saved {
    fn default() -> Self {
        Self {
            schema: 1,
            next: 1,
            player: "Player".into(),
            light: false,
            calm: false,
            sounds: true,
            launch: true,
            larger: 100,
            language: "en".into(),
            after: After::Hide,
            daily: true,
            offer: true,
            keep: own::AUTOMATIC,
            setup: false,
            updates: false,
            tests: false,
            skip: String::new(),
            start: Default::default(),
            theme: crate::themes::DEFAULT.into(),
            builds: Vec::new(),
            build: None,
            rust: None,
            servers: Vec::new(),
            states: BTreeMap::new(),
        }
    }
}

pub struct Library {
    pub root: PathBuf,
    pub saved: Saved,
    /// Everyone who is signed in.
    pub accounts: Vec<Account>,
    /// When the file with them was written that they come from.
    accounts_from: Option<std::time::SystemTime>,
    /// The id of the one to play with, unless a profile has its own.
    chosen: Option<String>,
    profiles: Store,
    plugins: Vec<About>,
    /// Plugins the player added.
    added: BTreeSet<String>,
    /// Earlier versions of those, by id.
    versions: BTreeMap<String, Vec<about::Version>>,
    choices: Choices,
    /// Which profile the game uses for which server or world.
    rules: Kept<Rules>,
    pub sources: Sources,
    own: Own,
    /// The selected profile's theme, tone and account.
    pub look: Look,
    backups: Vec<Backup>,
    /// How many backups can't be read.
    broken: usize,
    /// What to show about each profile.
    facts: BTreeMap<u64, (Facts, Look)>,
    /// How many megabytes the game gets when the player leaves it to Sparrow.
    automatic: u32,
    /// The game's menus are arranged like Minecraft's.
    familiar: bool,
    /// A file that could not be read when the launcher opened, and what was done.
    pub damaged: Option<(String, PathBuf)>,
    /// What restoring the backup that the player looks at would change.
    preview: Value,
    /// What servers of the list said about who is playing.
    pub status: BTreeMap<u64, String>,
}

fn file_name(path: &Path) -> String {
    let name = path.file_name().unwrap_or_default();
    name.to_string_lossy().into_owned()
}
fn stored(e: kestrel_store::Error) -> String {
    e.to_string()
}
/// Sparrow's own plugins. They sit in the add-on, which the game reads too.
fn own_plugins(_root: &Path) -> PathBuf {
    #[cfg(test)]
    return _root.join("own");
    #[cfg(not(test))]
    crate::launch::addon().map_or_else(|_| PathBuf::new(), |a| a.with_file_name("plugins"))
}

fn clean_name(name: &str) -> Result<String> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > 40 || name.chars().any(char::is_control) {
        return Err("Use a name of up to 40 characters.".into());
    }
    Ok(name.into())
}

/// A host name or IP address with an optional port. Never starts like an option.
fn clean_address(address: &str) -> Result<String> {
    let address = address.trim();
    let allowed = |b: u8| b.is_ascii_alphanumeric() || b".-_:[]".contains(&b);
    if address.is_empty()
        || address.len() > 200
        || address.starts_with('-')
        || !address.bytes().all(allowed)
    {
        return Err("Enter a server address such as play.example.com.".into());
    }
    Ok(address.into())
}

/// Set one of Sparrow's options, such as `mc_menus` of the part `game`.
fn set_in(all: &mut Map<String, serde_json::Value>, part: &str, name: &str, to: serde_json::Value) {
    let part = all.entry(part).or_insert_with(|| Map::new().into());
    if !part.is_object() {
        *part = Map::new().into();
    }
    part[name] = to;
}

/// How long someone played in all, or nothing if they didn't yet.
fn long(seconds: Option<&u64>) -> String {
    let some = |n: u64, one: &str| format!("{n} {one}{}", if n == 1 { "" } else { "s" });
    match seconds.map_or(0, |s| s / 60) {
        0 => String::new(),
        m if m < 60 => some(m, "minute"),
        m if m < 600 && m % 60 > 0 => {
            format!("{} {}", some(m / 60, "hour"), some(m % 60, "minute"))
        }
        m => some(m / 60, "hour"),
    }
}
#[test]
fn time_played_reads_well() {
    let all = [59, 60, 3600, 5 * 3600 + 120, 100 * 3600 + 120];
    let all = all.map(|s| long(Some(&s)));
    assert_eq!(
        all,
        ["", "1 minute", "1 hour", "5 hours 2 minutes", "100 hours"]
    );
}

impl Library {
    /// Returns a message when saved settings could not be used.
    pub fn open(root: &Path) -> Result<(Self, Option<String>)> {
        fs::create_dir_all(root).map_err(|e| format!("Could not open the data folder. {e}"))?;
        // Profiles refuse folders behind links, and some systems link /home.
        #[cfg(unix)]
        let root = &root
            .canonicalize()
            .map_err(|e| format!("Could not open the data folder. {e}"))?;
        let path = root.join(FILE);
        let mut notice = None;
        let mut damage = None;
        let saved = match fs::metadata(&path) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                // Whoever has none of these has never used Sparrow.
                let mut old = ["profiles.json", own::FOLDER, "minecraft/game/options.txt"].iter();
                Saved {
                    setup: !old.any(|n| root.join(n).exists()),
                    ..Saved::default()
                }
            }
            Err(e) => return Err(format!("Could not read {FILE}. {e}")),
            Ok(meta) => {
                let bytes = if meta.len() > LIMIT {
                    Vec::new()
                } else {
                    fs::read(&path).map_err(|e| format!("Could not read {FILE}. {e}"))?
                };
                match serde_json::from_slice::<Saved>(&bytes) {
                    Ok(saved) if saved.schema == 1 => saved,
                    Ok(_) => return Err(format!("{FILE} comes from a newer launcher.")),
                    Err(_) => {
                        // Keep the damaged file so nothing is lost.
                        let aside = own::set_aside(&path)
                            .map_err(|e| format!("Could not set aside {FILE}. {e}"))?;
                        let say = format!(
                            "Your launcher settings were damaged, so they were reset. The old file is now called {}.",
                            file_name(&aside)
                        );
                        damage = Some((say, aside));
                        Saved::default()
                    }
                }
            }
        };
        let failed = |e| format!("Could not read profiles. {e}");
        let profiles = match Store::open(root) {
            Err(kestrel_store::Error::Invalid(_)) => {
                let aside = own::set_aside(&root.join("profiles.json")).map_err(failed)?;
                let say = format!(
                    "The list of your profiles was damaged, so there is a new one. The old file is now called {}. The backups still have your profiles.",
                    file_name(&aside)
                );
                damage = Some((say, aside));
                Store::open(root)
            }
            opened => opened,
        };
        let profiles = profiles.map_err(failed)?;
        let selected = profiles.selected().id;
        let (choices, damaged) = Choices::open(&root.join(choices::FILE), selected);
        let list = profiles.profiles().iter();
        let list: Vec<_> = list.map(|p| (p.id, &*p.name)).collect();
        let old = Look::new(&saved.theme, saved.light);
        let play = root.join("minecraft/game");
        let export = |id| choices.export(id);
        let (own, moved) = Own::open(root, &play, &list, selected, &old, export)
            .map_err(|e| format!("Could not give your profiles their own settings. {e}"))?;
        if moved {
            notice.get_or_insert(
                "Your settings are now part of your profile. A copy of the old files is in its backups."
                    .into(),
            );
        }
        let (look, odd) = own
            .look(selected, &Look::new(crate::themes::DEFAULT, false))
            .map_err(stored)?;
        let (backups, broken) = own.backups();
        let (rules, unread) = Rules::open(root);
        let damage = damage
            .or(damaged.map(|say| (say, root.into())))
            .or(unread.map(|say| (say, root.into())))
            .or(odd.map(|say| (say, own.folder(selected))));
        let (accounts, chosen) = Account::load(root);
        let mut library = Self {
            root: root.into(),
            saved,
            accounts,
            accounts_from: Account::changed(root),
            chosen,
            profiles,
            plugins: Vec::new(),
            versions: BTreeMap::new(),
            added: BTreeSet::new(),
            choices,
            rules,
            sources: Sources::open(root),
            status: BTreeMap::new(),
            own,
            look,
            backups,
            broken,
            familiar: false,
            facts: BTreeMap::new(),
            automatic: 0,
            damaged: damage,
            preview: Value::Null,
        };
        library.add_official();
        if let Ok(addon) = crate::launch::addon() {
            library.add_newer(&addon.with_file_name("../26.4.1"));
        }
        library.keep_backups();
        kestrel_store::import::tidy(&library.play_folder());
        let problems = library.find_plugins();
        library.keep_old_choices()?;
        let unsettled = library.settle().err();
        library.keep_daily();
        library.look_around();
        let damage = library.damaged.as_ref().map(|d| d.0.clone());
        let notice = damage.or(notice).or(unsettled).or(problems);
        Ok((library, notice))
    }

    /// Look for plugins again. Returns what is wrong with those that don't work.
    fn find_plugins(&mut self) -> Option<String> {
        let Found {
            all,
            added,
            problems,
        } = about::gather(&own_plugins(&self.root), &self.root.join("plugins"));
        self.plugins = all.into_iter().map(|p| p.0).collect();
        let folder = self.root.join("plugins");
        let earlier = |id: &String| (id.clone(), about::versions(id, &folder));
        self.versions = added.iter().map(earlier).collect();
        self.added = added;
        (!problems.is_empty()).then(|| problems.join(" "))
    }
    /// Before plugins had their own file, a profile listed the ones it used.
    fn keep_old_choices(&mut self) -> Result<()> {
        let selected = self.profiles.selected().id;
        let old = self.profiles.profiles().iter();
        let old: Vec<_> = old.map(|p| (p.id, p.references.plugins.clone())).collect();
        for (id, on) in old {
            self.choices.profile(id);
            if !on.is_empty() && !self.choices.begun() {
                for plugin in ["fps", "keystrokes"] {
                    self.choices
                        .switch(plugin, on.iter().any(|p| p == plugin))?;
                }
            }
        }
        self.choices.profile(selected);
        Ok(())
    }
    /// Sparrow's own plugins, which nothing can take the place of.
    fn own(&self) -> Vec<&About> {
        let own = self.plugins.iter().filter(|p| !self.added.contains(&p.id));
        own.collect()
    }
    /// Whether a plugin could be added, and the one it would replace.
    pub fn check_plugin(&self, bytes: &[u8]) -> Result<(About, Option<About>)> {
        let about = about::check(bytes, &self.own())?;
        let old = self.plugins.iter().find(|p| p.id == about.id).cloned();
        Ok((about, old))
    }
    /// Add a plugin and turn it on. `keep` keeps the version it replaces.
    pub fn add_plugin(&mut self, bytes: &[u8], keep: bool) -> Result<String> {
        let (about, old) = self.check_plugin(bytes)?;
        // A game that is open looks at the choices when the file arrives.
        self.choices.switch(&about.id, true)?;
        let put = about::put(bytes, &self.own(), &self.root.join("plugins"), keep);
        if put.is_err() && old.is_none() {
            self.choices.rest(&about.id)?;
        }
        put?;
        self.find_plugins();
        self.sources.forget(&about.id)?;
        Ok(about.name)
    }
    /// How a plugin is set, for trying it outside of the game.
    pub fn numbers(&self, about: &About) -> Vec<f32> {
        self.choices.numbers(about)
    }
    /// Add or update a plugin that a source offered. Returns what to tell the player.
    pub fn install(&mut self, source: &str, offer: &Offer, bytes: &[u8]) -> Result<String> {
        let about = sources::check(offer, bytes)?;
        let old = self.plugins.iter().find(|p| p.id == about.id).cloned();
        if old.is_some() && self.sources.origin(&about.id) != Some(source) {
            return Err("You already have another plugin with its id.".into());
        }
        about::put(bytes, &self.own(), &self.root.join("plugins"), true)?;
        self.sources.keep(source, offer)?;
        self.find_plugins();
        let (name, id) = (&about.name, &about.id);
        let Some(old) = old else {
            self.choices.rest(id)?;
            return Ok(format!(
                "{name} is added. Turn it on when you want to use it."
            ));
        };
        if about::grew(&about, &old) {
            self.choices.rest(id)?;
            return Ok(format!(
                "{name} is updated. It can do more than before, so it is off until you turn it on again."
            ));
        }
        Ok(format!("{name} is updated."))
    }
    /// Whether a setting's name in the theme belongs to a plugin's key.
    pub fn takes_key(&self, id: &str) -> bool {
        id == QUICK_KEY || panel::named(&self.plugins.iter().collect::<Vec<_>>(), id).is_some()
    }
    pub fn set_key(&mut self, id: &str, code: i32) -> Result<()> {
        if id == QUICK_KEY {
            return self.set_game(&[("key_Quick menu".into(), code.to_string())]);
        }
        let all: Vec<_> = self.plugins.iter().collect();
        panel::key(&all, &mut self.choices, id, code)
    }
    /// Take over what the game changed.
    pub fn catch_up(&mut self) {
        self.rules.refresh();
        self.choices.refresh();
        self.reread_accounts();
    }
    /// The game can switch and add accounts too.
    fn reread_accounts(&mut self) {
        let now = Account::changed(&self.root);
        if now.is_some() && now != self.accounts_from {
            let (all, chosen) = Account::load(&self.root);
            // A list that can't be read is no reason to sign everybody out.
            if !all.is_empty() {
                (self.accounts, self.chosen) = (all, chosen);
            }
            self.accounts_from = now;
        }
    }
    /// Someone may have used the game meanwhile, which can switch profiles and
    /// make backups too.
    pub fn come_back(&mut self) -> Result<()> {
        self.catch_up();
        let _ = self.settle();
        let done = self.reread();
        self.keep_daily();
        self.look_around();
        done
    }
    /// Back up whatever changed since yesterday. Nobody asked for this, so it
    /// stays quiet if it can't be done.
    fn keep_daily(&mut self) {
        if !self.saved.daily || last::open(&self.root) {
            return;
        }
        let all: Vec<_> = self.profiles.profiles().iter().map(|p| p.id).collect();
        for id in all {
            if self.own.due(id, &self.choices.export(id)).unwrap_or(false) {
                let _ = self.back_up(id, Why::Daily);
            }
        }
    }
    /// The game reads the list of profiles, such as for a backup, so it has to exist
    /// even if the player never changed it.
    pub fn list_profiles(&mut self) -> Result<()> {
        if self.profiles.is_new() {
            self.profiles.save().map_err(stored)?;
        }
        Ok(())
    }
    /// Read the list of profiles again if the game changed it.
    fn reread(&mut self) -> Result<()> {
        if self.profiles.stale() {
            self.profiles = Store::open(&self.root).map_err(stored)?;
        }
        // It also changes the theme and the account of the profile in use.
        self.shown(self.profiles.selected().id)
    }
    /// Work out what to show about the profiles and their backups.
    pub fn look_around(&mut self) {
        (self.backups, self.broken) = self.own.backups();
        let plain = Look::new(crate::themes::DEFAULT, false);
        self.facts.clear();
        let all = self.own.kestrel(self.profile().0);
        self.automatic = self.automatic_memory();
        self.familiar = all.get("game").is_some_and(|g| g["mc_menus"] == true);
        for p in self.profiles.profiles() {
            let (look, odd) = self.own.look(p.id, &plain).unwrap_or((plain.clone(), None));
            if let Some(odd) = odd {
                let say = format!("{}: {odd}", p.name);
                self.damaged.get_or_insert((say, self.own.folder(p.id)));
            }
            let facts = self.own.facts(p.id).unwrap_or_default();
            self.facts.insert(p.id, (facts, look));
        }
    }

    /// Weigh the resource packs in use and see what memory suits them, in megabytes.
    pub fn automatic_memory(&self) -> u32 {
        let folder = self.play_folder().join("resourcepacks");
        let packs = self.packs(self.profile().0).into_iter();
        crate::starting::automatic(packs.map(|p| files::weigh(&folder.join(p)).0).sum())
    }
    /// The names of the resource packs that a profile uses.
    fn packs(&self, id: u64) -> Vec<String> {
        let game = self.own.game(id).unwrap_or_default();
        let packs = game.get("resourcePacks").map_or("", |s| s);
        serde_json::from_str(packs).unwrap_or_default()
    }

    /// Every launcher has the original game, next to any builds the player added.
    fn add_official(&mut self) {
        // Launchers from before this build existed save it without its mark.
        let real = |b: &Build| b.official || !b.program.as_os_str().is_empty();
        self.saved.builds.retain(real);
        if self.saved.builds.iter().any(|b| b.official) {
            return;
        }
        let id = self.id();
        self.saved.builds.push(Build {
            id,
            name: "Minecraft 1.8.9".into(),
            program: PathBuf::new(),
            options: String::new(),
            terminal: false,
            official: true,
        });
        self.saved.build.get_or_insert(id);
    }
    /// Minecraft 26.4.1, where it came with the launcher. One that the player added stays.
    fn add_newer(&mut self, folder: &Path) {
        let program = folder.join(format!("kestrel-26.4.1{}", std::env::consts::EXE_SUFFIX));
        let Ok(program) = std::path::absolute(program) else {
            return;
        };
        if !program.is_file() {
            return;
        }
        if let Some(b) = self.saved.builds.iter_mut().find(|b| b.newer()) {
            if !b.program.is_file() {
                b.program = program;
            }
            return;
        }
        let id = self.id();
        self.saved.builds.push(Build {
            id,
            name: "Minecraft 26.4.1".into(),
            program,
            options: String::new(),
            terminal: false,
            official: false,
        });
    }
    /// The name to play with.
    pub fn player(&self) -> &str {
        self.account().map_or(&self.saved.player, |a| a.name())
    }
    fn signed(&self, id: &str) -> Option<&Account> {
        self.accounts.iter().find(|a| a.id() == id)
    }
    /// Who plays. A profile can always have the same account.
    pub fn account(&self) -> Option<&Account> {
        let own = self.look.account.as_ref().and_then(|p| self.signed(&p.id));
        own.or_else(|| self.signed(self.chosen.as_deref()?))
    }
    /// The sign-in as themes see it. `waiting` is true while the browser is open.
    pub fn who(&self, waiting: bool) -> Value {
        let state = match self.account() {
            _ if waiting => "waiting",
            Some(_) => "in",
            None => "out",
        };
        let signed = self.build().is_some_and(Build::signed);
        let needed = signed && self.account().is_none() && !crate::launch::GUESTS;
        Value::map([
            ("state", state.into()),
            ("id", self.account().map_or("", Account::id).into()),
            ("name", self.account().map_or("", Account::name).into()),
            ("guest", self.saved.player.as_str().into()),
            ("needed", needed.into()),
        ])
    }
    pub fn sign_in(&mut self, account: Account) -> Result<()> {
        self.reread_accounts();
        let id = account.id().to_string();
        match self.accounts.iter_mut().find(|a| a.id() == id) {
            Some(old) => *old = account,
            None => self.accounts.push(account),
        }
        self.use_account(&id)
    }
    /// An account got a new session. Who plays stays the same.
    pub fn renewed(&mut self, account: Account) -> Result<()> {
        self.reread_accounts();
        if let Some(old) = self.accounts.iter_mut().find(|a| a.id() == account.id()) {
            *old = account;
        }
        self.keep_accounts()
    }
    fn keep_accounts(&mut self) -> Result<()> {
        let used = self.chosen.as_deref().and_then(|id| self.signed(id));
        let done = Account::save(&self.accounts, used, &self.root);
        self.accounts_from = Account::changed(&self.root);
        done.map_err(|e| format!("You're signed in until Sparrow closes. {e}"))
    }
    /// Play with this account from now on, also if the profile had its own.
    pub fn use_account(&mut self, id: &str) -> Result<()> {
        if self.signed(id).is_none() {
            return Err("That account isn't signed in.".into());
        }
        self.chosen = Some(id.into());
        self.keep_accounts()?;
        if self.look.account.take_if(|p| p.id != id).is_some() {
            self.save_look()?;
        }
        Ok(())
    }
    pub fn sign_out(&mut self, id: &str) -> Result<()> {
        self.reread_accounts();
        self.accounts.retain(|a| a.id() != id);
        if self.chosen.as_deref() == Some(id) {
            self.chosen = self.accounts.first().map(|a| a.id().into());
        }
        let used = self.chosen.as_deref().and_then(|id| self.signed(id));
        let done = Account::save(&self.accounts, used, &self.root);
        self.accounts_from = Account::changed(&self.root);
        done.map_err(|e| format!("Could not remove the saved sign-in. {e}"))
    }
    /// Where the downloaded game lives.
    pub fn game_folder(&self) -> PathBuf {
        self.root.join("minecraft")
    }
    /// Where the original game keeps worlds and options.
    pub fn play_folder(&self) -> PathBuf {
        self.game_folder().join("game")
    }
    /// The Rust port's worlds and options, apart from those of the original game.
    pub fn port_folder(&self) -> PathBuf {
        self.game_folder().join("port")
    }
    /// The worlds and options of Minecraft 26.4.1, which other versions can't read.
    pub fn newer_folder(&self) -> PathBuf {
        self.game_folder().join("26.4.1")
    }
    /// The selected profile's own files.
    pub fn own_folder(&self) -> PathBuf {
        self.own.folder(self.profile().0)
    }

    /// Take over what a game that has closed wrote into its options.
    fn settle(&self) -> Result<()> {
        if last::open(&self.root) {
            return Ok(());
        }
        self.own.settle().map_err(stored)
    }
    /// Put the selected profile's settings where the original game reads them.
    pub fn check_out(&self) -> Result<()> {
        if last::open(&self.root) {
            return Err("Minecraft is still open. Close it before you start it again.".into());
        }
        let done = self.own.check_out(self.profile().0);
        done.map_err(|e| format!("Could not prepare this profile's settings. {e}"))
    }
    /// A game that is open would write over what changes here.
    fn idle(&self, id: u64) -> Result<()> {
        if last::open(&self.root) && self.own.live() == Some(id) {
            return Err("Minecraft is using this profile. Close the game first.".into());
        }
        Ok(())
    }
    /// The last game, with the profile it switched to.
    fn last(&self) -> Last {
        let mut last = Last::read(&self.root);
        if !last.ended
            && let Some(id) = self.own.live()
        {
            last.profile = id;
        }
        last
    }
    /// How the last game is doing. A normal end is noted on the way.
    pub fn last_game(&self) -> (Now, Last) {
        let mut last = self.last();
        let now = last.now(&self.root);
        if now == Now::Closed {
            let log = launch::log(self, last.build);
            let _ = last.end(&self.root, &log, Some(self.on_in(last.profile)));
        }
        (now, last)
    }
    /// The game is over. `well` tells whether it closed the normal way. Returns
    /// the names of plugins that were turned on since the last time it did.
    pub fn game_over(&self, well: bool) -> Result<Vec<String>> {
        let mut last = self.last();
        let on = self.on_in(last.profile);
        let good = last.good.clone();
        let log = launch::log(self, last.build);
        last.end(&self.root, &log, well.then(|| on.clone()))?;
        self.settle()?;
        let (Some(good), false) = (good, well || last.safe) else {
            return Ok(Vec::new());
        };
        let new = self.plugins.iter();
        let new = new.filter(|p| on.contains(&p.id) && !good.contains(&p.id));
        Ok(new.map(|p| p.name.clone()).collect())
    }
    /// Identifiers of the plugins that are on in a profile.
    pub fn on_in(&self, id: u64) -> Vec<String> {
        let mut choices = self.choices.clone();
        choices.profile(id);
        let on = self.plugins.iter().filter(|p| choices.on(p));
        on.map(|p| p.id.clone()).collect()
    }
    pub fn profile_named(&self, name: &str) -> Option<u64> {
        let mut all = self.profiles.profiles().iter();
        all.find(|p| p.name == name).map(|p| p.id)
    }
    pub fn profile_name(&self, id: u64) -> Option<&str> {
        let mut all = self.profiles.profiles().iter();
        all.find(|p| p.id == id).map(|p| &*p.name)
    }

    /// A name that no other profile has.
    fn free_name(&self, name: &str, except: Option<u64>) -> Result<String> {
        let name = clean_name(name)?;
        let key = name.to_lowercase();
        let mut all = self.profiles.profiles().iter();
        if all.any(|p| Some(p.id) != except && p.name.to_lowercase() == key) {
            return Err("Another profile already has this name.".into());
        }
        Ok(name)
    }
    /// This name, or one with a number if another profile has it.
    fn spare_name(&self, name: &str) -> Result<String> {
        let base: String = name.chars().take(36).collect();
        let mut names = (2..100).map(|n| format!("{base} {n}"));
        self.free_name(name, None).or_else(|_| {
            let free = names.find(|n| self.free_name(n, None).is_ok());
            free.ok_or("Rename a profile first.".into())
        })
    }
    /// Make a profile and switch to it. `fill` gives it its files and choices.
    fn add_profile(
        &mut self,
        name: &str,
        fill: impl FnOnce(&mut Self, u64) -> Result<()>,
    ) -> Result<()> {
        let name = self.free_name(name, None)?;
        let style = self.profiles.selected().kss.clone();
        let id = self.edit(|p| p.create(&name, &style))?;
        if let Err(e) = fill(self, id) {
            // Don't leave half a profile behind.
            let _ = self.own.remove(id);
            let _ = self.choices.forget(id);
            self.edit(|p| p.remove_profile(id))?;
            return Err(e);
        }
        self.use_profile(id)
    }
    fn copy_profile(&mut self, from: u64, name: &str) -> Result<()> {
        if self.profile_name(from).is_none() {
            return Err("That profile is no longer there.".into());
        }
        self.settle()?;
        self.add_profile(name, |lib, id| {
            lib.own.copy(from, id).map_err(stored)?;
            lib.choices.copy(from, id)
        })
    }
    fn use_profile(&mut self, id: u64) -> Result<()> {
        self.edit(|p| p.select(id))?;
        self.shown(id)
    }
    /// Take over the look and choices of the profile that is selected now.
    fn shown(&mut self, id: u64) -> Result<()> {
        self.choices.profile(id);
        let (look, odd) = self
            .own
            .look(id, &Look::new(crate::themes::DEFAULT, false))
            .map_err(stored)?;
        self.look = look;
        odd.map_or(Ok(()), Err)
    }
    pub fn save_look(&self) -> Result<()> {
        let done = self.own.set_look(self.profile().0, &self.look);
        done.map_err(|e| format!("Could not save this profile. {e}"))
    }
    fn back_up(&mut self, id: u64, why: Why) -> Result<()> {
        let name = self.profile_name(id);
        let name = name.ok_or("That profile is no longer there.")?.to_string();
        self.settle()?;
        self.choices.refresh();
        let done = self.own.backup(id, &name, why, self.choices.export(id));
        done.map(drop)
            .map_err(|e| format!("Could not back up {name}. {e}"))
    }
    fn change_rules(&mut self, change: impl FnOnce(&mut Rules) -> Result<()>) -> Result<()> {
        // The game can switch them on and off.
        self.rules.refresh();
        let before = self.rules.value.clone();
        change(&mut self.rules.value)?;
        self.rules.changed = self.rules.value != before;
        self.rules
            .save()
            .inspect_err(|_| (self.rules.value, self.rules.changed) = (before, false))
    }
    fn delete_profile(&mut self, id: u64, keep: bool) -> Result<()> {
        self.idle(id)?;
        let mut others = self.profiles.profiles().iter().filter(|p| p.id != id);
        let next = others.next().map(|p| p.id);
        let next = next.ok_or("Sparrow needs at least one profile.")?;
        if keep {
            self.back_up(id, Why::Delete)?;
        }
        if id == self.profile().0 {
            self.use_profile(next)?;
        }
        self.edit(|p| p.remove_profile(id))?;
        self.choices.forget(id)?;
        self.change_rules(|r| {
            r.list.retain(|r| r.profile != id);
            Ok(())
        })?;
        self.own.remove(id).map_err(stored)
    }
    /// Give a profile what a backup has. How it is now is backed up first.
    fn restore(&mut self, backup: &str, id: u64) -> Result<()> {
        self.idle(id)?;
        let checked = self.own.check(backup).map_err(stored)?;
        self.back_up(id, Why::Restore)?;
        self.own.restore(&checked, id).map_err(stored)?;
        self.choices.import(id, checked.plugins())?;
        self.use_profile(self.profile().0)
    }
    /// Give a profile a part of another one, or Sparrow's own HUD without one.
    /// How it is now is backed up first.
    fn take_part(&mut self, part: &str, from: Option<u64>, to: u64) -> Result<()> {
        self.idle(to)?;
        let part = match part {
            "game" => Part::Game,
            "look" => Part::Look,
            "hud" => Part::Hud,
            _ => return Err(format!("A profile has no part called {part}.")),
        };
        if from.is_some_and(|id| self.profile_name(id).is_none()) {
            return Err("That profile is no longer there.".into());
        }
        self.back_up(to, Why::Restore)?;
        match from {
            Some(from) => self.own.copy_part(from, to, part),
            None => self.own.plain_hud(to),
        }
        .map_err(stored)
    }
    /// What restoring a backup would change about a profile.
    fn compare(&mut self, backup: &str, id: u64) -> Result<()> {
        self.settle()?;
        let about = self.backups.iter().find(|b| b.id == backup);
        let about = about.ok_or("That backup is no longer there.")?.clone();
        let checked = self.own.check(backup);
        let changes = match &checked {
            Ok(checked) => self.changes(checked, id)?,
            Err(_) => Vec::new(),
        };
        let part = |(name, note): (&str, String)| {
            Value::map([("name", name.into()), ("note", note.as_str().into())])
        };
        let mut shown = vec![
            ("damaged", checked.is_err().into()),
            ("to", (id as f64).into()),
            ("changes", changes.into_iter().map(part).collect()),
        ];
        shown.push(("backup", self.told(&about)));
        self.preview = Value::map(shown);
        Ok(())
    }
    fn changes(&self, backup: &Checked, id: u64) -> Result<Vec<(&'static str, String)>> {
        let (now, then) = (self.own.facts(id).map_err(stored)?, backup.facts());
        let mut out = Vec::new();
        for part in self.own.differs(backup, id).map_err(stored)? {
            let other = |a: &str, b: &str, few: &str| {
                if a == b {
                    few.to_string()
                } else {
                    format!("{a} becomes {b}")
                }
            };
            out.push(match part {
                Part::Game => {
                    let (a, b) = (plain_game(&now), plain_game(&then));
                    let few = "Some of the settings change";
                    ("Game settings", other(&a, &b, few))
                }
                Part::Look => {
                    let few = "Some of its settings change";
                    ("Look", other(&now.look, &then.look, few))
                }
                Part::Hud => {
                    let to = if then.hud || then.menu {
                        "Your arrangement from then"
                    } else {
                        "Sparrow's own"
                    };
                    ("HUD and menus", to.into())
                }
            });
        }
        let look = &self
            .facts
            .get(&id)
            .ok_or("That profile is no longer there.")?
            .1;
        if let Some(old) = backup.look() {
            let (a, b) = (themes::name(&look.theme), themes::name(&old.theme));
            if a != b {
                out.push(("Theme", format!("{a} becomes {b}")));
            } else if look.light != old.light {
                let tone = if old.light { "light" } else { "dark" };
                out.push(("Theme", format!("{b} in its {tone} colors")));
            }
            if look.account != old.account {
                let who = old
                    .account
                    .map_or("whoever is signed in".into(), |a| a.name);
                out.push(("Account", format!("Plays as {who}")));
            }
        }
        // Try the choices out on a copy that is never saved.
        let mut old = self.choices.clone();
        old.preview(id, backup.plugins())?;
        let on = self.on_in(id);
        let mut turns = Vec::new();
        for p in &self.plugins {
            match (on.contains(&p.id), old.on(p)) {
                (true, false) => turns.push(format!("{} turns off", p.name)),
                (false, true) => turns.push(format!("{} turns on", p.name)),
                _ => {}
            }
        }
        let more = turns.len().saturating_sub(4);
        turns.truncate(4);
        if more > 0 {
            turns.push(format!("{more} more change"));
        }
        if turns.is_empty() && old.export(id) != self.choices.export(id) {
            turns.push("Some of their options change".into());
        }
        if !turns.is_empty() {
            out.push(("Plugins", turns.join(", ")));
        }
        Ok(out)
    }
    fn restore_as_new(&mut self, backup: &str) -> Result<()> {
        let checked = self.own.check(backup).map_err(stored)?;
        let name = self.spare_name(checked.name())?;
        self.add_profile(&name, |lib, id| {
            lib.own.restore(&checked, id).map_err(stored)?;
            lib.choices.import(id, checked.plugins())
        })
    }

    fn keep_backups(&mut self) {
        self.own.keep = match self.saved.keep {
            0 => usize::MAX,
            n => n,
        };
        for p in self.profiles.profiles() {
            self.own.thin(p.id);
        }
    }

    /// Change Minecraft's settings of the profile in use.
    pub fn set_game(&mut self, lines: &[(String, String)]) -> Result<()> {
        let id = self.profile().0;
        self.idle(id)?;
        self.settle()?;
        self.own.set_game(id, lines).map_err(stored)?;
        self.look_around();
        Ok(())
    }
    /// The same for settings from another launcher, after a backup.
    pub fn bring_settings(&mut self, lines: &[(String, String)]) -> Result<()> {
        let id = self.profile().0;
        self.idle(id)?;
        // There is nothing to keep of a profile that is brand new.
        if !self.saved.setup {
            self.back_up(id, Why::Restore)?;
        }
        self.set_game(lines)
    }
    /// Which theme the HUD has. Without a choice it follows the menus.
    pub fn hud(&self) -> String {
        let all = self.own.kestrel(self.profile().0);
        let chosen = all.get("hud").and_then(|h| h["theme"].as_str());
        let follows = if self.familiar {
            "Minecraft"
        } else {
            "Sparrow"
        };
        let chosen = chosen.filter(|c| !c.is_empty()).unwrap_or(follows);
        // Its name until 2026-12-30.
        if chosen == "Kestrel" {
            "Sparrow"
        } else {
            chosen
        }
        .into()
    }
    pub fn set_hud(&mut self, theme: &str) -> Result<()> {
        if !["Sparrow", "Classic", "Minecraft"].contains(&theme) {
            return Err(format!("There is no HUD called {theme}."));
        }
        self.change_part("hud", "theme", theme.into())
    }
    /// Change one of Sparrow's options in the profile in use.
    fn change_part(&mut self, part: &str, name: &str, to: serde_json::Value) -> Result<()> {
        let id = self.profile().0;
        self.idle(id)?;
        let done = self.own.set_kestrel(id, |all| set_in(all, part, name, to));
        done.map_err(stored)
    }
    /// Arrange the game's menus like Minecraft's or not, for the profile in use.
    fn set_menus(&mut self, familiar: bool) -> Result<()> {
        self.change_part("game", "mc_menus", familiar.into())
    }
    /// How the world looks in the profile in use.
    pub fn set_look(&mut self, look: &str) -> Result<()> {
        if looks::pack_of(look).is_none() {
            return Err(format!("There is no look called {look}."));
        }
        let id = self.profile().0;
        self.idle(id)?;
        let done = self.own.set_kestrel(id, |all| looks::swap(all, look));
        done.map_err(stored)?;
        self.look_around();
        Ok(())
    }
    /// The menu pet of the profile, if it belongs to the player.
    pub fn pet(&self) -> Option<&'static cosmetics::Cosmetic> {
        let all = self.own.kestrel(self.profile().0);
        let pet = all.get("game")?["home_bird"].as_str()?;
        cosmetics::chosen(pet, &cosmetics::owned(&self.root))
    }
    /// What the profile uses of the settings that matter for speed.
    pub fn speed(&self) -> Mine {
        let id = self.profile().0;
        let game = self.own.game(id).unwrap_or_default();
        let number = |key: &str, usual: u32| {
            let found = game.get(key).and_then(|v| v.parse::<f64>().ok());
            found.map_or(usual, |v| v as u32)
        };
        let all = self.own.kestrel(id);
        Mine {
            look: looks::now(&all),
            chunks: number("renderDistance", 12),
            frames: number("maxFps", 120),
            wait: game.get("enableVsync").is_none_or(|v| v == "true"),
            adaptive: all.get("game").is_some_and(|g| g["adaptive"] == true),
            fast: None,
            busy: None,
        }
    }
    /// Use the settings that suit this computer, after a backup.
    pub fn set_speed(
        &mut self,
        lines: &[(String, String)],
        look: Option<&str>,
        aim: u32,
    ) -> Result<()> {
        let id = self.profile().0;
        self.idle(id)?;
        self.back_up(id, Why::Restore)?;
        self.set_game(lines)?;
        let kestrels = !looks::plain(&self.speed().look.0);
        let done = self.own.set_kestrel(id, |all| {
            if let Some(look) = look {
                looks::swap(all, look);
            }
            if kestrels {
                set_in(all, "game", "adaptive", true.into());
                set_in(all, "game", "adaptive_fps", aim.into());
            }
        });
        done.map_err(stored)?;
        self.look_around();
        Ok(())
    }
    /// The controls that players change most, in the form of a plugin's settings.
    pub fn controls(&self) -> Value {
        let game = self.own.game(self.profile().0).unwrap_or_default();
        let number = |key: &str| game.get(key).and_then(|v| v.parse::<f64>().ok());
        let one = |id: &str, label: &str, note: &str, kind: &str, text: &str, at: f64| {
            Value::map([
                ("id", id.into()),
                ("label", label.into()),
                ("note", note.into()),
                ("kind", kind.into()),
                ("text", text.into()),
                ("at", at.into()),
                ("step", 0.005.into()),
                ("on", false.into()),
                ("choices", Value::from_iter([])),
                ("changed", false.into()),
            ])
        };
        let at = number("mouseSensitivity").unwrap_or(0.5).clamp(0., 1.);
        let percent = format!("{:.0}%", at * 200.);
        let quick = panel::key_name(number("key_Quick menu").unwrap_or(54.) as i32);
        let note = "Opens beside the running game";
        let mut all = vec![
            one(SENSITIVITY, "Mouse sensitivity", "", "slider", &percent, at),
            one(QUICK_KEY, "Quick menu", note, "key", &quick, 0.),
        ];
        if let Some(zoom) = self.plugins.iter().find(|p| p.id == "zoom")
            && let Some(key) = zoom.settings.iter().find(|s| s.id == "key")
        {
            let code = self.choices.value(zoom, &key.id).as_i64().unwrap_or(0) as i32;
            let note = if self.choices.on(zoom) {
                "Look closer while you hold it"
            } else {
                "Turn on Zoom under Plugins to use it"
            };
            let name = panel::key_name(code);
            all.push(one("plugin.zoom.key", "Zoom", note, "key", &name, 0.));
        }
        all.into_iter().collect()
    }
    /// What to say about the key that opens a new plugin's screen, if it has one.
    pub fn new_key(&self, about: &About) -> Option<String> {
        let code = about.opener()?.default.as_i64().filter(|k| *k != 0)?;
        let name = panel::key_name(code as i32);
        let game = self.own.game(self.profile().0).unwrap_or_default();
        let is = |v: &String| v.parse() == Ok(code);
        let taken = game.iter().any(|(k, v)| k.starts_with("key_") && is(v));
        let uses = |p: &&About| {
            let key = |s: &Setting| s.kind == Kind::Key && self.choices.value(p, &s.id) == code;
            p.id != about.id && self.choices.on(p) && p.settings.iter().any(key)
        };
        Some(match self.plugins.iter().find(uses) {
            Some(p) => format!("{name} opens its screen. {} uses that key too.", p.name),
            None if taken => format!("{name} opens its screen. The game uses that key too."),
            // Before the first start nobody knows what the game uses.
            None if game.is_empty() => format!("{name} opens its screen."),
            None => format!("{name} opens its screen. Nothing else uses that key."),
        })
    }
    fn set_sensitivity(&mut self, action: &str, args: &[Value]) -> Result<()> {
        let at = match action {
            "option_slide" => args.get(1).and_then(Value::num),
            "option_type" => {
                let typed = args.get(1).map(|a| a.text().replace(',', "."));
                let typed = typed.unwrap_or_default();
                let digits = typed.trim().trim_end_matches('%').trim();
                digits.parse::<f64>().ok().map(|n| n / 200.)
            }
            _ => Some(0.5),
        };
        let Some(at) = at.filter(|n| n.is_finite()) else {
            return Ok(());
        };
        let at = (at.clamp(0., 1.) * 200.).round() / 200.;
        self.set_game(&[("mouseSensitivity".into(), at.to_string())])
    }

    /// Where a kind of files is.
    pub fn folder_of(&self, kind: &str) -> PathBuf {
        let play = self.play_folder();
        match kind {
            "worlds" => play.join("saves"),
            "screenshots" => play.join("screenshots"),
            "packs" => play.join("resourcepacks"),
            "shaders" => play.join("shaders"),
            "themes" => self.root.join("themes"),
            "logs" => play.join("logs"),
            _ => self.root.join(own::BACKUPS),
        }
    }
    /// Everything that is needed to list a kind of files.
    pub fn listing(&self, kind: &str) -> Listing {
        let mut uses: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for p in self.profiles.profiles() {
            let used: Vec<String> = match kind {
                "packs" => self.packs(p.id),
                "shaders" => {
                    let all = self.own.kestrel(p.id);
                    let pack = all.get("pack").and_then(|v| v.as_str());
                    pack.map(Into::into).into_iter().collect()
                }
                "themes" => {
                    let look = self.facts.get(&p.id).map(|f| f.1.theme.clone());
                    look.into_iter().collect()
                }
                _ => Vec::new(),
            };
            for name in used {
                uses.entry(name).or_default().push(p.name.clone());
            }
        }
        let backups = self.backups.iter().filter(|_| kind == "backups").map(|b| {
            let why = match b.why {
                Why::Made => "Made by you",
                Why::Update => "Before the update to profiles",
                Why::Restore => "Before a change",
                Why::Delete => "Before it was deleted",
                Why::Daily => "Made once a day",
            };
            let age = ago("", own::now().saturating_sub(b.made));
            let note = format!("{why},{age}, {}", files::size(b.bytes));
            let path = self.root.join(own::BACKUPS).join(&b.id);
            let gone = self.profile_name(b.profile).is_none();
            files::backup(path, b.profile, gone, &b.name, note, b.made)
        });
        Listing {
            kind: kind.into(),
            root: self.root.clone(),
            play: self.play_folder(),
            uses,
            backups: backups.collect(),
        }
    }
    /// Whether a file can go right now.
    pub fn may_delete(&self, kind: &str, row: &files::Row) -> Result<()> {
        let name = row.told();
        if row.stays() {
            return Err(format!("{name} comes with Sparrow, so it stays."));
        }
        if ["worlds", "packs", "shaders"].contains(&kind) && last::open(&self.root) {
            return Err("Minecraft is open and may be using it. Close the game first.".into());
        }
        if ["themes", "shaders"].contains(&kind) && !row.held.is_empty() {
            return Err(format!(
                "{name} is in use by {}. Choose another one there first.",
                row.held
            ));
        }
        Ok(())
    }

    /// What to say about a profile before it is shared: its facts, its theme and
    /// how many plugins are on.
    pub fn sharing(&self, id: u64) -> Result<(Facts, String, usize)> {
        let (facts, look) = self
            .facts
            .get(&id)
            .ok_or("That profile is no longer there.")?;
        let theme = themes::name(&look.theme).to_string();
        Ok((facts.clone(), theme, self.on_in(id).len()))
    }
    /// The chosen parts of a profile, for other people.
    pub fn share(&self, id: u64, on: &dyn Fn(&str) -> bool) -> Result<Shared> {
        self.settle()?;
        let name = self
            .profile_name(id)
            .ok_or("That profile is no longer there.")?;
        let parts = [
            ("game", Part::Game),
            ("look", Part::Look),
            ("hud", Part::Hud),
        ];
        let parts: Vec<_> = parts.iter().filter(|p| on(p.0)).map(|p| p.1).collect();
        let mut shared = self.own.share(id, &parts).map_err(stored)?;
        shared.name = name.into();
        if on("theme") {
            let look = self.own.peek(id).unwrap_or(self.look.clone());
            shared.light = look.light;
            match themes::location(&self.root, &look.theme) {
                Some(folder) => {
                    shared.theme = Some(String::new());
                    shared.theme_files =
                        kestrel_store::share::theme_files(&folder).map_err(stored)?;
                    shared.theme_name = themes::name(&look.theme).into();
                }
                None => shared.theme = Some(look.theme),
            }
        }
        if on("plugins") {
            let on = self.on_in(id);
            let all = self.plugins.iter().filter(|p| on.contains(&p.id));
            let names = all.map(|p| (p.id.clone(), p.name.clone())).collect();
            shared.plugins = Some((names, self.known_choices(self.choices.export(id))));
        }
        Ok(shared)
    }
    /// Plugin choices without those for plugins that aren't here.
    fn known_choices(&self, mut choices: serde_json::Value) -> serde_json::Value {
        for part in ["on", "set"] {
            if let Some(all) = choices.get_mut(part).and_then(|v| v.as_object_mut()) {
                all.retain(|id, _| self.plugins.iter().any(|p| p.id == *id));
            }
        }
        choices
    }
    /// Names of the plugins that a shared profile uses and that aren't here.
    pub fn missing(&self, shared: &Shared) -> Vec<String> {
        let all = shared.plugins.iter().flat_map(|p| &p.0);
        let gone = all.filter(|(id, _)| !self.plugins.iter().any(|p| p.id == **id));
        gone.map(|(_, name)| name.clone()).collect()
    }
    /// Add a profile or theme that someone shared. Returns what to say.
    pub fn take_shared(&mut self, shared: &Shared, on: &dyn Fn(&str) -> bool) -> Result<String> {
        if !shared.whole {
            let id = themes::install(&self.root, &shared.name, &shared.theme_files)?;
            return Ok(format!("{} is in your themes.", themes::name(&id)));
        }
        let name = self.spare_name(&shared.name)?;
        let mut theme = themes::DEFAULT.to_string();
        let mut added = None;
        if let Some(wanted) = shared.theme.as_ref().filter(|_| on("theme")) {
            if !shared.theme_files.is_empty() {
                let called = if shared.theme_name.is_empty() {
                    &shared.name
                } else {
                    &shared.theme_name
                };
                theme = themes::install(&self.root, called, &shared.theme_files)?;
                added = themes::location(&self.root, &theme);
            } else if themes::is_shipped(wanted) {
                theme.clone_from(wanted);
            }
        }
        let light = shared.light && on("theme");
        let done = self.add_profile(&name, |lib, id| {
            lib.own
                .fresh(id, &Look::new(&theme, light))
                .map_err(stored)?;
            let parts = shared.parts().into_iter().filter(|p| {
                on(match p {
                    Part::Game => "game",
                    Part::Look => "look",
                    Part::Hud => "hud",
                })
            });
            let parts: Vec<_> = parts.collect();
            lib.own.take_shared(id, shared, &parts).map_err(stored)?;
            match &shared.plugins {
                Some((_, choices)) if on("plugins") => {
                    let known = lib.known_choices(choices.clone());
                    lib.choices.import(id, &known)
                }
                _ => Ok(()),
            }
        });
        if let Err(e) = done {
            // The theme came only for this profile.
            if let Some(folder) = added {
                let _ = fs::remove_dir_all(folder);
            }
            return Err(e);
        }
        self.look_around();
        Ok(format!("{name} is added and in use."))
    }

    pub fn save(&self) -> Result<()> {
        let bytes = serde_json::to_vec_pretty(&self.saved).map_err(|e| e.to_string())?;
        write_whole(&self.root.join(FILE), &bytes)
            .map_err(|e| format!("Could not save settings. {e}"))
    }
    fn id(&mut self) -> u64 {
        let id = self.saved.next;
        self.saved.next += 1;
        id
    }

    pub fn build(&self) -> Option<&Build> {
        let id = self.saved.build?;
        self.saved.builds.iter().find(|b| b.id == id)
    }
    /// Which client Play starts: Mojang's Java game, 26.4.1, or a build of the Rust one.
    pub fn client(&self) -> &'static str {
        match self.build() {
            Some(b) if b.official => "java",
            Some(b) if b.newer() => "newer",
            _ => "rust",
        }
    }
    /// Select a build, and remember the Rust one that was in use.
    fn choose(&mut self, id: Option<u64>) {
        if self.client() == "rust" && self.build().is_some() {
            self.saved.rust = self.saved.build;
        }
        self.saved.build = id;
    }
    fn choose_client(&mut self, client: &str) -> Result<()> {
        if client == self.client() {
            return Ok(());
        }
        let mut builds = self.saved.builds.iter();
        let id = match client {
            "java" => builds.find(|b| b.official).map(|b| b.id),
            "newer" => match builds.find(|b| b.newer()) {
                Some(b) => Some(b.id),
                None => return Err("Add the build of Minecraft 26.4.1 first.".into()),
            },
            "rust" => {
                let mut own = builds.filter(|b| !b.official && !b.newer());
                let first = own.clone().next();
                own.find(|b| Some(b.id) == self.saved.rust)
                    .or(first)
                    .map(|b| b.id)
            }
            _ => return Err(format!("There is no client called {client}.")),
        };
        self.choose(id);
        Ok(())
    }
    pub fn server(&self, id: u64) -> Option<&Server> {
        self.saved.servers.iter().find(|s| s.id == id)
    }
    pub fn profile(&self) -> (u64, &str) {
        let p = self.profiles.selected();
        (p.id, &p.name)
    }
    /// Identifiers of the selected profile's active plugins.
    pub fn active_plugins(&self) -> Vec<&str> {
        let on = self.plugins.iter().filter(|p| self.choices.on(p));
        on.map(|p| &*p.id).collect()
    }

    pub fn add_build(&mut self, program: &Path) -> Result<()> {
        if self.saved.builds.len() >= MOST {
            return Err("Remove a build before adding another.".into());
        }
        check_program(program)?;
        if let Some(b) = self.saved.builds.iter().find(|b| b.program == program) {
            self.saved.build = Some(b.id);
            return self.save();
        }
        let stem = match kestrel_stock::is_newer(program) {
            true => "Minecraft 26.4.1".into(),
            false => program.file_stem().unwrap_or_default().to_string_lossy(),
        };
        let name = clean_name(&stem.chars().take(40).collect::<String>())?;
        let id = self.id();
        self.saved.builds.push(Build {
            id,
            name,
            program: program.into(),
            options: String::new(),
            terminal: false,
            official: false,
        });
        self.saved.build = Some(id);
        self.save()
    }

    /// Add a named build, or update the one that already has this name.
    pub fn set_build(
        &mut self,
        name: &str,
        program: &Path,
        options: &str,
        terminal: bool,
    ) -> Result<()> {
        let name = clean_name(name)?;
        check_program(program)?;
        crate::launch::split(options)?;
        let old = self
            .saved
            .builds
            .iter()
            .find(|b| b.name == name && !b.official)
            .map(|b| b.id);
        if old.is_none() && self.saved.builds.len() >= MOST {
            return Err("Remove a build before adding another.".into());
        }
        let id = old.unwrap_or_else(|| self.id());
        let build = Build {
            id,
            name,
            program: program.into(),
            options: options.into(),
            terminal,
            official: false,
        };
        match self.saved.builds.iter_mut().find(|b| b.id == id) {
            Some(b) => *b = build,
            None => self.saved.builds.push(build),
        }
        self.saved.build.get_or_insert(id);
        self.save()
    }

    /// What an action is about to take out of a list, by name.
    pub fn taken(&self, action: &str, args: &[Value]) -> Option<(String, Taken)> {
        let id = args.first().and_then(Value::num)? as u64;
        let (servers, builds) = (&self.saved.servers, &self.saved.builds);
        let rules = &self.rules.value.list;
        Some(match action {
            "server_remove" => {
                let at = servers.iter().position(|s| s.id == id)?;
                (
                    servers[at].name.clone(),
                    Taken::Server(at, servers[at].clone()),
                )
            }
            "build_remove" => {
                let at = builds.iter().position(|b| b.id == id)?;
                let used = self.saved.build == Some(id);
                (
                    builds[at].name.clone(),
                    Taken::Build(at, builds[at].clone(), used),
                )
            }
            "rule_remove" => {
                let at = rules.iter().position(|r| r.id == id)?;
                ("The rule".into(), Taken::Rule(at, rules[at].clone()))
            }
            _ => return None,
        })
    }
    /// Put back what an action took out.
    pub fn put_back(&mut self, taken: Taken) -> Result<()> {
        match taken {
            Taken::Rule(at, rule) => {
                return self.change_rules(|r| {
                    r.list.insert(at.min(r.list.len()), rule);
                    Ok(())
                });
            }
            Taken::Server(at, server) => {
                let list = &mut self.saved.servers;
                list.insert(at.min(list.len()), server);
            }
            Taken::Build(at, build, used) => {
                let id = build.id;
                let list = &mut self.saved.builds;
                list.insert(at.min(list.len()), build);
                if used {
                    self.saved.build = Some(id);
                }
            }
        }
        self.save()
    }

    /// Handle an action that only changes saved data.
    pub fn apply(&mut self, name: &str, args: &[Value]) -> Result<()> {
        // The game may have switched profiles since.
        self.reread()?;
        let done = self.change(name, args);
        if name.starts_with("profile_") || name.starts_with("backup_") || name == "setting" {
            self.look_around();
        }
        done
    }
    fn change(&mut self, name: &str, args: &[Value]) -> Result<()> {
        if args.first().is_some_and(|a| *a.text() == *SENSITIVITY) {
            return self.set_sensitivity(name, args);
        }
        let all: Vec<_> = self.plugins.iter().collect();
        if let Some(done) = panel::act(&all, &mut self.choices, name, args) {
            return done;
        }
        let id = |i: usize| args[i].num().unwrap_or(0.) as u64;
        let text = |i: usize| args[i].text().to_string();
        match name {
            "profile_use" => self.use_profile(id(0))?,
            "profile_step" => {
                let list = self.profiles.profiles();
                let now = self.profiles.selected().id;
                let at = list.iter().position(|p| p.id == now).unwrap_or(0) as i64;
                let step = args[0].num().unwrap_or(0.).signum() as i64;
                let next = list[(at + step).rem_euclid(list.len() as i64) as usize].id;
                self.use_profile(next)?;
            }
            "profile_add" => {
                // It starts with everything the profile in use has.
                self.copy_profile(self.profile().0, &text(0))?;
            }
            "profile_new" => self.add_profile(&text(0), |lib, id| {
                let look = Look::new(crate::themes::DEFAULT, false);
                lib.own.fresh(id, &look).map_err(stored)
            })?,
            "profile_duplicate" => self.copy_profile(id(0), &text(1))?,
            "profile_rename" => {
                let name = self.free_name(&text(1), Some(id(0)))?;
                self.edit(|p| p.rename(id(0), &name))?;
            }
            "rules_use" => self.change_rules(|r| {
                r.on = args[0].truthy();
                Ok(())
            })?,
            "rule_set" => {
                // An address, the folder and name of a world, or nothing for all worlds.
                let (which, address, profile) = (id(0), text(1), id(4));
                let (folder, name) = (text(2), text(3));
                if self.profile_name(profile).is_none() {
                    return Err("Choose a profile first.".into());
                }
                let at = match (&*address, &*folder) {
                    ("", "") => At::Worlds,
                    ("", folder) => At::World {
                        folder,
                        name: &name,
                    },
                    (address, _) => At::Server(address),
                };
                self.change_rules(|r| r.put(which, at, profile))?;
            }
            "rule_remove" => self.change_rules(|r| {
                r.remove(id(0));
                Ok(())
            })?,
            "profile_remove" => self.delete_profile(id(0), true)?,
            "profile_erase" => self.delete_profile(id(0), false)?,
            "profile_account" => {
                let (id, wanted) = (id(0), text(1));
                let signed = self.signed(&wanted);
                let account = match signed {
                    Some(a) => Some(Player {
                        id: a.id().into(),
                        name: a.name().into(),
                    }),
                    None if wanted.is_empty() => None,
                    None => return Err("That account isn't signed in.".into()),
                };
                if id == self.profile().0 {
                    self.look.account = account;
                    self.save_look()?;
                } else {
                    let known = self.facts.get(&id);
                    let mut look = known.ok_or("That profile is no longer there.")?.1.clone();
                    look.account = account;
                    self.own.set_look(id, &look).map_err(stored)?;
                }
            }
            "profile_copy" => self.take_part(&text(0), Some(id(1)), id(2))?,
            "hud_reset" => self.take_part("hud", None, id(0))?,
            "backup_look" => self.compare(&text(0), id(1))?,
            "backup_make" => self.back_up(id(0), Why::Made)?,
            "backup_restore" => self.restore(&text(0), id(1))?,
            "backup_add" => self.restore_as_new(&text(0))?,
            "backup_remove" => {
                self.own.remove_backup(&text(0)).map_err(stored)?;
            }
            "plugin_remove" => {
                let plugin = text(0);
                if !self.added.contains(&plugin) {
                    return Err("Only plugins you added can be removed.".into());
                }
                about::remove(&plugin, &self.root.join("plugins"))?;
                self.sources.forget(&plugin)?;
                self.find_plugins();
            }
            "plugin_back" => {
                let (plugin, file) = (text(0), text(1));
                if !self.added.contains(&plugin) {
                    return Err("Only plugins you added have earlier versions.".into());
                }
                let folder = self.root.join("plugins");
                let about = about::go_back(&plugin, &file, &self.own(), &folder)?;
                self.sources.went_back(&plugin, &about.version)?;
                self.find_plugins();
            }
            "server_add" => {
                if self.saved.servers.len() >= MOST {
                    return Err("Remove a server before adding another.".into());
                }
                let address = clean_address(&text(1))?;
                let name = if text(0).trim().is_empty() {
                    address.chars().take(40).collect()
                } else {
                    clean_name(&text(0))?
                };
                let id = self.id();
                self.saved.servers.push(Server { id, name, address });
            }
            "source_remove" => self.sources.remove(&text(0))?,
            "server_remove" => self.saved.servers.retain(|s| s.id != id(0)),
            "build_use" if self.saved.builds.iter().any(|b| b.id == id(0)) => {
                self.choose(Some(id(0)));
            }
            "client_use" => self.choose_client(&text(0))?,
            "build_remove" => {
                if self
                    .saved
                    .builds
                    .iter()
                    .any(|b| b.id == id(0) && b.official)
                {
                    return Err("Minecraft 1.8.9 always stays in the list.".into());
                }
                self.saved.builds.retain(|b| b.id != id(0));
                if self.build().is_none() {
                    // Stay with the same client while it has builds left.
                    let list = &self.saved.builds;
                    let next = list.iter().find(|b| !b.official).or(list.first());
                    self.saved.build = next.map(|b| b.id);
                }
            }
            "build_options" => {
                let options = text(1);
                crate::launch::split(&options)?;
                if let Some(b) = self.saved.builds.iter_mut().find(|b| b.id == id(0)) {
                    b.options = options;
                }
            }
            "build_terminal" => {
                if let Some(b) = self.saved.builds.iter_mut().find(|b| b.id == id(0)) {
                    b.terminal = args[1].truthy();
                }
            }
            "player_set" => {
                // The field saves as you type, so skip names that are not finished.
                let name = text(0);
                let valid = |b: u8| b.is_ascii_alphanumeric() || b == b'_';
                if !(3..=16).contains(&name.len()) || !name.bytes().all(valid) {
                    return Err("Player names use 3 to 16 letters, numbers or underscores.".into());
                }
                self.saved.player = name;
            }
            "start_set" => self.saved.start.set(&text(0), &args[1])?,
            "setting" => match (&*text(0), &*text(1)) {
                ("tone", tone @ ("dark" | "light")) => {
                    self.look.light = tone == "light";
                    self.save_look()?;
                }
                ("after", "hide") => self.saved.after = After::Hide,
                ("after", "stay") => self.saved.after = After::Stay,
                ("after", "close") => self.saved.after = After::Close,
                ("daily", _) => self.saved.daily = args[1].truthy(),
                ("offer", _) => self.saved.offer = args[1].truthy(),
                ("updates", _) => self.saved.updates = args[1].truthy(),
                ("tests", _) => self.saved.tests = args[1].truthy(),
                ("launch", _) => self.saved.launch = args[1].truthy(),
                ("sounds", _) => self.saved.sounds = args[1].truthy(),
                ("calm", _) => self.saved.calm = args[1].truthy(),
                ("larger", size @ ("100" | "125" | "150")) => {
                    self.saved.larger = size.parse().unwrap_or(100);
                }
                ("language", code) if languages().any(|l| l.0 == code) => {
                    self.saved.language = code.into();
                }
                ("setup", _) => self.saved.setup = args[1].truthy(),
                ("keep", count @ ("10" | "30" | "0")) => {
                    self.saved.keep = count.parse().unwrap_or(own::AUTOMATIC);
                    self.keep_backups();
                }
                ("menus", menus @ ("familiar" | "kestrel")) => {
                    self.set_menus(menus == "familiar")?;
                }
                (name, value) => return Err(format!("There is no setting {name} = {value}.")),
            },
            _ => return Ok(()),
        }
        self.choices.profile(self.profiles.selected().id);
        self.save()
    }

    fn edit<T>(
        &mut self,
        f: impl FnOnce(&mut kestrel_store::ProfileDraft) -> std::result::Result<T, kestrel_store::Error>,
    ) -> Result<T> {
        self.profiles.save_changes(f).map_err(|e| e.to_string())
    }

    /// A backup as themes see it.
    fn told(&self, b: &Backup) -> Value {
        let why = match b.why {
            Why::Made => "made",
            Why::Update => "update",
            Why::Restore => "restore",
            Why::Delete => "delete",
            Why::Daily => "daily",
        };
        let age = ago("Made", own::now().saturating_sub(b.made));
        let size = format!("{} KB", b.bytes.div_ceil(1024));
        Value::map([
            ("id", b.id.as_str().into()),
            ("profile", (b.profile as f64).into()),
            ("gone", self.profile_name(b.profile).is_none().into()),
            ("name", b.name.as_str().into()),
            ("why", why.into()),
            ("age", age.as_str().into()),
            ("size", size.as_str().into()),
        ])
    }
    /// The library's part of the data that themes read.
    pub fn data(&self) -> BTreeMap<String, Value> {
        let selected = self.profiles.selected().id;
        let list = self.profiles.profiles();
        let played = self.last().played;
        let profile = |(index, p): (usize, &kestrel_store::Profile)| {
            let mut choices = self.choices.clone();
            choices.profile(p.id);
            let names = self.plugins.iter().filter(|q| choices.on(q));
            let none = Default::default();
            let (facts, look) = self
                .facts
                .get(&p.id)
                .map_or((&none, &self.look), |f| (&f.0, &f.1));
            let look = if p.id == selected { &self.look } else { look };
            let who = look.account.as_ref();
            let saves = self.backups.iter().filter(|b| b.profile == p.id).count();
            Value::map([
                ("id", (p.id as f64).into()),
                ("index", (index as f64).into()),
                ("name", p.name.as_str().into()),
                ("plugins", names.map(|q| Value::from(&*q.name)).collect()),
                ("game", plain_game(facts).as_str().into()),
                ("look", facts.look.as_str().into()),
                ("look_changed", facts.changed.into()),
                ("backups", (saves as f64).into()),
                ("played", long(played.get(&p.id)).as_str().into()),
                ("hud", (facts.hud || facts.menu).into()),
                ("theme", themes::name(&look.theme).into()),
                ("account", who.map_or("", |a| &a.name).into()),
                ("account_id", who.map_or("", |a| &a.id).into()),
            ])
        };
        let current = list.iter().enumerate().find(|(_, p)| p.id == selected);
        let here = self.game_folder().join("natives").is_dir();
        let note = |b: &Build| match (b.official, here) {
            (false, _) => age(&b.program),
            (true, true) => "The original game with Sparrow added".into(),
            (true, false) => "Downloads from Mojang the first time you play".into(),
        };
        let build = |b: &Build| {
            Value::map([
                ("id", (b.id as f64).into()),
                ("name", b.name.as_str().into()),
                ("options", b.options.as_str().into()),
                ("terminal", b.terminal.into()),
                ("official", b.official.into()),
                ("ready", (b.official || b.program.is_file()).into()),
                ("note", note(b).as_str().into()),
            ])
        };
        let s = &self.saved;
        let after = match s.after {
            After::Hide => "hide",
            After::Stay => "stay",
            After::Close => "close",
        };
        let servers = s.servers.iter().map(|s| {
            Value::map([
                ("id", (s.id as f64).into()),
                ("name", s.name.as_str().into()),
                ("address", s.address.as_str().into()),
                ("status", self.status.get(&s.id).map_or("", |s| s).into()),
            ])
        });
        let rule = |r: &kestrel_store::rules::Rule| {
            Value::map([
                ("id", (r.id as f64).into()),
                ("server", r.server.as_str().into()),
                ("world", r.world.as_str().into()),
                ("world_name", r.name.as_str().into()),
                (
                    "profile",
                    self.profile_name(r.profile).unwrap_or_default().into(),
                ),
                ("profile_id", (r.profile as f64).into()),
            ])
        };
        let rules = &self.rules.value;
        let names = list.iter().map(|p| Value::from(&*p.name.to_lowercase()));
        let damaged = self.damaged.as_ref().map(|d| Value::from(&*d.0));
        let have = |id: &str| {
            let plugin = self.plugins.iter().find(|p| p.id == id)?;
            Some(self.choices.on(plugin))
        };
        let added = |id: &str| self.added.contains(id);
        let game = about::GAMES[usize::from(self.client() == "newer")];
        let suits = self.plugins.iter().filter(|p| p.suits(game));
        let plugins = panel::data(suits, &self.choices, &added, &|_| None);
        [
            ("dark", (!self.look.light).into()),
            ("calm", s.calm.into()),
            ("sounds", s.sounds.into()),
            ("player", self.player().into()),
            // States can start from this, so it is here from the first moment.
            ("account", self.who(false)),
            ("profile", current.map(profile).unwrap_or_default()),
            ("profiles", list.iter().enumerate().map(profile).collect()),
            ("plugins", plugins),
            ("versions", self.versions_data()),
            ("sources", self.sources.data(&self.plugins, &have)),
            ("sources_busy", self.sources.busy().into()),
            ("servers", servers.collect()),
            (
                "rules",
                Value::map([
                    ("on", rules.on.into()),
                    ("list", rules.list.iter().map(rule).collect()),
                ]),
            ),
            ("client", self.client().into()),
            ("newer", s.builds.iter().any(Build::newer).into()),
            ("build", self.build().map(build).unwrap_or_default()),
            ("builds", s.builds.iter().map(build).collect()),
            (
                "settings",
                Value::map([
                    ("after", after.into()),
                    ("daily", s.daily.into()),
                    ("updates", s.updates.into()),
                    ("tests", s.tests.into()),
                    ("larger", f64::from(s.larger).into()),
                    (
                        "languages",
                        languages()
                            .map(|(id, name)| {
                                Value::map([
                                    ("id", id.into()),
                                    ("name", name.into()),
                                    ("on", (id == s.language).into()),
                                ])
                            })
                            .collect(),
                    ),
                    ("offer", s.offer.into()),
                    ("keep", (s.keep as f64).into()),
                    ("launch", s.launch.into()),
                    ("start", s.start.data(self.automatic)),
                    (
                        "menus",
                        if self.familiar { "familiar" } else { "kestrel" }.into(),
                    ),
                ]),
            ),
            ("backups", {
                let all = self.backups.iter();
                all.map(|b| self.told(b)).collect()
            }),
            ("backups_gone", {
                let gone = self.backups.iter();
                let gone = gone.filter(|b| self.profile_name(b.profile).is_none());
                (gone.count() as f64).into()
            }),
            ("backups_broken", (self.broken as f64).into()),
            ("restore", self.preview.clone()),
            ("profile_names", names.collect()),
            ("damaged", damaged.unwrap_or_default()),
        ]
        .into_iter()
        .map(|(k, v)| (k.into(), v))
        .collect()
    }
}

impl Library {
    /// Every version of the plugins that the player added, the one in use first.
    fn versions_data(&self) -> Value {
        let folder = self.root.join("plugins");
        let when = |time: Option<std::time::SystemTime>| {
            let since = time.and_then(|t| t.elapsed().ok());
            since.map_or(String::new(), |s| ago("Added", s.as_secs()))
        };
        let one = |plugin: &str, file: &str, version: &str, note: String| {
            let name = match version {
                "" => "No number".to_string(),
                v => format!("Version {v}"),
            };
            Value::map([
                ("plugin", plugin.into()),
                ("file", file.into()),
                ("name", name.as_str().into()),
                ("note", note.as_str().into()),
            ])
        };
        let all = self.versions.iter().filter(|v| !v.1.is_empty());
        all.flat_map(|(id, earlier)| {
            let now = self.plugins.iter().find(|p| p.id == *id);
            let file = fs::metadata(folder.join(format!("{id}.wasm")));
            let time = file.and_then(|f| f.modified()).ok();
            let now = now.map(|p| one(id, "", &p.version, when(time)));
            let earlier = earlier.iter();
            now.into_iter()
                .chain(earlier.map(|v| one(id, &v.file, &v.version, when(v.when))))
                .collect::<Vec<_>>()
        })
        .collect()
    }
}

pub fn plain_game(facts: &Facts) -> String {
    let keys = match facts.keys {
        0 => String::new(),
        1 => ", 1 own key".into(),
        n => format!(", {n} own keys"),
    };
    format!("FOV {}, {} chunks{keys}", facts.fov, facts.chunks)
}

pub fn check_program(program: &Path) -> Result<()> {
    if !program.is_absolute() || !program.is_file() {
        return Err(format!("{} is no longer there.", program.display()));
    }
    let exe = program
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("exe"));
    if cfg!(windows) && !exe {
        return Err("Choose a program that ends in .exe.".into());
    }
    Ok(())
}

/// How fresh a build is, which matters most while testing new ones.
fn age(program: &Path) -> String {
    let Ok(time) = fs::metadata(program).and_then(|m| m.modified()) else {
        return format!("Missing from {}", program.display());
    };
    ago("Built", time.elapsed().map_or(0, |d| d.as_secs()))
}
pub use kestrel_store::own::ago;

/// Write a plugin that has a description and nothing else.
#[cfg(test)]
pub fn plugin(root: &Path, folder: &str, id: &str, name: &str) -> PathBuf {
    let about = format!(
        r##"{{"id":"{id}","name":"{name}","note":"Made for a test.","words":"nickname","group":"HUD","settings":[
        {{"id":"key","label":"Key","kind":"key","default":46}},
        {{"id":"shade","label":"Shade","kind":"color","default":"#ffffff"}}]}}"##
    );
    let size = about.len() + 8;
    let mut bytes = b"\0asm\x01\0\0\0\0".to_vec();
    bytes.extend([(size & 127) as u8 | 128, (size >> 7) as u8, 7]);
    bytes.extend(b"kestrel");
    bytes.extend(about.as_bytes());
    let folder = root.join(folder);
    fs::create_dir_all(&folder).unwrap();
    let file = folder.join(format!("{id}.wasm"));
    fs::write(&file, bytes).unwrap();
    file
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_newer_minecraft_beside_the_launcher_is_in_the_list() {
        let dir = tempfile::tempdir().unwrap();
        let (mut lib, _) = Library::open(dir.path()).unwrap();
        let all = lib.saved.builds.len();
        let beside = dir.path().join("26.4.1");
        lib.add_newer(&beside);
        assert_eq!(lib.saved.builds.len(), all);
        fs::create_dir(&beside).unwrap();
        let program = beside.join(format!("kestrel-26.4.1{}", std::env::consts::EXE_SUFFIX));
        fs::write(&program, "").unwrap();
        lib.add_newer(&beside);
        lib.add_newer(&beside);
        assert_eq!(lib.saved.builds.len(), all + 1);
        // It isn't chosen by itself, and one whose program is gone is found again.
        assert_eq!(lib.client(), "java");
        lib.saved.builds[all].program = dir.path().join("gone/kestrel-26.4.1.exe");
        lib.add_newer(&beside);
        assert_eq!(lib.saved.builds[all].program, program);
    }

    #[test]
    fn added_plugins_have_to_work_and_can_go_again() {
        let dir = tempfile::tempdir().unwrap();
        let (mut lib, _) = Library::open(dir.path()).unwrap();
        let empty = plugin(dir.path(), "downloads", "mine", "Mine");
        assert!(lib.add_plugin(&fs::read(&empty).unwrap(), true).is_err());
        assert!(
            !lib.choices
                .on(&About::read(&fs::read(&empty).unwrap()).unwrap())
        );
        assert!(!dir.path().join("plugins/mine.wasm").exists());
        // Someone puts it in the folder themselves, under another name.
        let own = plugin(dir.path(), "plugins", "mine", "Mine");
        fs::rename(&own, own.with_file_name("other.wasm")).unwrap();
        lib.find_plugins();
        let shown = lib.data()["plugins"].clone();
        assert!(shown.list()[0].field("added").truthy());
        lib.apply("plugin_remove", &["mine".into()]).unwrap();
        assert!(lib.data()["plugins"].list().is_empty());
        assert!(lib.apply("plugin_remove", &["mine".into()]).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn a_folder_behind_a_link_works() {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir_all(dir.path().join("var/home")).unwrap();
        std::os::unix::fs::symlink(dir.path().join("var/home"), dir.path().join("home")).unwrap();
        let (mut lib, notice) = Library::open(&dir.path().join("home/Kestrel")).unwrap();
        assert!(notice.is_none());
        lib.apply("profile_add", &["Bed Wars".into()]).unwrap();
        assert!(dir.path().join("var/home/Kestrel/profiles.json").exists());
    }

    #[test]
    fn changes_survive_a_restart() {
        let dir = tempfile::tempdir().unwrap();
        let (mut lib, notice) = Library::open(dir.path()).unwrap();
        assert!(notice.is_none());
        lib.apply("profile_add", &["Bed Wars".into()]).unwrap();
        assert!(
            lib.active_plugins().is_empty()
                && lib
                    .apply("plugin_set", &["fps".into(), true.into()])
                    .is_err()
        );
        let file = plugin(dir.path(), "own", "fps", "FPS counter");
        lib.find_plugins();
        assert!(
            lib.add_plugin(&fs::read(&file).unwrap(), true)
                .unwrap_err()
                .contains("already comes with")
        );
        lib.apply("plugin_set", &["fps".into(), true.into()])
            .unwrap();
        lib.apply("server_add", &["".into(), "play.example.com:25565".into()])
            .unwrap();
        lib.apply("setting", &["tone".into(), "light".into()])
            .unwrap();
        lib.apply("player_set", &["Robin_1".into()]).unwrap();
        let (lib, _) = Library::open(dir.path()).unwrap();
        assert_eq!(
            lib.data()["account"].field("guest").text().as_ref(),
            "Robin_1"
        );
        assert_eq!(lib.profile().1, "Bed Wars");
        assert_eq!(lib.active_plugins(), ["fps"]);
        assert_eq!(lib.saved.servers[0].name, "play.example.com:25565");
        assert!(lib.look.light);
        assert_eq!(lib.saved.player, "Robin_1");
    }

    #[test]
    fn bad_input_is_refused_and_damage_is_kept_aside() {
        let dir = tempfile::tempdir().unwrap();
        let (mut lib, _) = Library::open(dir.path()).unwrap();
        for bad in ["", "--version", "a b", "x;y", "\"q\""] {
            assert!(
                lib.apply("server_add", &["S".into(), bad.into()]).is_err(),
                "{bad}"
            );
        }
        assert!(lib.apply("player_set", &["no spaces".into()]).is_err());
        assert!(lib.add_build(Path::new("relative.exe")).is_err());
        let own = lib.profile().0 as f64;
        assert!(lib.apply("profile_remove", &[own.into()]).is_err());
        fs::write(dir.path().join(FILE), b"{ not json").unwrap();
        let (_, notice) = Library::open(dir.path()).unwrap();
        assert!(notice.unwrap().contains("launcher.damaged-"));
        let kept = fs::read_dir(dir.path()).unwrap().flatten().any(|f| {
            f.file_name()
                .to_string_lossy()
                .starts_with("launcher.damaged-")
        });
        assert!(kept);
    }

    fn put(root: &Path, name: &str, text: &str) {
        let file = root.join(name);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, text).unwrap();
    }
    fn text(path: PathBuf) -> String {
        fs::read_to_string(path).unwrap()
    }

    /// Someone who used Sparrow before profiles had their own settings.
    fn before(root: &Path) -> Library {
        plugin(root, "own", "zoom", "Zoom");
        put(
            root,
            FILE,
            r#"{"schema":1,"player":"Robin_1","light":true,"theme":"classic"}"#,
        );
        put(root, "hud.kui", "my hud");
        put(
            root,
            "plugins.json",
            r#"{"schema":1,"profiles":{"1":{"on":{"zoom":true}}}}"#,
        );
        put(root, "minecraft/game/options.txt", "fov:0.5\nlang:de_DE\n");
        put(root, "account.bin", "secret");
        let (lib, notice) = Library::open(root).unwrap();
        assert!(notice.unwrap().contains("now part of your profile"));
        lib
    }

    #[test]
    fn an_update_changes_nothing_the_player_sees() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let lib = before(root);
        assert_eq!((&*lib.look.theme, lib.look.light), ("classic", true));
        assert_eq!(
            (lib.active_plugins(), lib.player()),
            (vec!["zoom"], "Robin_1")
        );
        assert_eq!(text(lib.own_folder().join("hud.kui")), "my hud");
        lib.check_out().unwrap();
        let live = text(root.join("minecraft/game/options.txt"));
        assert_eq!(live, "fov:0.5\nlang:de_DE\n");
        // The second start has nothing to say, and no copy holds the sign-in.
        assert!(Library::open(root).unwrap().1.is_none());
        let mut folders = vec![root.join("backups"), root.join("profiles")];
        while let Some(folder) = folders.pop() {
            for entry in fs::read_dir(folder).unwrap().flatten() {
                assert!(entry.file_name() != "account.bin");
                if entry.path().is_dir() {
                    folders.push(entry.path());
                }
            }
        }
    }

    #[test]
    fn profiles_keep_to_themselves() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let mut lib = before(root);
        let live = root.join("minecraft/game/options.txt");
        lib.apply("profile_duplicate", &[1.0.into(), "Bed Wars".into()])
            .unwrap();
        let copy = lib.profile().0;
        assert_eq!(
            (&*lib.look.theme, lib.active_plugins()),
            ("classic", vec!["zoom"])
        );
        // Change everything in the copy, the way the launcher and the game do.
        lib.look.theme = "kestrel".into();
        lib.save_look().unwrap();
        lib.apply("setting", &["tone".into(), "dark".into()])
            .unwrap();
        lib.apply("plugin_set", &["zoom".into(), false.into()])
            .unwrap();
        put(&lib.own_folder(), "hud.kui", "another hud");
        lib.check_out().unwrap();
        fs::write(&live, "fov:1.0\nlang:de_DE\n").unwrap();
        lib.apply("profile_use", &[1.0.into()]).unwrap();
        assert_eq!((&*lib.look.theme, lib.look.light), ("classic", true));
        assert_eq!(lib.active_plugins(), ["zoom"]);
        assert_eq!(text(lib.own_folder().join("hud.kui")), "my hud");
        lib.check_out().unwrap();
        assert!(text(live.clone()).contains("fov:0.5\n"));
        lib.apply("profile_step", &[1.0.into()]).unwrap();
        assert_eq!((lib.profile().0, &*lib.look.theme), (copy, "kestrel"));
        lib.check_out().unwrap();
        assert!(text(live).contains("fov:1.0\n") && lib.active_plugins().is_empty());
        // Names are checked, and a new one can start from Sparrow's defaults.
        for bad in ["bed wars", "", "Default"] {
            let made = lib.apply("profile_new", &[bad.into()]);
            assert!(made.is_err(), "{bad}");
        }
        let one = copy as f64;
        assert!(
            lib.apply("profile_rename", &[one.into(), "default".into()])
                .is_err()
        );
        lib.apply("profile_rename", &[one.into(), "Bed wars".into()])
            .unwrap();
        lib.apply("profile_new", &["Plain".into()]).unwrap();
        assert!(!lib.own_folder().join("hud.kui").exists());
        assert_eq!((&*lib.look.theme, lib.look.light), ("kestrel", false));
    }

    #[test]
    fn backups_restore_replace_and_survive_a_deleted_profile() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let mut lib = before(root);
        lib.apply("backup_make", &[1.0.into()]).unwrap();
        let made = lib.backups[0].id.clone();
        lib.apply("plugin_set", &["zoom".into(), false.into()])
            .unwrap();
        put(&lib.own_folder(), "hud.kui", "worse");
        lib.apply("backup_restore", &[made.as_str().into(), 1.0.into()])
            .unwrap();
        assert_eq!(lib.active_plugins(), ["zoom"]);
        assert_eq!(text(lib.own_folder().join("hud.kui")), "my hud");
        let kinds = |lib: &Library| {
            lib.data()["backups"]
                .list()
                .iter()
                .map(|b| b.field("why").text().to_string())
                .collect::<Vec<_>>()
        };
        assert!(kinds(&lib).contains(&"restore".into()));
        assert!(lib.apply("profile_remove", &[1.0.into()]).is_err());
        lib.apply("backup_add", &[made.as_str().into()]).unwrap();
        assert_eq!(lib.profile().1, "Default 2");
        // A game that is open keeps its profile.
        lib.check_out().unwrap();
        let own = lib.profile().0 as f64;
        put(root, "game.lock", "open");
        let game = fs::File::open(root.join("game.lock")).unwrap();
        game.lock().unwrap();
        assert!(
            lib.apply("profile_remove", &[own.into()])
                .unwrap_err()
                .contains("Close")
        );
        assert!(
            lib.apply("backup_restore", &[made.as_str().into(), own.into()])
                .is_err()
        );
        assert!(lib.check_out().is_err());
        drop(game);
        // Deleting the one in use moves on to another and keeps a last copy.
        lib.apply("profile_remove", &[own.into()]).unwrap();
        assert_eq!(lib.profile().1, "Default");
        assert!(kinds(&lib).contains(&"delete".into()));
        assert!(!root.join(format!("profiles/{own}")).exists());
        // A damaged backup changes nothing.
        put(&root.join("backups").join(&made), "hud.kui", "changed");
        let refused = lib.apply("backup_restore", &[made.as_str().into(), 1.0.into()]);
        assert!(refused.unwrap_err().contains("nothing was changed"));
        lib.apply("backup_remove", &[made.as_str().into()]).unwrap();
        assert!(!root.join("backups").join(&made).exists());
        assert!(lib.apply("backup_remove", &["../profiles".into()]).is_err());
        assert_eq!(text(lib.own_folder().join("hud.kui")), "my hud");
    }

    #[test]
    fn a_damaged_list_of_profiles_is_set_aside() {
        let dir = tempfile::tempdir().unwrap();
        let mut lib = before(dir.path());
        lib.apply("profile_add", &["Bed Wars".into()]).unwrap();
        put(dir.path(), "profiles.json", "{ half");
        let (lib, notice) = Library::open(dir.path()).unwrap();
        assert!(notice.unwrap().contains("profiles.damaged-"));
        // The first profile finds its own files again.
        assert_eq!(
            (&*lib.look.theme, lib.active_plugins()),
            ("classic", vec!["zoom"])
        );
    }

    #[test]
    fn a_crash_names_what_is_new() {
        let dir = tempfile::tempdir().unwrap();
        let mut lib = before(dir.path());
        Last::begin(&lib.root, 1, 1, false).unwrap();
        assert!(lib.game_over(true).unwrap().is_empty());
        plugin(dir.path(), "own", "reach", "Reach display");
        lib.find_plugins();
        lib.apply("plugin_set", &["reach".into(), true.into()])
            .unwrap();
        Last::begin(&lib.root, 1, 1, false).unwrap();
        assert_eq!(lib.game_over(false).unwrap(), ["Reach display"]);
        // Without plugins, it can't be one of them.
        Last::begin(&lib.root, 1, 1, true).unwrap();
        assert!(lib.game_over(false).unwrap().is_empty());
        assert_eq!(lib.active_plugins().len(), 2);
    }
}
