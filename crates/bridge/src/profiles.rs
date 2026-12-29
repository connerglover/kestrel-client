//! The launcher's profiles, for switching and backing up inside the game.
use kestrel_interface::Value;
use kestrel_plugins::{About, Choices};
use kestrel_store::{
    Store,
    own::{self, Backup, Look, Own, Why},
};
use std::{
    fs,
    path::{Path, PathBuf},
};

const THEME: &str = "kestrel";

/// A profile the way the menu lists it.
struct One {
    id: u64,
    name: String,
    look: String,
    plugins: usize,
    account: String,
}
pub struct Profiles {
    own: Own,
    home: PathBuf,
    /// The profile that this game uses now.
    pub here: u64,
    all: Vec<One>,
    backups: Vec<Backup>,
}

fn told(e: kestrel_store::Error) -> String {
    e.to_string()
}

impl Profiles {
    /// Without a launcher that gave each profile its own files, there are none.
    pub fn open(home: &Path, game: &Path, here: u64) -> Option<Self> {
        let mut own = Own::at(home, game)?;
        own.other = !cfg!(feature = "opengl");
        Some(Self {
            own,
            home: home.into(),
            here,
            all: Vec::new(),
            backups: Vec::new(),
        })
    }
    fn store(&self) -> Result<Store, String> {
        Store::open_existing(&self.home).map_err(told)
    }
    /// Read the list again. The launcher may have changed it.
    pub fn look_around(&mut self, plugins: &[About], choices: &Choices) {
        let Ok(store) = self.store() else {
            return;
        };
        let plain = Look::new(THEME, false);
        let one = |p: &kestrel_store::Profile| {
            let mut own = choices.clone();
            own.profile(p.id);
            let who = self.own.peek(p.id).unwrap_or_else(|| plain.clone());
            One {
                id: p.id,
                name: p.name.clone(),
                look: self.own.facts(p.id).unwrap_or_default().look,
                plugins: plugins.iter().filter(|a| own.on(a)).count(),
                account: who.account.map_or(String::new(), |a| a.name),
            }
        };
        self.all = store.profiles().iter().map(one).collect();
        self.backups = self.own.backups().0;
    }
    /// What themes see. `look` is the name of the one in use, which may not be
    /// saved yet.
    pub fn list(&self, look: &str) -> Value {
        let one = |(i, p): (usize, &One)| {
            let here = p.id == self.here;
            Value::map([
                ("id", (p.id as f64).into()),
                ("index", (i as f64).into()),
                ("name", p.name.as_str().into()),
                ("here", here.into()),
                ("look", if here { look } else { &p.look }.into()),
                ("plugins", (p.plugins as f64).into()),
                ("account", p.account.as_str().into()),
            ])
        };
        self.all.iter().enumerate().map(one).collect()
    }
    /// Every backup, newest first.
    pub fn backups(&self) -> Value {
        let now = own::now();
        let one = |b: &Backup| {
            let here = self.all.iter().find(|p| p.id == b.profile);
            let why = match b.why {
                Why::Made => "Made by you",
                Why::Update => "Before the update to profiles",
                Why::Restore => "Before a change",
                Why::Delete => "Before it was deleted",
                Why::Daily => "Made once a day",
            };
            Value::map([
                ("id", b.id.as_str().into()),
                ("profile", (b.profile as f64).into()),
                ("name", here.map_or(&b.name, |p| &p.name).as_str().into()),
                ("gone", here.is_none().into()),
                ("why", why.into()),
                (
                    "age",
                    own::ago("Backed up", now.saturating_sub(b.made))
                        .as_str()
                        .into(),
                ),
            ])
        };
        self.backups.iter().map(one).collect()
    }
    /// Kestrel's theme and those in the themes folder.
    pub fn themes(&self) -> Value {
        let here = self.own.peek(self.here).map_or(THEME.into(), |l| l.theme);
        let one = |id: &str, name: &str, note: &str| {
            Value::map([
                ("id", id.into()),
                ("name", name.into()),
                ("note", note.into()),
                ("here", (id == here).into()),
            ])
        };
        let mut names: Vec<(String, &str)> = fs::read_dir(self.home.join("themes"))
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|f| {
                let name = f.file_name().into_string().ok()?;
                let folder = own::theme_folder(&self.home, &format!("my/{name}"))?;
                let has = |file: &str| folder.join(file).is_file();
                let note = match (has("game.kui"), has("hud.kui"), has("theme.kui")) {
                    (true, true, _) => "Changes these menus and the HUD",
                    (true, false, _) => "Changes these menus",
                    (false, true, _) => "Changes the HUD",
                    (false, false, true) => "Changes the launcher only",
                    _ => return None,
                };
                Some((name, note))
            })
            .collect();
        names.sort_by_key(|n| n.0.to_lowercase());
        names.truncate(100);
        let own = names
            .iter()
            .map(|(n, note)| one(&format!("my/{n}"), n, note));
        std::iter::once(one(THEME, "Kestrel", "Comes with Kestrel"))
            .chain(own)
            .collect()
    }
    pub fn name(&self) -> &str {
        let here = self.all.iter().find(|p| p.id == self.here);
        here.map_or("", |p| &p.name)
    }
    pub fn names(&self) -> Vec<(u64, String)> {
        self.all.iter().map(|p| (p.id, p.name.clone())).collect()
    }
    /// Whether a profile still exists.
    pub fn knows(&self, id: u64) -> bool {
        self.store()
            .is_ok_and(|s| s.profiles().iter().any(|p| p.id == id))
    }
    pub fn folder(&self) -> PathBuf {
        self.own.folder(self.here)
    }
    /// The folder of the profile's theme, if it isn't one of Kestrel's.
    pub fn theme(&self) -> Option<PathBuf> {
        let look = self.own.peek(self.here)?;
        own::theme_folder(&self.home, &look.theme)
    }

    /// Put another profile's settings where the game reads them and choose it for
    /// the launcher too. The game has to save its own options first and read them
    /// again afterwards.
    pub fn switch(&mut self, id: u64) -> Result<(), String> {
        let mut store = self.store()?;
        if !store.profiles().iter().any(|p| p.id == id) {
            return Err("That profile is no longer there.".into());
        }
        let before = self.here;
        let done = self.own.check_out(id).map_err(told);
        let done = done.and_then(|()| store.save_changes(|p| p.select(id)).map_err(told));
        if let Err(e) = done {
            // Everything stays with the profile that was in use.
            let back = self.own.check_out(before).map_err(told);
            let back = back.err().map(|e| format!(" {e}")).unwrap_or_default();
            return Err(format!("Could not switch the profile. {e}{back}"));
        }
        self.here = id;
        Ok(())
    }
    fn name_of(&self, store: &Store, id: u64) -> Result<String, String> {
        let one = store.profiles().iter().find(|p| p.id == id);
        Ok(one.ok_or("That profile is no longer there.")?.name.clone())
    }
    /// A name that no other profile has.
    fn free_name(store: &Store, name: &str, except: Option<u64>) -> Result<String, String> {
        let name = name.trim();
        if name.is_empty() || name.chars().count() > 40 || name.chars().any(char::is_control) {
            return Err("Use a name of up to 40 characters.".into());
        }
        let key = name.to_lowercase();
        let mut all = store.profiles().iter();
        if all.any(|p| Some(p.id) != except && p.name.to_lowercase() == key) {
            return Err("Another profile already has this name.".into());
        }
        Ok(name.into())
    }
    /// Add a profile that has everything another one has, or Kestrel's defaults
    /// without one. The game has to save its options first.
    pub fn add(
        &mut self,
        from: Option<u64>,
        name: &str,
        choices: &mut Choices,
    ) -> Result<u64, String> {
        let mut store = self.store()?;
        if let Some(from) = from {
            self.name_of(&store, from)?;
        }
        let name = Self::free_name(&store, name, None)?;
        let id = store.save_changes(|p| p.create(&name, "")).map_err(told)?;
        let done = match from {
            Some(from) => self.own.copy(from, id).map_err(told),
            None => self.own.fresh(id, &Look::new(THEME, false)).map_err(told),
        };
        let done = done.and_then(|()| from.map_or(Ok(()), |from| choices.copy(from, id)));
        self.whole(&mut store, id, choices, done)?;
        Ok(id)
    }
    /// Don't leave half a profile behind.
    fn whole(
        &self,
        store: &mut Store,
        id: u64,
        choices: &mut Choices,
        done: Result<(), String>,
    ) -> Result<(), String> {
        done.or_else(|e| {
            let _ = self.own.remove(id);
            let _ = choices.forget(id);
            store.save_changes(|p| p.remove_profile(id)).map_err(told)?;
            Err(e)
        })
    }
    pub fn rename(&mut self, id: u64, name: &str) -> Result<(), String> {
        let mut store = self.store()?;
        let name = Self::free_name(&store, name, Some(id))?;
        store.save_changes(|p| p.rename(id, &name)).map_err(told)
    }
    /// Delete a profile that isn't in use. A backup of it stays. Returns its name.
    pub fn remove(&mut self, id: u64, choices: &mut Choices) -> Result<String, String> {
        if id == self.here {
            return Err("Use another profile first, then delete this one.".into());
        }
        let mut store = self.store()?;
        let name = self.name_of(&store, id)?;
        choices.refresh();
        self.own
            .backup(id, &name, Why::Delete, choices.export(id))
            .map_err(told)?;
        store.save_changes(|p| p.remove_profile(id)).map_err(told)?;
        choices.forget(id)?;
        self.own.remove(id).map_err(told)?;
        Ok(name)
    }
    /// Give a profile what one of its backups has, after backing up how it is
    /// now. A profile that is gone comes back. Answers with its id and name.
    pub fn restore(
        &mut self,
        backup: &str,
        choices: &mut Choices,
    ) -> Result<(u64, String), String> {
        let (all, _) = self.own.backups();
        let about = all.iter().find(|b| b.id == backup);
        let about = about.ok_or("That backup is no longer there.")?;
        let checked = self.own.check(backup).map_err(told)?;
        let mut store = self.store()?;
        self.own.settle().map_err(told)?;
        choices.refresh();
        if let Ok(name) = self.name_of(&store, about.profile) {
            let id = about.profile;
            self.own
                .backup(id, &name, Why::Restore, choices.export(id))
                .map_err(told)?;
            self.own.restore(&checked, id).map_err(told)?;
            choices.import(id, checked.plugins())?;
            return Ok((id, name));
        }
        let base: String = checked.name().chars().take(36).collect();
        let mut names =
            std::iter::once(base.clone()).chain((2..100).map(|n| format!("{base} {n}")));
        let name = names.find(|n| Self::free_name(&store, n, None).is_ok());
        let name = name.ok_or("Rename a profile first.")?;
        let id = store.save_changes(|p| p.create(&name, "")).map_err(told)?;
        let done = self.own.restore(&checked, id).map_err(told);
        let done = done.and_then(|()| choices.import(id, checked.plugins()));
        self.whole(&mut store, id, choices, done)?;
        Ok((id, name))
    }
    pub fn forget_backup(&mut self, backup: &str) -> Result<(), String> {
        self.own.remove_backup(backup).map_err(told)
    }
    /// Use another theme for the profile in use.
    pub fn use_theme(&mut self, id: &str) -> Result<(), String> {
        let folder = own::theme_folder(&self.home, id);
        if id != THEME && !folder.is_some_and(|f| f.is_dir()) {
            return Err("That theme is no longer there.".into());
        }
        let look = self.own.peek(self.here);
        let mut look = look.unwrap_or_else(|| Look::new(THEME, false));
        look.theme = id.into();
        self.own.set_look(self.here, &look).map_err(told)
    }
    /// Who the profile in use always plays as, or nobody.
    pub fn always(&self) -> String {
        let look = self.own.peek(self.here);
        look.and_then(|l| l.account)
            .map_or(String::new(), |a| a.name)
    }
    /// It plays as whoever is chosen, unless it was already set to this one.
    pub fn free(&mut self, id: &str) -> Result<(), String> {
        let Some(mut look) = self.own.peek(self.here) else {
            return Ok(());
        };
        if look.account.take_if(|a| a.id != id).is_none() {
            return Ok(());
        }
        self.own.set_look(self.here, &look).map_err(told)
    }
    /// Back up the profile in use. Returns its name.
    pub fn back_up(&mut self, choices: &Choices) -> Result<String, String> {
        let store = self.store()?;
        let here = store.profiles().iter().find(|p| p.id == self.here);
        let name = here.ok_or("This profile is no longer there.")?.name.clone();
        let done = self.own.settle().and_then(|()| {
            let plugins = choices.export(self.here);
            self.own.backup(self.here, &name, Why::Made, plugins)
        });
        done.map_err(|e| format!("Could not back up {name}. {e}"))?;
        Ok(name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn camera_settings_are_the_same_everywhere() {
        assert_eq!(kestrel_overlay::options::YOURS, own::CAMERA);
    }

    #[test]
    fn a_game_switches_and_backs_up_its_profile() {
        let dir = std::env::temp_dir().join(format!("kestrel-switch-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let game = dir.join("minecraft/game");
        fs::create_dir_all(&game).unwrap();
        // A player without a launcher has no profiles.
        assert!(Profiles::open(&dir, &game, 0).is_none());

        let mut store = Store::open(&dir).unwrap();
        let first = store.selected().id;
        let other = store.save_changes(|p| p.create("Bed Wars", "")).unwrap();
        let plain = Look::new(THEME, false);
        let all = [(first, "Default"), (other, "Bed Wars")];
        let live = game.join("options.txt");
        fs::write(&live, "fov:0.5\nlang:de_DE\n").unwrap();
        let none = |_| serde_json::Value::Null;
        let (own, _) = Own::open(&dir, &game, &all, first, &plain, none).unwrap();
        own.check_out(first).unwrap();
        let mut look = plain.clone();
        look.theme = "my/mine".into();
        own.fresh(other, &look).unwrap();

        let (choices, _) = Choices::open(&dir.join("plugins.json"), first);
        let mut p = Profiles::open(&dir, &game, first).unwrap();
        p.look_around(&[], &choices);
        assert_eq!((p.name(), p.theme()), ("Default", None));
        assert_eq!(&*p.list("Mine").list()[0].field("look").text(), "Mine");

        // The game changed something in this profile and then in the other.
        fs::write(&live, "fov:0.75\nlang:de_DE\n").unwrap();
        p.switch(other).unwrap();
        assert_eq!((p.here, p.name()), (other, "Bed Wars"));
        assert_eq!(p.theme(), Some(dir.join("themes/mine")));
        let text = || fs::read_to_string(&live).unwrap();
        assert!(text().contains("fov:0.0\n") && text().contains("lang:de_DE\n"));
        assert_eq!(Store::open(&dir).unwrap().selected().id, other);
        fs::write(&live, text().replace("fov:0.0", "fov:1.0")).unwrap();
        assert!(p.switch(99).is_err() && p.here == other);
        p.switch(first).unwrap();
        assert!(text().contains("fov:0.75\n"));
        assert_eq!(p.own.facts(other).unwrap().fov, 110.);

        fs::write(&live, text().replace("fov:0.75", "fov:0.25")).unwrap();
        assert_eq!(p.back_up(&choices).unwrap(), "Default");
        let (backups, _) = p.own.backups();
        let made = backups.iter().find(|b| b.why == Why::Made).unwrap();
        let checked = p.own.check(&made.id).unwrap();
        assert_eq!(checked.facts().fov, 80.);

        // Everything else that players do with profiles.
        let mut choices = choices;
        let copy = p.add(Some(first), " Copy ", &mut choices).unwrap();
        assert!(p.add(Some(first), "copy", &mut choices).is_err());
        assert_eq!(p.own.facts(copy).unwrap().fov, 80.);
        p.rename(copy, "Second").unwrap();
        assert!(p.rename(copy, "Bed Wars").is_err());
        p.look_around(&[], &choices);
        assert_eq!(p.names().last().unwrap().1, "Second");
        assert!(p.remove(first, &mut choices).is_err());
        assert_eq!(p.remove(copy, &mut choices).unwrap(), "Second");
        p.look_around(&[], &choices);
        let backups = p.backups();
        let gone = &backups.list()[0];
        assert!(gone.field("gone").truthy() && &*gone.field("name").text() == "Second");
        let (back, name) = p.restore(&gone.field("id").text(), &mut choices).unwrap();
        assert_eq!((back != copy, &*name), (true, "Second"));
        // One of the profile in use reaches the game's own file at once.
        fs::write(&live, text().replace("fov:0.25", "fov:1.0")).unwrap();
        assert_eq!(p.restore(&made.id, &mut choices).unwrap().0, first);
        assert!(text().contains("fov:0.25\n"));

        let mine = dir.join("themes/mine");
        fs::create_dir_all(&mine).unwrap();
        assert!(p.use_theme("my/none").is_err());
        fs::write(mine.join("game.kui"), "").unwrap();
        p.use_theme("my/mine").unwrap();
        assert_eq!(p.theme(), Some(mine));
        let here = p.themes().list()[1].clone();
        assert!(here.field("here").truthy());
        assert_eq!(&*here.field("note").text(), "Changes these menus");
        fs::remove_dir_all(dir).unwrap();
    }
}
