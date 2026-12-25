//! The player's accounts, for switching in the main menu. They are the launcher's, in
//! the same file. Themes see names and faces. Only the game gets a session.
use kestrel_account::{Account, Problem, Web, face, open_link};
use kestrel_interface::Value;
use std::{
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{Receiver, channel},
    },
    time::UNIX_EPOCH,
};

/// Whoever plays next, and something to say about it.
type Done = Result<(Account, &'static str), Problem>;
struct Work {
    /// The browser is open.
    adding: bool,
    stop: Arc<AtomicBool>,
    done: Receiver<Done>,
}
pub struct Accounts {
    root: PathBuf,
    all: Vec<Account>,
    work: Option<Work>,
    told: String,
    /// Whom the list was last shown to, or nobody after a change.
    seen: Option<String>,
}

pub fn knows(action: &str) -> bool {
    action.starts_with("account_")
}

/// A session for this account, a new one if the old one is about to end.
fn fresh(account: Account, web: &dyn Web) -> Done {
    if !account.stale() {
        return Ok((account, ""));
    }
    match account.renew(web) {
        Ok(new) => Ok((new, "")),
        Err(Problem::Offline(_)) => Ok((
            account,
            "Microsoft can't be reached. Single player works, but servers may refuse you.",
        )),
        Err(e) => Err(e),
    }
}

impl Accounts {
    pub fn open(root: &Path) -> Self {
        Self {
            root: root.into(),
            all: Account::load(root).0,
            work: None,
            told: String::new(),
            seen: None,
        }
    }
    pub fn act<W: Web + Send + 'static>(&mut self, action: &str, id: &str, web: W) {
        self.seen = None;
        match action {
            "account_page" => {
                // The launcher may have changed them.
                self.all = Account::load(&self.root).0;
                self.told.clear();
            }
            "account_use" if self.work.is_none() => {
                if let Some(a) = self.all.iter().find(|a| a.id() == id).cloned() {
                    self.start(false, move |_| fresh(a, &web));
                }
            }
            "account_add" if self.work.is_none() => self.start(true, move |stop| {
                Account::sign_in(&web, Vec::new(), open_link, stop).map(|a| (a, ""))
            }),
            "account_cancel" => {
                if let Some(work) = self.work.take_if(|w| w.adding) {
                    work.stop.store(true, Ordering::Relaxed);
                }
            }
            _ => {}
        }
    }
    fn start(&mut self, adding: bool, run: impl FnOnce(&AtomicBool) -> Done + Send + 'static) {
        self.told.clear();
        let stop = Arc::new(AtomicBool::new(false));
        let (send, done) = channel();
        let (root, stopped) = (self.root.clone(), stop.clone());
        std::thread::spawn(move || {
            let made = run(&stopped);
            if let Ok((a, _)) = &made
                && (adding || !face(&root, a.id()).is_file())
            {
                a.keep_face(&root);
            }
            let _ = send.send(made);
        });
        self.work = Some(Work { adding, stop, done });
    }
    /// Whoever plays from now on, once that is known. They are saved by then.
    pub fn next(&mut self) -> Option<Account> {
        let done = self.work.as_ref()?.done.try_recv().ok()?;
        self.work = None;
        self.seen = None;
        match done {
            Ok((account, said)) => {
                self.told = said.into();
                if let Err(e) = account.keep(&self.root) {
                    self.told = format!("This counts until the game closes. {e}");
                }
                self.all.retain(|a| a.id() != account.id());
                self.all.push(account.clone());
                let saved = Account::load(&self.root).0;
                if saved.iter().any(|a| a.id() == account.id()) {
                    self.all = saved;
                }
                Some(account)
            }
            Err(Problem::Cancelled) => None,
            Err(e) => {
                self.told = e.to_string();
                None
            }
        }
    }
    /// Whether themes have to see the list again.
    pub fn news(&mut self, me: &str) -> bool {
        self.seen.replace(me.into()).is_none_or(|was| was != me)
    }
    /// What themes see. `me` is the name of whoever plays now, and `always` the one that
    /// the profile is set to.
    pub fn data(&self, me: &str, always: &str) -> Value {
        let one = |a: &Account| {
            let path = face(&self.root, a.id());
            // A new picture has another time, so that it is read again.
            let time = path.metadata().and_then(|m| m.modified()).ok();
            let time = time.and_then(|t| t.duration_since(UNIX_EPOCH).ok());
            let face = time.map(|t| format!("{}|{}", path.display(), t.as_millis()));
            Value::map([
                ("id", a.id().into()),
                ("name", a.name().into()),
                ("here", (a.name() == me).into()),
                ("face", face.unwrap_or_default().as_str().into()),
            ])
        };
        let adding = self.work.as_ref().is_some_and(|w| w.adding);
        Value::map([
            ("list", self.all.iter().map(one).collect()),
            ("waiting", adding.into()),
            ("busy", self.work.is_some().into()),
            ("told", self.told.as_str().into()),
            ("always", always.into()),
        ])
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use kestrel_account::{Body, Reply};
    use std::time::Duration;

    struct Nobody;
    impl Web for Nobody {
        fn send(&self, _: &'static str, _: Body) -> kestrel_account::Result<Reply> {
            Err(Problem::Offline("No connection.".into()))
        }
    }
    /// Made up, and with a session that a game takes for playing without an account.
    fn someone(name: &str, id: &str, until: u64) -> Account {
        serde_json::from_value(serde_json::json!({
            "name": name, "id": id.repeat(32), "session": "made up", "until": until, "refresh": "r",
        }))
        .unwrap()
    }
    fn wait(all: &mut Accounts) -> Option<Account> {
        for _ in 0..500 {
            if let Some(a) = all.next() {
                return Some(a);
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        None
    }

    #[test]
    fn switching_reaches_the_launcher() {
        let dir = tempfile::tempdir().unwrap();
        let far = 1 << 40;
        let two = [someone("Robin_1", "1", far), someone("WrenFilms", "2", 1)];
        Account::save(&two, Some(&two[0]), dir.path()).unwrap();
        std::fs::create_dir(dir.path().join("faces")).unwrap();
        for a in &two {
            std::fs::write(face(dir.path(), a.id()), "").unwrap();
        }
        let mut all = Accounts::open(dir.path());
        // An old session still plays alone when nobody can be reached.
        all.act("account_use", two[1].id(), Nobody);
        assert!(all.data("Robin_1", "").field("busy").truthy());
        assert_eq!(wait(&mut all).unwrap().name(), "WrenFilms");
        let data = all.data("WrenFilms", "");
        assert!(data.field("told").text().contains("Single player works"));
        let here = |i: usize| data.field("list").list()[i].field("here").truthy();
        assert_eq!((here(0), here(1)), (false, true));
        assert!(!data.field("busy").truthy());
        let (saved, used) = Account::load(dir.path());
        assert_eq!((saved.len(), used.as_deref()), (2, Some(two[1].id())));
        // Someone the launcher signed out meanwhile is gone from the list.
        Account::save(&two[..1], Some(&two[0]), dir.path()).unwrap();
        all.act("account_page", "", Nobody);
        assert_eq!(all.data("", "").field("list").list().len(), 1);
        all.act("account_use", two[1].id(), Nobody);
        assert!(all.work.is_none());
    }

    /// Two made-up accounts for the test game: `KESTREL_TRY=folder cargo test ... --ignored`.
    #[test]
    #[ignore = "writes made-up accounts for a test game"]
    fn made_up_accounts() {
        let root = PathBuf::from(std::env::var_os("KESTREL_TRY").unwrap());
        assert!(!root.join("accounts.bin").exists());
        let far = 1 << 40;
        let two = [someone("Robin_1", "1", far), someone("WrenFilms", "2", far)];
        Account::save(&two, Some(&two[0]), &root).unwrap();
    }
}
