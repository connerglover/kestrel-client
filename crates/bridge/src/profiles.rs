//! The launcher's profiles, for switching and backing up inside the game.
use kestrel_interface::Value;
use kestrel_plugins::{About, Choices};
use kestrel_store::{
    Store,
    own::{self, Look, Own, Why},
};
use std::path::{Path, PathBuf};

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
}

fn told(e: kestrel_store::Error) -> String {
    e.to_string()
}

impl Profiles {
    /// Without a launcher that gave each profile its own files, there are none.
    pub fn open(home: &Path, game: &Path, here: u64) -> Option<Self> {
        Some(Self {
            own: Own::at(home, game)?,
            home: home.into(),
            here,
            all: Vec::new(),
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
    use std::fs;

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
        fs::remove_dir_all(dir).unwrap();
    }
}
