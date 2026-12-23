//! Everything the launcher remembers. Themes see it as data and change it through actions.
use crate::sources::{self, Offer, Sources};
use kestrel_account::Account;
use kestrel_interface::Value;
use kestrel_plugins::{
    About, Choices,
    about::{self, Found},
    choices, panel,
};
use kestrel_store::Store;
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
    time::SystemTime,
};

pub type Result<T> = std::result::Result<T, String>;
const FILE: &str = "launcher.json";
const LIMIT: u64 = 1 << 20;
const MOST: usize = 64;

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
    /// The game from Mojang with Kestrel added, which the launcher downloads itself.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub official: bool,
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

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Saved {
    schema: u32,
    next: u64,
    pub player: String,
    pub light: bool,
    pub calm: bool,
    pub after: After,
    pub theme: String,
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
            after: After::Hide,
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
    /// Who is signed in.
    pub account: Option<Account>,
    profiles: Store,
    plugins: Vec<About>,
    /// Plugins the player added.
    added: BTreeSet<String>,
    choices: Choices,
    pub sources: Sources,
}

/// Kestrel's own plugins. They sit in the add-on, which the game reads too.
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

pub fn write_whole(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let folder = path.parent().unwrap_or(Path::new("."));
    let mut file = tempfile::NamedTempFile::new_in(folder)?;
    file.write_all(bytes)?;
    file.as_file().sync_all()?;
    file.persist(path).map_err(|e| e.error)?;
    Ok(())
}

impl Library {
    /// Returns a message when saved settings could not be used.
    pub fn open(root: &Path) -> Result<(Self, Option<String>)> {
        fs::create_dir_all(root).map_err(|e| format!("Could not open the data folder. {e}"))?;
        let path = root.join(FILE);
        let mut notice = None;
        let saved = match fs::metadata(&path) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => Saved::default(),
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
                        let stamp = SystemTime::now()
                            .duration_since(SystemTime::UNIX_EPOCH)
                            .map_or(0, |d| d.as_secs());
                        let aside = root.join(format!("launcher.damaged-{stamp}.json"));
                        fs::rename(&path, &aside)
                            .map_err(|e| format!("Could not set aside {FILE}. {e}"))?;
                        notice = Some(format!(
                            "Your launcher settings were damaged, so they were reset. The old file is {}.",
                            aside.display()
                        ));
                        Saved::default()
                    }
                }
            }
        };
        let profiles = Store::open(root).map_err(|e| format!("Could not read profiles. {e}"))?;
        let selected = profiles.selected().id;
        let (choices, damaged) = Choices::open(&root.join(choices::FILE), selected);
        let mut library = Self {
            root: root.into(),
            saved,
            account: Account::load(root),
            profiles,
            plugins: Vec::new(),
            added: BTreeSet::new(),
            choices,
            sources: Sources::open(root),
        };
        library.add_official();
        let problems = library.find_plugins();
        library.keep_old_choices()?;
        let notice = notice.or(damaged).or(problems);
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
    pub fn add_plugin(&mut self, file: &Path) -> Result<String> {
        let own = self.plugins.iter().filter(|p| !self.added.contains(&p.id));
        let own: Vec<_> = own.collect();
        let about = about::add(file, &own, &self.root.join("plugins"))
            .map_err(|e| format!("That plugin can't be added. {e}"))?;
        self.find_plugins();
        self.sources.forget(&about.id)?;
        self.choices.switch(&about.id, true)?;
        Ok(about.name)
    }
    /// Add or update a plugin that a source offered. Returns what to tell the player.
    pub fn install(&mut self, source: &str, offer: &Offer, bytes: &[u8]) -> Result<String> {
        let about = sources::check(offer, bytes)?;
        let old = self.plugins.iter().find(|p| p.id == about.id).cloned();
        if old.is_some() && self.sources.origin(&about.id) != Some(source) {
            return Err("You already have another plugin with its id.".into());
        }
        let own = self.plugins.iter().filter(|p| !self.added.contains(&p.id));
        let own: Vec<_> = own.collect();
        about::put(bytes, &own, &self.root.join("plugins"))?;
        self.sources.keep(source, offer)?;
        self.find_plugins();
        let (name, id) = (&about.name, &about.id);
        let Some(old) = old else {
            self.choices.rest(id)?;
            return Ok(format!(
                "{name} is added. Turn it on when you want to use it."
            ));
        };
        let more = |new: &[String], old: &[String]| new.iter().any(|n| !old.contains(n));
        if more(&about.reads, &old.reads) || more(&about.changes, &old.changes) {
            self.choices.rest(id)?;
            return Ok(format!(
                "{name} is updated. It can do more than before, so it is off until you turn it on again."
            ));
        }
        Ok(format!(
            "{name} is updated. A game that is open uses it after a restart."
        ))
    }
    /// Whether a setting's name in the theme belongs to a plugin's key.
    pub fn takes_key(&self, id: &str) -> bool {
        panel::named(&self.plugins.iter().collect::<Vec<_>>(), id).is_some()
    }
    pub fn set_key(&mut self, id: &str, code: i32) -> Result<()> {
        let all: Vec<_> = self.plugins.iter().collect();
        panel::key(&all, &mut self.choices, id, code)
    }
    /// Take over what the game changed.
    pub fn catch_up(&mut self) {
        self.choices.refresh();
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
    /// The name to play with.
    pub fn player(&self) -> &str {
        self.account
            .as_ref()
            .map_or(&self.saved.player, |a| a.name())
    }
    /// The sign-in as themes see it. `waiting` is true while the browser is open.
    pub fn who(&self, waiting: bool) -> Value {
        let state = match &self.account {
            _ if waiting => "waiting",
            Some(_) => "in",
            None => "out",
        };
        let official = self.build().is_some_and(|b| b.official);
        let needed = official && self.account.is_none() && !crate::launch::GUESTS;
        Value::map([
            ("state", state.into()),
            (
                "name",
                self.account.as_ref().map_or("", Account::name).into(),
            ),
            ("guest", self.saved.player.as_str().into()),
            ("needed", needed.into()),
        ])
    }
    pub fn sign_in(&mut self, account: Account) -> Result<()> {
        let saved = account.save(&self.root);
        self.account = Some(account);
        saved.map_err(|e| format!("You're signed in until Kestrel closes. {e}"))
    }
    pub fn sign_out(&mut self) -> Result<()> {
        self.account = None;
        Account::forget(&self.root).map_err(|e| format!("Could not remove the saved sign-in. {e}"))
    }
    /// Where the downloaded game lives.
    pub fn game_folder(&self) -> PathBuf {
        self.root.join("minecraft")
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
    /// Which client Play starts: Mojang's Java game, or a build of the Rust one.
    pub fn client(&self) -> &'static str {
        if self.build().is_some_and(|b| b.official) {
            "java"
        } else {
            "rust"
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
            "rust" => {
                let mut own = builds.filter(|b| !b.official);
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
        let stem = program.file_stem().unwrap_or_default().to_string_lossy();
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

    /// Handle an action that only changes saved data.
    pub fn apply(&mut self, name: &str, args: &[Value]) -> Result<()> {
        let all: Vec<_> = self.plugins.iter().collect();
        if let Some(done) = panel::act(&all, &mut self.choices, name, args) {
            return done;
        }
        let id = |i: usize| args[i].num().unwrap_or(0.) as u64;
        let text = |i: usize| args[i].text().to_string();
        match name {
            "profile_use" => self.edit(|p| p.select(id(0)))?,
            "profile_step" => {
                let list = self.profiles.profiles();
                let now = self.profiles.selected().id;
                let at = list.iter().position(|p| p.id == now).unwrap_or(0) as i64;
                let step = args[0].num().unwrap_or(0.).signum() as i64;
                let next = list[(at + step).rem_euclid(list.len() as i64) as usize].id;
                self.edit(|p| p.select(next))?;
            }
            "profile_add" => {
                let name = clean_name(&text(0))?;
                let style = self.profiles.selected().kss.clone();
                let from = self.profiles.selected().id;
                self.edit(|p| {
                    let id = p.create(&name, &style)?;
                    p.select(id)
                })?;
                // It starts with the plugins of the profile it was made from.
                self.choices.copy(from, self.profiles.selected().id)?;
            }
            "profile_remove" => {
                if id(0) == self.profiles.selected().id {
                    return Err("Switch to another profile before removing this one.".into());
                }
                self.edit(|p| p.remove_profile(id(0)))?;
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
            "setting" => match (&*text(0), &*text(1)) {
                ("tone", "dark") => self.saved.light = false,
                ("tone", "light") => self.saved.light = true,
                ("after", "hide") => self.saved.after = After::Hide,
                ("after", "stay") => self.saved.after = After::Stay,
                ("after", "close") => self.saved.after = After::Close,
                ("calm", _) => self.saved.calm = args[1].truthy(),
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

    /// The library's part of the data that themes read.
    pub fn data(&self) -> BTreeMap<String, Value> {
        let selected = self.profiles.selected().id;
        let list = self.profiles.profiles();
        let profile = |(index, p): (usize, &kestrel_store::Profile)| {
            let mut choices = self.choices.clone();
            choices.profile(p.id);
            let names = self.plugins.iter().filter(|q| choices.on(q));
            Value::map([
                ("id", (p.id as f64).into()),
                ("index", (index as f64).into()),
                ("name", p.name.as_str().into()),
                ("plugins", names.map(|q| Value::from(&*q.name)).collect()),
            ])
        };
        let current = list.iter().enumerate().find(|(_, p)| p.id == selected);
        let here = self.game_folder().join("natives").is_dir();
        let note = |b: &Build| match (b.official, here) {
            (false, _) => age(&b.program),
            (true, true) => "The original game with Kestrel added".into(),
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
            ])
        });
        let have = |id: &str| {
            let plugin = self.plugins.iter().find(|p| p.id == id)?;
            Some(self.choices.on(plugin))
        };
        let added = |id: &str| self.added.contains(id);
        let plugins = panel::data(self.plugins.iter(), &self.choices, &added);
        [
            ("dark", (!s.light).into()),
            ("calm", s.calm.into()),
            ("player", self.player().into()),
            // States can start from this, so it is here from the first moment.
            ("account", self.who(false)),
            ("profile", current.map(profile).unwrap_or_default()),
            ("profiles", list.iter().enumerate().map(profile).collect()),
            ("plugins", plugins),
            ("sources", self.sources.data(&have)),
            ("sources_busy", self.sources.busy().into()),
            ("servers", servers.collect()),
            ("client", self.client().into()),
            ("build", self.build().map(build).unwrap_or_default()),
            ("builds", s.builds.iter().map(build).collect()),
            ("settings", Value::map([("after", after.into())])),
        ]
        .into_iter()
        .map(|(k, v)| (k.into(), v))
        .collect()
    }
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
    let minutes = time.elapsed().map_or(0, |d| d.as_secs() / 60);
    let count =
        |n: u64, unit: &str| format!("Built {n} {unit}{} ago", if n == 1 { "" } else { "s" });
    match minutes {
        0 => "Built just now".into(),
        1..60 => count(minutes, "minute"),
        60..1440 => count(minutes / 60, "hour"),
        _ => count(minutes / 1440, "day"),
    }
}

/// Write a plugin that has a description and nothing else.
#[cfg(test)]
pub fn plugin(root: &Path, folder: &str, id: &str, name: &str) -> PathBuf {
    let about = format!(
        r##"{{"id":"{id}","name":"{name}","note":"Made for a test.","group":"HUD","settings":[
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
    fn added_plugins_have_to_work_and_can_go_again() {
        let dir = tempfile::tempdir().unwrap();
        let (mut lib, _) = Library::open(dir.path()).unwrap();
        let empty = plugin(dir.path(), "downloads", "mine", "Mine");
        assert!(
            lib.add_plugin(&empty)
                .unwrap_err()
                .contains("can't be added")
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
            lib.add_plugin(&file)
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
        assert!(lib.saved.light);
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
}
