//! Uses the shipped themes the way a person would, without a window.
use crate::{
    desk::{Ask, Desk},
    launch::Checked,
    themes,
};
use kestrel_interface::{
    Value,
    ui::{Grab, Press},
};
use std::{fs, path::Path};

struct Walk {
    desk: Desk,
    now: f64,
    size: [f32; 2],
}
impl Walk {
    fn new(root: &Path, theme: &str) -> Self {
        for (id, name) in [("fps", "FPS counter"), ("zoom", "Zoom")] {
            crate::library::plugin(root, "own", id, name);
        }
        let mut desk = Desk::open(root).unwrap();
        desk.use_theme(theme).unwrap();
        let mut walk = Self {
            desk,
            now: 0.,
            size: [1260., 790.],
        };
        walk.wait();
        walk
    }
    /// Let every animation finish.
    fn wait(&mut self) {
        for _ in 0..6 {
            self.now += 2.;
            self.desk.ui.update(self.now, self.size);
        }
        assert!(!self.desk.ui.moving(), "The interface never settles");
    }
    fn point(&mut self, name: &str) {
        let list = self.desk.ui.controls();
        let found = list.iter().find(|c| c.0 == name);
        let a = found
            .unwrap_or_else(|| {
                panic!(
                    "No {name:?} in {:?}",
                    list.iter().map(|c| &c.0).collect::<Vec<_>>()
                )
            })
            .2;
        self.desk
            .ui
            .pointer_moved(Some([a.x + a.w / 2., a.y + a.h / 2.]));
    }
    fn click(&mut self, name: &str) -> Vec<Ask> {
        self.point(name);
        assert_eq!(self.desk.ui.pointer_down(), Grab::None);
        self.desk.ui.pointer_up();
        self.done()
    }
    fn done(&mut self) -> Vec<Ask> {
        let asks = self.desk.work();
        self.wait();
        asks
    }
    fn sign_in(&mut self) -> Vec<Ask> {
        self.click("Settings");
        self.click("Sign in")
    }
    fn sees(&self, text: &str) -> bool {
        self.desk.ui.shown_text().iter().any(|t| t.contains(text))
    }
}

#[test]
fn the_default_theme_works_with_a_pointer() {
    let dir = tempfile::tempdir().unwrap();
    let mut w = Walk::new(dir.path(), "kestrel");
    assert!(w.sees("Play") && w.sees("Minecraft 1.8.9"));
    w.desk.add_build(&std::env::current_exe().unwrap());
    w.wait();
    assert!(w.sees("Play"));

    w.click("Plugins");
    assert!(w.sees("For the Default profile") && w.sees("No plugins on"));
    w.click("FPS counter, off");
    assert_eq!(w.desk.library.active_plugins(), ["fps"]);
    assert!(!w.sees("No plugins on"));
    w.click("Options for Zoom");
    w.click("Key, C");
    assert!(w.sees("Press a key") && w.desk.listening());
    w.desk.heard(-96);
    w.wait();
    w.click("Shade, #ff4d4d");
    w.click("Shade, #ff4d4d, type a code");
    w.desk.ui.press(Press::SelectAll);
    w.desk.ui.insert("4DC3FF");
    w.desk.ui.press(Press::Enter);
    w.done();
    assert!(w.sees("Button 5") && w.sees("#4dc3ff"));
    w.click("Reset Zoom");
    assert!(w.sees("#ffffff") && !w.sees("Button 5"));
    w.click("Back to plugins");
    assert_eq!(w.click("Add a plugin"), [Ask::PickPlugin]);

    w.click("Hide sidebar");
    assert!(w.desk.ui.controls().iter().all(|c| c.0 != "Home"));
    w.click("Show sidebar");
    w.click("Settings");
    w.click("Light");
    assert!(w.desk.library.look.light);
    w.click("Home");
    assert_eq!(w.click("Minimize"), [Ask::Minimize]);
    assert_eq!(w.click("Close"), [Ask::Close]);

    // The empty part of the title bar moves the window.
    w.desk.ui.pointer_moved(Some([500., 12.]));
    assert_eq!(w.desk.ui.pointer_down(), Grab::Window);
}

#[test]
fn signing_in_can_be_started_stopped_and_undone() {
    use kestrel_account::Problem;
    for (theme, page, start, stop) in [
        ("kestrel", "Settings", "Sign in", "Cancel signing in"),
        (
            "classic",
            "Options",
            "Sign in with Microsoft",
            "Cancel signing in",
        ),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let mut w = Walk::new(dir.path(), theme);
        w.click(page);
        let [Ask::SignIn(first)] = &w.click(start)[..] else {
            panic!("The browser doesn't open")
        };
        w.click(stop);
        assert!(first.0.load(std::sync::atomic::Ordering::Relaxed));
        let [Ask::SignIn(second)] = &w.click(start)[..] else {
            panic!("The browser doesn't open again")
        };
        // The stopped attempt ends late and changes nothing.
        assert!(!w.desk.signed(first, Err(Problem::Other("Late.".into()))));
        assert!(!w.sees("Late."));
        assert!(
            w.desk
                .signed(second, Err(Problem::Other("Not approved.".into())))
        );
        w.wait();
        assert!(w.sees("Not approved.") && w.sees(start));
    }
}

#[test]
fn plugins_come_from_a_source_you_add() {
    let dir = tempfile::tempdir().unwrap();
    let place = crate::sources::sample(&dir.path().join("online"), "1.0.0", r#""player""#);
    let mut w = Walk::new(dir.path(), "kestrel");
    let fetch = |w: &mut Walk, asks: Vec<Ask>| {
        let [Ask::Fetch(job)] = &asks[..] else {
            panic!("{asks:?}")
        };
        let done = job.clone().run();
        w.desk.fetched(done);
        w.wait();
    };
    w.click("Sources");
    assert!(w.sees("No sources yet"));
    w.click("Add a source");
    w.desk.ui.insert("nonsense");
    w.click("Add");
    assert!(w.sees("Enter an address"));
    w.click("Add a source");
    w.desk.ui.insert(&place);
    let asks = w.click("Add");
    fetch(&mut w, asks);
    assert!(w.sees("Test source") && w.sees("1 plugin"));
    w.click("Open Test source");
    assert!(w.sees("Version 1.0.0 by Robin") && w.sees("your position"));
    let asks = w.click("Download Glow");
    fetch(&mut w, asks);
    assert!(w.sees("Glow is added"));
    w.click("Glow, off");
    assert_eq!(w.desk.library.active_plugins(), ["glow"]);
    w.click("Back to sources");
    w.click("Open Test source");
    w.click("Remove Test source");
    assert!(w.sees("No sources yet"));
    w.click("Plugins");
    assert!(w.sees("Glow"));
}

#[test]
fn the_default_theme_works_with_a_keyboard() {
    let dir = tempfile::tempdir().unwrap();
    let mut w = Walk::new(dir.path(), "kestrel");
    w.click("Add a server");
    assert_eq!(w.desk.ui.focused().as_deref(), Some("Name"));
    w.desk.ui.insert("Summit");
    w.desk.ui.press(Press::Tab { back: false });
    w.desk.ui.insert("summit.example");
    w.wait();
    w.desk.ui.press(Press::Enter);
    w.done();
    assert!(w.sees("summit.example"));
    assert_eq!(w.desk.library.saved.servers.len(), 1);

    assert!(w.desk.ui.shortcut("ctrl+k"));
    w.wait();
    w.desk.ui.insert("plug");
    w.wait();
    w.desk.ui.press(Press::Enter);
    w.done();
    assert!(w.sees("For the Default profile"));
    assert!(!w.desk.ui.typing(), "Search should close");

    // Tab stays inside an open dialog, and Escape closes it.
    w.desk.ui.shortcut("ctrl+k");
    w.wait();
    for _ in 0..12 {
        w.desk.ui.press(Press::Tab { back: false });
        let at = w.desk.ui.focused().unwrap();
        assert!(!["Minimize", "FPS counter, off"].contains(&&*at), "{at}");
        w.wait();
    }
    w.desk.ui.shortcut("escape");
    w.wait();
    w.desk.ui.shortcut("escape");
    w.wait();
    assert!(w.sees("Play"));
}

#[test]
fn text_fields_edit_whole_characters() {
    let dir = tempfile::tempdir().unwrap();
    let mut w = Walk::new(dir.path(), "kestrel");
    w.desk.ui.shortcut("ctrl+k");
    w.wait();
    let text = |w: &Walk| w.desk.ui.state("query").text().to_string();
    w.desk.ui.insert("aé日");
    w.desk.ui.press(Press::Left { select: false });
    w.desk.ui.press(Press::Backspace);
    assert_eq!(text(&w), "a日");
    w.desk.ui.press(Press::End { select: false });
    w.desk.ui.press(Press::Home { select: true });
    assert_eq!(w.desk.ui.selected_text().as_deref(), Some("a日"));
    w.desk.ui.insert("new\nline");
    assert_eq!(text(&w), "newline");
}

#[test]
fn every_page_fits_at_each_size() {
    let dir = tempfile::tempdir().unwrap();
    let mut w = Walk::new(dir.path(), "kestrel");
    for size in [[1920., 1080.], [1260., 790.], [720., 480.]] {
        w.size = size;
        for page in ["home", "plugins", "sources", "settings"] {
            w.desk.ui.set_state("page", Value::from(page));
            w.wait();
            for (name, _, a) in w.desk.ui.controls() {
                assert!(
                    a.w > 0. && a.x >= -1. && a.x + a.w <= size[0] + 1.,
                    "{name} at {size:?}: {a:?}"
                );
            }
        }
    }
}

#[test]
fn a_different_theme_runs_the_same_launcher() {
    let dir = tempfile::tempdir().unwrap();
    let mut w = Walk::new(dir.path(), "classic");
    assert!(w.sees("Welcome back, Player") && !w.sees("Settings"));
    w.click("Plugins");
    w.click("Zoom, off");
    assert_eq!(w.desk.library.active_plugins(), ["zoom"]);
    w.click("Builds");
    assert_eq!(w.click("Add a build"), [Ask::PickBuild]);
    w.click("Options");
    assert_eq!(w.click("Kestrel"), [Ask::NewTheme]);
    assert_eq!(w.desk.library.look.theme, "kestrel");
    w.click("Hide sidebar");
    // Saved states belong to their own theme and survive a restart.
    let again = Desk::open(dir.path()).unwrap();
    assert_eq!(again.ui.state("folded"), Value::Bool(true));
}

#[test]
fn broken_themes_never_lock_anyone_out() {
    let dir = tempfile::tempdir().unwrap();
    let mut w = Walk::new(dir.path(), "classic");
    let id = themes::copy(dir.path(), "classic").unwrap();
    w.desk.use_theme(&id).unwrap();
    let file = themes::location(dir.path(), &id).unwrap().join("theme.kui");
    let good = fs::read_to_string(&file).unwrap();
    // While editing, the last working version stays with the exact problem.
    fs::write(&file, good.replace("fill: #2c2c2c", "fil: #2c2c2c")).unwrap();
    w.desk.reload();
    w.wait();
    assert!(w.sees("Welcome back"));
    assert!(
        w.desk.notice.contains("no property called fil"),
        "{}",
        w.desk.notice
    );
    assert!(w.desk.notice.contains("Line "));
    // On the next start the default theme takes over but the choice is kept.
    let again = Desk::open(dir.path()).unwrap();
    assert_eq!(
        (&*again.theme, &*again.library.look.theme),
        ("kestrel", &*id)
    );
    fs::write(&file, good.replace("Welcome back", "Hello")).unwrap();
    w.desk.reload();
    w.wait();
    assert!(w.sees("Hello, Player") && w.desk.notice.is_empty());
}

#[test]
fn runaway_themes_are_stopped() {
    let dir = tempfile::tempdir().unwrap();
    let folder = themes::open_folder(dir.path()).unwrap().join("loop");
    fs::create_dir(&folder).unwrap();
    let head = "theme { api: 1 name: \"Loop\" }";
    fs::write(
        folder.join("theme.kui"),
        format!("{head} part A() {{ box {{ A() A() }} }} screen launcher {{ A() }}"),
    )
    .unwrap();
    let mut desk = Desk::open(dir.path()).unwrap();
    desk.use_theme("my/loop").unwrap();
    desk.ui.update(1., [800., 600.]);
    desk.work();
    assert!(desk.notice.contains("too many") || desk.notice.contains("uses itself"));
    let deep = format!(
        "{head} let a = {}1{} screen launcher {{ }}",
        "(".repeat(5000),
        ")".repeat(5000)
    );
    fs::write(folder.join("theme.kui"), deep).unwrap();
    assert!(
        desk.use_theme("my/loop")
            .unwrap_err()
            .contains("too deeply")
    );
}

#[test]
fn one_program_can_be_several_builds() {
    let dir = tempfile::tempdir().unwrap();
    let mut desk = Desk::open(dir.path()).unwrap();
    let exe = std::env::current_exe().unwrap();
    let lib = &mut desk.library;
    lib.set_build("Survival", &exe, "--seed 1", true).unwrap();
    lib.set_build("Village", &exe, "--seed 2", false).unwrap();
    lib.set_build("Survival", &exe, "--seed 3", true).unwrap();
    assert!(lib.set_build("Bad", &exe, "\"open", false).is_err());
    assert_eq!(lib.saved.builds.len(), 3);
    let first = lib.saved.builds.iter().find(|b| b.name == "Survival");
    let first = first.unwrap().id as f64;
    lib.apply("build_use", &[first.into()]).unwrap();
    assert_eq!(lib.build().unwrap().options, "--seed 3");

    let mut w = Walk::new(dir.path(), "kestrel");
    w.click("Settings");
    w.click("Open a terminal, on");
    assert!(!w.desk.library.build().unwrap().terminal);
    w.click("Use Village");
    assert_eq!(w.desk.library.build().unwrap().name, "Village");
}

#[test]
fn a_switch_picks_the_java_or_rust_client() {
    let dir = tempfile::tempdir().unwrap();
    let mut w = Walk::new(dir.path(), "kestrel");
    let name = |w: &Walk| w.desk.library.build().map(|b| b.name.clone());
    // Without a Rust build, Play turns into a way to add one.
    w.click("Use the Rust client");
    assert_eq!((w.desk.library.client(), name(&w)), ("rust", None));
    assert_eq!(w.click("Add a game build"), [Ask::PickBuild]);
    let again = Desk::open(dir.path()).unwrap();
    assert_eq!(again.library.client(), "rust");

    let exe = std::env::current_exe().unwrap();
    let lib = &mut w.desk.library;
    lib.set_build("Survival", &exe, "", false).unwrap();
    lib.set_build("Village", &exe, "", false).unwrap();
    let village = lib.saved.builds.last().unwrap().id as f64;
    lib.apply("build_use", &[village.into()]).unwrap();
    w.desk.reload();
    w.wait();
    w.click("Use the Java client");
    assert!(w.sees("Minecraft 1.8.9"));
    // The choice of Rust build survives a trip to Java and a restart.
    let mut w = Walk::new(dir.path(), "classic");
    assert_eq!(w.desk.library.client(), "java");
    w.click("Use Rust");
    assert_eq!(name(&w).as_deref(), Some("Village"));
    let lib = &mut w.desk.library;
    lib.apply("build_remove", &[village.into()]).unwrap();
    assert_eq!(name(&w).as_deref(), Some("Survival"));
    let lib = &mut w.desk.library;
    assert!(lib.apply("client_use", &["other".into()]).is_err());
}

#[test]
fn the_original_game_comes_with_every_launcher() {
    let dir = tempfile::tempdir().unwrap();
    let mut w = Walk::new(dir.path(), "kestrel");
    let id = w.desk.library.build().unwrap().id as f64;
    let removed = w.desk.library.apply("build_remove", &[id.into()]);
    assert!(removed.is_err());
    let again = Desk::open(dir.path()).unwrap();
    assert_eq!(again.library.saved.builds.len(), 1);

    if !crate::launch::GUESTS {
        assert!(matches!(&w.click("Sign in to play")[..], [Ask::SignIn(_)]));
        assert!(w.sees("Waiting for your browser"));
        w.click("Waiting for your browser");
        assert!(w.sees("Sign in to play"));
        return;
    }
    let asks = w.click("Play");
    assert_eq!(asks, [Ask::Get(dir.path().join("minecraft"), None)]);
    w.desk.progress(43);
    w.wait();
    assert!(w.sees("Getting ready, 43%"));
    let failed = Err("Mojang could not be reached.".into());
    assert!(!w.desk.got(Checked::Same, failed));
    w.wait();
    assert!(w.sees("Play") && !w.sees("Getting ready"));
    assert!(w.sees("Mojang could not be reached."));
}

/// Someone whose session ended long ago.
fn robin() -> kestrel_account::Account {
    serde_json::from_value(serde_json::json!({
        "name": "Robin_1", "id": "0".repeat(32), "session": "s", "until": 1, "refresh": "r",
    }))
    .unwrap()
}

#[test]
fn a_signed_in_player_plays_until_the_sign_in_ends() {
    let dir = tempfile::tempdir().unwrap();
    let mut w = Walk::new(dir.path(), "kestrel");
    let [Ask::SignIn(stop)] = &w.sign_in()[..] else {
        panic!("The browser doesn't open")
    };
    assert!(w.desk.signed(stop, Ok(robin())));
    w.wait();
    assert!(w.sees("signed in as Robin_1") && w.sees("Sign out"));
    assert!(!w.sees("Player name"));
    w.click("Home");
    let folder = dir.path().join("minecraft");
    let play = [Ask::Get(folder, Some(robin()))];
    let stopped = || Err("No files.".to_string());

    assert_eq!(w.click("Play"), play);
    assert!(!w.desk.got(Checked::Renewed(robin()), stopped()));
    w.wait();
    assert!(w.desk.library.account.is_some());
    // The next start still knows the player, where that can be kept safely.
    let again = Desk::open(dir.path()).unwrap();
    assert_eq!(again.library.account.is_some(), cfg!(windows));

    assert_eq!(w.click("Play"), play);
    let ended = Checked::Ended("Sign in again to play.".into());
    assert!(!w.desk.got(ended, stopped()));
    w.wait();
    assert!(w.sees("Sign in again to play.") && w.desk.library.account.is_none());
    let again = Desk::open(dir.path()).unwrap();
    assert!(again.library.account.is_none());
}

#[test]
fn a_theme_can_be_edited_on_screen() {
    let dir = tempfile::tempdir().unwrap();
    let mut w = Walk::new(dir.path(), "kestrel");
    w.click("Settings");
    w.desk.ui.pointer_moved(Some([800., 500.]));
    w.desk.ui.wheel(0., 5000.);
    w.wait();
    assert_eq!(w.click("Edit this theme"), [Ask::NewTheme]);
    // The theme that ships with Kestrel stays as it is.
    assert_eq!(w.desk.theme, "my/kestrel copy");
    let file = dir.path().join("themes/kestrel copy/theme.kui");
    let before = fs::read_to_string(&file).unwrap();

    let mut now = 1000.;
    let mut frame = |desk: &mut Desk| {
        now += 1.;
        let editor = desk.editor.as_mut().unwrap();
        editor.update(&mut desk.ui, now, [1260., 790.], [1260., 790.], 1.);
    };
    frame(&mut w.desk);
    frame(&mut w.desk);
    let Desk { editor, ui, .. } = &mut w.desk;
    let editor = editor.as_mut().unwrap();
    editor.pointer_moved(ui, Some([480., 300.]));
    editor.pointer_down(ui, Default::default());
    editor.pointer_up(ui);
    frame(&mut w.desk);
    let Desk { editor, ui, .. } = &mut w.desk;
    let editor = editor.as_mut().unwrap();
    editor.key(ui, "delete", Default::default(), false);
    frame(&mut w.desk);
    w.desk.work();
    let after = fs::read_to_string(&file).unwrap();
    assert!(after.len() < before.len(), "Deleting is saved");

    // The file watcher reports our own save, which must not end the editing.
    w.desk.reload();
    assert!(w.desk.editor.is_some());
    // Someone else's change shows up while editing.
    fs::write(&file, &before).unwrap();
    w.desk.reload();
    assert_eq!(w.desk.editor.as_ref().unwrap().text(), before);

    w.desk.close_editor();
    w.wait();
    assert!(w.desk.editor.is_none() && w.sees("Kestrel"));
}

#[test]
fn careless_editing_never_breaks_a_theme() {
    for theme in ["kestrel", "classic"] {
        let dir = tempfile::tempdir().unwrap();
        let mut w = Walk::new(dir.path(), theme);
        w.desk.edit().unwrap();
        let mut now = 1000.;
        let mut seed = 7_u32;
        let mut any = |to: f32| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 8) as f32 / 16_777_216. * to
        };
        for step in 0..150 {
            now += 0.5;
            let Desk { editor, ui, .. } = &mut w.desk;
            let editor = editor.as_mut().unwrap();
            editor.update(ui, now, [1260., 790.], [1260., 790.], 1.);
            // Stay off the header, which has the button that ends editing.
            let mut at = || Some([any(1260.), 60. + any(730.)]);
            let (from, to) = (at(), at());
            editor.pointer_moved(ui, from);
            editor.pointer_down(ui, Default::default());
            if step % 3 != 0 {
                editor.pointer_moved(ui, to);
                editor.update(ui, now + 0.1, [1260., 790.], [1260., 790.], 1.);
            }
            editor.pointer_up(ui);
            let keys = ["enter", "arrowdown", "escape", "tab", "r", "delete", "v"];
            editor.key(ui, keys[step % keys.len()], Default::default(), false);
            w.desk.work();
        }
        w.desk.close_editor();
        let id = w.desk.theme.clone();
        themes::load(dir.path(), &id).unwrap();
        assert_eq!(w.desk.notice, "");
    }
}

#[test]
fn a_profile_brings_its_theme_and_a_crash_is_told_later() {
    let dir = tempfile::tempdir().unwrap();
    let mut desk = Desk::open(dir.path()).unwrap();
    let act = |desk: &mut Desk, name: &str, args: &[Value]| {
        let command = kestrel_interface::Command {
            name: name.into(),
            args: args.into(),
        };
        let mut asks = Vec::new();
        desk.act(&command, &mut asks).unwrap();
        asks
    };
    act(&mut desk, "profile_add", &["Old".into()]);
    desk.use_theme("classic").unwrap();
    let first = desk.library.data()["profiles"].list()[0].field("id");
    assert_eq!(act(&mut desk, "profile_use", &[first]), [Ask::NewTheme]);
    assert_eq!(desk.theme, "kestrel");
    act(&mut desk, "profile_step", &[1.0.into()]);
    assert_eq!(desk.theme, "classic");
    // A game crashed while no launcher was open.
    crate::last::Last::begin(dir.path(), desk.library.profile().0, 1, false).unwrap();
    fs::write(dir.path().join("game.lock"), "open").unwrap();
    let mut desk = Desk::open(dir.path()).unwrap();
    let crash = desk.ui.lookup_data("crash");
    assert_eq!(&*crash.field("profile").text(), "Old");
    assert!(desk.notice.contains("closed unexpectedly"));
    act(&mut desk, "crash_clear", &[]);
    assert!(Desk::open(dir.path()).unwrap().notice.is_empty());
}
