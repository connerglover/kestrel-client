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

mod bring;
mod tools;

struct Walk {
    desk: Desk,
    now: f64,
    size: [f32; 2],
}
impl Walk {
    fn new(root: &Path, theme: &str) -> Self {
        let mut walk = Self::first(root, theme);
        // Most tests are about what comes after the first setup.
        walk.desk.library.saved.setup = false;
        walk.desk.library.save().unwrap();
        walk.desk.refresh();
        walk.wait();
        walk
    }
    /// Kestrel as it is on a computer that never had it.
    fn first(root: &Path, theme: &str) -> Self {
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
    /// Where a control is, after scrolling to it when it is out of sight.
    fn point(&mut self, name: &str) {
        let mut left = 2;
        loop {
            let list = self.desk.ui.controls();
            let Some(found) = list.iter().find(|c| c.0 == name) else {
                panic!("No {name:?} in {:?}", self.controls())
            };
            let a = found.2;
            let [x, y] = [a.x + a.w / 2., a.y + a.h / 2.];
            let [width, height] = self.size;
            if left == 0 || (40. ..height - 20.).contains(&y) {
                self.desk.ui.pointer_moved(Some([x, y]));
                return;
            }
            left -= 1;
            let middle = [width * 0.6, height / 2.];
            self.desk.ui.pointer_moved(Some(middle));
            self.desk.ui.wheel(0., y - middle[1]);
            self.wait();
        }
    }
    fn controls(&self) -> Vec<String> {
        let list = self.desk.ui.controls();
        list.into_iter().map(|c| c.0).collect()
    }
    fn has(&self, name: &str) -> bool {
        self.controls().iter().any(|c| c == name)
    }
    /// Replace what the focused field says.
    fn write(&mut self, text: &str) {
        self.desk.ui.press(Press::SelectAll);
        self.desk.ui.insert(text);
        self.wait();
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
    /// Let the work beside the window finish.
    fn look(&mut self, asks: Vec<Ask>) {
        let [Ask::Do(work)] = &asks[..] else {
            panic!("{asks:?}")
        };
        self.desk.worked(work.clone().run(&mut |_| {}));
        self.desk.refresh();
        self.wait();
    }
    fn sign_in(&mut self) -> Vec<Ask> {
        self.click("Sign in");
        self.click("Sign in with Microsoft")
    }
    fn sees(&self, text: &str) -> bool {
        self.desk.ui.shown_text().iter().any(|t| t.contains(text))
    }
}

#[test]
fn the_start_screen_gives_way_to_the_window() {
    let dir = tempfile::tempdir().unwrap();
    let mut w = Walk::new(dir.path(), "kestrel");
    w.desk.begin();
    w.desk.fly([840, 520], 1.);
    w.wait();
    assert!(w.desk.starts() && !w.has("Plugins"));
    let since = std::time::Instant::now();
    w.desk.hurry();
    while w.desk.starts() {
        std::thread::sleep(std::time::Duration::from_millis(50));
        w.desk.fly([840, 520], 1.);
        assert!(
            since.elapsed().as_secs() < 20,
            "The start screen never ends"
        );
    }
    w.wait();
    w.click("Plugins");
    assert!(w.has("Profile, Default"));
}

#[test]
fn the_default_theme_works_with_a_pointer() {
    let dir = tempfile::tempdir().unwrap();
    let mut w = Walk::new(dir.path(), "kestrel");
    assert!(w.sees("play") && w.sees("Minecraft 1.8.9"));
    w.desk.add_build(&std::env::current_exe().unwrap());
    w.wait();
    assert!(w.sees("play"));

    w.click("Plugins");
    assert!(w.has("Profile, Default"));
    w.click("FPS counter, off");
    assert_eq!(w.desk.library.active_plugins(), ["fps"]);
    w.click("Open Zoom");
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
    w.click("Shade, mix a color");
    w.click("Shade, brightness");
    assert!(w.has("Shade, mix a color, open") && w.sees("#276280"));
    w.click("Reset Zoom");
    assert!(w.sees("#ffffff") && !w.sees("Button 5"));
    w.click("Get more");
    assert_eq!(w.click("Choose a file"), [Ask::PickPlugin]);

    w.click("Settings");
    w.click("Home");
    assert_eq!(w.click("Minimize"), [Ask::Minimize]);
    assert_eq!(w.click("Close"), [Ask::Close]);

    // The empty part of the title bar moves the window.
    w.desk.ui.pointer_moved(Some([700., 12.]));
    assert_eq!(w.desk.ui.pointer_down(), Grab::Window);
}

#[test]
fn signing_in_can_be_started_stopped_and_undone() {
    use kestrel_account::Problem;
    for (theme, page, start, stop) in [
        (
            "kestrel",
            &["Sign in"][..],
            "Sign in with Microsoft",
            "Cancel signing in",
        ),
        (
            "classic",
            &["Options"],
            "Sign in with Microsoft",
            "Cancel signing in",
        ),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let mut w = Walk::new(dir.path(), theme);
        for name in page {
            w.click(name);
        }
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
    w.click("Plugins");
    w.click("Get more");
    assert!(w.sees("No sources yet"));
    w.click("Add a source");
    w.desk.ui.insert("nonsense");
    w.wait();
    w.click("Add");
    assert!(w.sees("Enter an address"));
    w.click("Add a source");
    w.desk.ui.insert(&place);
    w.wait();
    let asks = w.click("Add");
    fetch(&mut w, asks);
    assert!(w.sees("Test source") && w.sees("Made for a test"));
    w.click("Add Glow");
    assert!(w.sees("Version 1.0.0 by Robin") && w.sees("Your position"));
    let asks = w.click("Add it");
    fetch(&mut w, asks);
    assert!(w.sees("Glow is added"));
    w.click("Yours");
    w.click("Glow, off");
    assert_eq!(w.desk.library.active_plugins(), ["glow"]);
    w.click("Get more");
    assert!(!w.has("Add Glow"), "It is here already");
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
    let asks = w.done();
    w.look(asks);
    assert!(w.sees("Summit") && w.sees("Server, not played yet"));
    assert_eq!(w.desk.library.saved.servers.len(), 1);

    assert!(w.desk.ui.shortcut("ctrl+k"));
    w.wait();
    w.desk.ui.insert("plug");
    w.wait();
    w.desk.ui.press(Press::Enter);
    w.done();
    assert!(w.has("Profile, Default"));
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
    assert!(w.sees("play"));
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
        for (page, tab) in [
            ("home", ""),
            ("plugins", ""),
            ("files", ""),
            ("settings", "General"),
            ("settings", "Accounts"),
            ("profiles", ""),
            ("settings", "Theme"),
            ("settings", "Updates"),
            ("settings", "Privacy"),
            ("settings", "About Kestrel"),
        ] {
            w.desk.ui.set_state("page", Value::from(page));
            w.desk.ui.set_state("tab", Value::from(tab));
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
fn a_new_version_comes_only_when_asked() {
    use crate::update::tests::{installed, shelf};
    let [dir, home, offers] = [(); 3].map(|()| tempfile::tempdir().unwrap());
    installed(home.path());
    let mut w = Walk::new(dir.path(), "kestrel");
    w.click("Settings");
    w.click("Updates settings");
    assert!(w.sees("built without a place for updates") && !w.has("Look for updates"));
    w.desk.updates.place = Some(shelf(offers.path(), "9.0.0"));
    w.desk.updates.home = home.path().into();
    w.desk.refresh();
    w.wait();
    let asks = w.click("Look for updates");
    w.look(asks);
    assert!(w.sees("Version 9.0.0") && w.sees("Faster chunks"));
    w.click("Skip this version");
    assert!(w.sees("Skipped"));
    let asks = w.click("Get it");
    w.look(asks);
    assert_eq!(w.click("Restart to use it"), [Ask::HandOver]);
    assert!(w.has("Change to version 0.1.0-dev.1"));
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
    let again = Desk::open(dir.path()).unwrap();
    assert_eq!(again.theme, "kestrel");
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
    w.click("Game settings");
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
    // The menu beside Play picks the Rust one for a single game.
    let guests = crate::launch::GUESTS;
    if guests {
        w.click("Other ways to start");
        assert_eq!(w.click("Start with the Rust client"), []);
        assert!(w.sees("Add a game build first."));
        assert_eq!(w.desk.library.client(), "java");
    }

    let exe = std::env::current_exe().unwrap();
    let lib = &mut w.desk.library;
    lib.set_build("Survival", &exe, "", false).unwrap();
    lib.set_build("Village", &exe, "", false).unwrap();
    let village = lib.saved.builds.last().unwrap().id as f64;
    lib.apply("build_use", &[village.into()]).unwrap();
    w.desk.reload();
    w.wait();
    assert!(w.sees("Village"));
    w.desk
        .library
        .apply("client_use", &["java".into()])
        .unwrap();
    w.desk.library.save().unwrap();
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
    assert_eq!(asks, [Ask::Get(dir.path().join("minecraft"), None, None)]);
    w.desk.progress(43, [true, false]);
    w.wait();
    assert!(w.sees("Step 2 of 6") && w.sees("43%"));
    w.click("Home");
    assert!(w.sees("Getting ready, 43%"));
    let failed = Err("Mojang could not be reached.".into());
    assert!(!w.desk.got(Checked::Same, failed));
    w.wait();
    assert!(w.sees("play") && !w.sees("Getting ready"));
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
    w.desk.ui.shortcut("escape");
    w.wait();
    assert!(w.sees("Robin_1") && !w.sees("Sign out"));
    let folder = dir.path().join("minecraft");
    let play = [Ask::Get(folder, Some(robin()), None)];
    let stopped = || Err("No files.".to_string());

    assert_eq!(w.click("Play"), play);
    assert!(!w.desk.got(Checked::Renewed(robin()), stopped()));
    w.wait();
    assert!(w.desk.library.account().is_some());
    // The next start still knows the player, where that can be kept safely.
    let again = Desk::open(dir.path()).unwrap();
    let kept = cfg!(any(windows, target_os = "macos"));
    assert_eq!(again.library.account().is_some(), kept);

    assert_eq!(w.click("Play"), play);
    let ended = Checked::Ended("Sign in again to play.".into());
    assert!(!w.desk.got(ended, stopped()));
    w.wait();
    assert!(w.sees("Sign in again to play.") && w.desk.library.account().is_none());
    let again = Desk::open(dir.path()).unwrap();
    assert!(again.library.account().is_none());
}

#[test]
fn a_theme_can_be_edited_on_screen() {
    let dir = tempfile::tempdir().unwrap();
    let mut w = Walk::new(dir.path(), "kestrel");
    w.click("Settings");
    w.click("Theme settings");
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
    act(&mut desk, "crash_clear", &[]);
    let desk = Desk::open(dir.path()).unwrap();
    assert!(!desk.ui.lookup_data("crash").truthy());
}

/// The names of all profiles, and a star at the one in use.
fn profiles(w: &Walk) -> Vec<String> {
    let data = w.desk.library.data();
    let here = data["profile"].field("id");
    let name = |p: &Value| {
        let star = if p.field("id") == here { "*" } else { "" };
        format!("{}{star}", p.field("name").text())
    };
    data["profiles"].list().iter().map(name).collect()
}
fn backups(w: &Walk) -> Vec<String> {
    let data = w.desk.library.data();
    let why = |b: &Value| b.field("why").text().to_string();
    data["backups"].list().iter().map(why).collect()
}

#[test]
fn profiles_are_made_renamed_and_duplicated_on_screen() {
    let dir = tempfile::tempdir().unwrap();
    let mut w = Walk::new(dir.path(), "kestrel");
    w.click("Profiles");
    w.click("New profile");
    // Without a name, or with one that is taken, nothing happens.
    assert!(!w.has("Create"));
    w.write("dEfault");
    assert!(w.sees("Another profile already has this name."));
    assert!(!w.has("Create"));
    w.desk.ui.press(Press::Enter);
    w.done();
    assert_eq!(profiles(&w), ["Default*"]);
    w.write("Bed Wars");
    assert!(!w.sees("Another profile"));
    w.click("Create");
    assert_eq!(profiles(&w), ["Default", "Bed Wars*"]);
    assert!(w.sees("In use") && !w.has("Use this profile"));

    // Part of another name is not the same name.
    w.click("Rename");
    w.write("Bed");
    assert!(!w.sees("Another profile"));
    w.click("Rename it");
    w.click("Duplicate");
    assert_eq!(w.desk.ui.state("new_name"), Value::from("Bed 2"));
    w.click("Duplicate it");
    assert_eq!(profiles(&w), ["Default", "Bed", "Bed 2*"]);

    // Another profile can be looked at without using it.
    w.click("Profiles");
    w.click("Open Default");
    assert!(w.has("Use this profile"));
    w.click("Rename");
    w.write("Main");
    w.desk.ui.press(Press::Enter);
    w.done();
    assert_eq!(profiles(&w), ["Main", "Bed", "Bed 2*"]);
    w.click("Use this profile");
    assert_eq!(profiles(&w), ["Main*", "Bed", "Bed 2"]);
    assert!(!w.has("Use this profile"));
}

#[test]
fn backups_are_restored_and_deleted_on_screen() {
    let dir = tempfile::tempdir().unwrap();
    let mut w = Walk::new(dir.path(), "kestrel");
    w.click("Profiles");
    w.click("Open Default");
    w.click("Backups, closed");
    assert!(w.sees("None yet. A backup keeps"));
    w.click("Back up now");
    assert_eq!(backups(&w), ["made"]);
    let row = |w: &Walk, start: &str| {
        let list = w.controls();
        let found = list.iter().find(|c| c.starts_with(start));
        found.unwrap_or_else(|| panic!("{list:?}")).clone()
    };
    w.click("Plugins");
    w.click("FPS counter, off");
    w.click("Profiles");
    w.click("Open Default");

    // Look first, then change your mind.
    let restore = row(&w, "Restore Default, ");
    w.click(&restore);
    assert!(w.sees("These parts are different now") && w.sees("Plugins"));
    w.click("Cancel");
    assert_eq!(w.desk.library.active_plugins(), ["fps"]);
    w.click(&restore);
    w.click("In a new profile");
    w.click("Restore it");
    assert_eq!(profiles(&w).len(), 2);
    assert!(w.desk.library.active_plugins().is_empty());
    w.click("Use Default now");
    w.click("Open Default");
    assert_eq!(w.desk.library.active_plugins(), ["fps"]);
    let restore = row(&w, "Restore Default, ");
    w.click(&restore);
    w.click("Restore it");
    assert!(w.desk.library.active_plugins().is_empty());
    // How it was before is kept too.
    assert_eq!(backups(&w), ["restore", "made"]);

    // A backup that changed on disk is refused.
    let made = fs::read_dir(dir.path().join("backups")).unwrap().flatten();
    for file in made.map(|f| f.path().join("profile.json")) {
        fs::write(file, "{}").unwrap();
    }
    let restore = row(&w, "Restore Default, ");
    w.click(&restore);
    assert!(w.sees("This backup can't be used"));
    assert!(matches!(&w.click("Show the file")[..], [Ask::Open(_)]));
    w.click("OK");
    for left in [1, 0] {
        let delete = row(&w, "Delete the backup of Default, ");
        w.click(&delete);
        w.click("Delete it");
        assert_eq!(backups(&w).len(), left);
    }
    assert!(w.sees("None yet. A backup keeps"));
}

#[test]
fn a_deleted_profile_comes_back_on_screen() {
    let dir = tempfile::tempdir().unwrap();
    let mut w = Walk::new(dir.path(), "kestrel");
    w.click("Profiles");
    w.click("Open Default");
    assert!(!w.has("Delete this profile"), "The last one can't go");
    let make = |w: &mut Walk, name: &str| {
        w.click("Profiles");
        w.click("Open Default");
        w.click("Duplicate");
        w.write(name);
        w.click("Duplicate it");
    };
    make(&mut w, "Practice");
    w.click("Delete this profile");
    w.click("Cancel");
    assert_eq!(profiles(&w), ["Default", "Practice*"]);
    w.click("Delete this profile");
    w.click("Delete it");
    assert_eq!(profiles(&w), ["Default*"]);
    w.click("All backups, closed");
    assert!(w.sees("Practice, deleted"));
    let back = w.controls();
    let back = back.iter().find(|c| c.starts_with("Bring back Practice"));
    w.click(back.unwrap());
    assert_eq!(profiles(&w), ["Default", "Practice*"]);

    let kept = backups(&w).len();
    w.click("Profiles");
    w.click("Open Practice");
    w.click("Delete this profile");
    w.click("Keep a last backup, on");
    w.click("Delete it");
    assert_eq!((profiles(&w).len(), backups(&w).len()), (1, kept));
}

#[test]
fn parts_of_a_profile_are_copied_and_reset_on_screen() {
    let dir = tempfile::tempdir().unwrap();
    let mut w = Walk::new(dir.path(), "kestrel");
    let own = w.desk.library.own_folder();
    fs::write(own.join("hud.kui"), "// Mine").unwrap();
    w.desk
        .library
        .apply("profile_new", &["Other".into()])
        .unwrap();
    w.desk.reload();
    w.wait();
    w.click("Profiles");
    w.click("Open Other");
    assert!(!w.has("Go back to Kestrel's HUD"));
    w.click("Copy the HUD from another profile");
    w.click("Copy from Default");
    let copy = w.desk.library.own_folder().join("hud.kui");
    assert_eq!(fs::read_to_string(&copy).unwrap(), "// Mine");
    w.click("Go back to Kestrel's HUD");
    w.click("Cancel");
    assert!(copy.is_file());
    w.click("Go back to Kestrel's HUD");
    w.click("Go back");
    assert!(!copy.exists() && own.join("hud.kui").is_file());
    assert!(!backups(&w).is_empty());
    for (what, dialog) in [
        ("Copy settings from another profile", "Copy settings from"),
        ("Copy the look from another profile", "Copy the look from"),
    ] {
        w.click(what);
        assert!(w.sees(dialog));
        w.click("Copy from Default");
        assert!(
            !w.sees(dialog) && w.desk.notice.is_empty(),
            "{}",
            w.desk.notice
        );
    }
}

#[test]
fn rules_pick_a_profile_for_a_server() {
    let dir = tempfile::tempdir().unwrap();
    let mut desk = Desk::open(dir.path()).unwrap();
    let act = |desk: &mut Desk, name: &str, args: &[Value]| {
        let command = kestrel_interface::Command {
            name: name.into(),
            args: args.into(),
        };
        desk.act(&command, &mut Vec::new())
    };
    act(&mut desk, "profile_add", &["Bed Wars".into()]).unwrap();
    drop(desk);
    let mut w = Walk::new(dir.path(), "kestrel");
    w.click("Profiles");
    w.click("Switch by itself, closed");
    w.click("Add a rule");
    w.click("Address");
    w.write("Bed.Summit.example:25565");
    w.click("Pick Bed Wars, chosen");
    w.click("Save");
    assert!(w.sees("The rule is saved."));
    assert!(w.sees("On bed.summit.example") && w.sees("Use Bed Wars"));
    w.click("Add a rule");
    w.click("Open a world");
    w.click("Pick Default");
    w.click("Save");
    assert!(w.sees("In my own worlds"));
    // One world can have a rule of its own.
    let saves = w.desk.library.play_folder().join("saves");
    bring::world(&saves.join("Valley"), "Birch hill");
    let asks = vec![w.desk.look_home()];
    w.look(asks);
    w.click("Add a rule");
    w.click("Open a world");
    w.click("Pick Birch hill");
    w.click("Pick Default");
    w.click("Save");
    assert!(w.sees("In Birch hill"));
    w.click("Change: In Birch hill");
    assert!(w.has("Pick Birch hill, chosen"));
    w.click("Cancel");
    w.click("Remove: In Birch hill");
    w.click("Change: On bed.summit.example");
    w.click("Pick Default");
    w.click("Save");
    w.click("Remove: In my own worlds");
    assert!(!w.sees("In my own worlds"));
    // Removing it was a mistake, and then it wasn't.
    w.click("Undo");
    assert!(w.sees("In my own worlds") && !w.has("Undo"));
    w.click("Remove: In my own worlds");
    w.click("Switch by itself, on");
    let (rules, _) = kestrel_store::rules::Rules::open(dir.path());
    let first = desk_profile(dir.path(), "Default");
    assert!(!rules.value.on);
    assert_eq!(rules.value.list.len(), 1);
    assert_eq!(rules.value.list[0].profile, first);
    // The rules of a profile go with it.
    let mut desk = Desk::open(dir.path()).unwrap();
    act(&mut desk, "profile_erase", &[(first as f64).into()]).unwrap();
    assert!(desk.library.data()["rules"].field("list").list().is_empty());
}
fn desk_profile(root: &Path, name: &str) -> u64 {
    let desk = Desk::open(root).unwrap();
    let data = desk.library.data();
    let mut all = data["profiles"].list().iter();
    let found = all.find(|p| *p.field("name").text() == *name).unwrap();
    found.field("id").num().unwrap() as u64
}

#[test]
fn a_crash_and_a_damaged_file_are_explained_on_screen() {
    let dir = tempfile::tempdir().unwrap();
    drop(Desk::open(dir.path()).unwrap());
    fs::create_dir_all(dir.path().join("logs")).unwrap();
    let log = dir.path().join("logs/build-1.log");
    fs::write(log, "java.lang.OutOfMemoryError: Java heap space").unwrap();
    let crash = |safe| {
        crate::last::Last::begin(dir.path(), 1, 1, safe).unwrap();
        fs::write(dir.path().join("game.lock"), "open").unwrap();
    };
    crash(false);
    let mut w = Walk::new(dir.path(), "kestrel");
    let desk = Desk::open(dir.path()).unwrap();
    assert_eq!(desk.library.profile().0, 1);
    assert!(w.sees("The game closed by accident") && w.has("Start without plugins"));
    assert!(matches!(&w.click("Open log")[..], [Ask::Open(_)]));
    assert!(w.sees("Minecraft ran out of memory."));
    w.click("Make a report of the crash");
    let asks = w.click("Save the report as a file");
    let [Ask::Save(_, report)] = &asks[..] else {
        panic!("{asks:?}")
    };
    let report = String::from_utf8_lossy(report);
    assert!(report.contains("OutOfMemoryError") && report.contains("build-1.log"));
    if crate::launch::GUESTS {
        let asks = w.click("Start without plugins");
        assert!(matches!(&asks[..], [Ask::Get(..)]), "{asks:?}");
        w.desk.got(Checked::Same, Err("Stopped.".into()));
        w.wait();
        w.click("Dismiss");
    }
    w.click("Plugins");
    w.click("See what happened");
    w.click("Dismiss the crash");
    assert!(!w.sees("The game closed by accident"));

    // Without plugins, they aren't the reason, so that isn't offered again.
    crash(true);
    let w = Walk::new(dir.path(), "kestrel");
    assert!(w.sees("so they aren't the reason") && !w.has("Start without plugins"));
    // The simple theme says so as well.
    crash(false);
    let mut w = Walk::new(dir.path(), "classic");
    assert!(w.sees("unexpectedly"));
    w.click("Dismiss");
    assert!(!w.sees("unexpectedly"));

    let mut w = Walk::new(dir.path(), "kestrel");
    let file = w.desk.library.own_folder().join("profile.json");
    drop(w);
    fs::write(&file, "{oops").unwrap();
    w = Walk {
        desk: Desk::open(dir.path()).unwrap(),
        now: 0.,
        size: [1260., 790.],
    };
    w.wait();
    assert!(w.sees("One file could not be read"));
    assert!(matches!(&w.click("Show the file")[..], [Ask::Open(_)]));
    w.click("See your backups");
    assert!(w.has("Backups, open"));
    w.click("Home");
    w.click("Dismiss the damaged file");
    assert!(!w.sees("One file could not be read"));
}

#[test]
#[cfg(feature = "unsigned")]
fn other_ways_to_start_are_beside_play() {
    let dir = tempfile::tempdir().unwrap();
    let mut w = Walk::new(dir.path(), "kestrel");
    w.click("Other ways to start");
    assert!(w.sees("For this game only"));
    w.desk.ui.shortcut("escape");
    w.wait();
    assert!(!w.sees("For this game only"));
    w.click("Other ways to start");
    let asks = w.click("Start without plugins");
    assert!(matches!(&asks[..], [Ask::Get(..)]), "{asks:?}");
    assert!(!w.sees("For this game only"));
}

/// A folder with test data for the original game, and what happens in it.
#[cfg(feature = "unsigned")]
struct Real {
    root: std::path::PathBuf,
}
#[cfg(feature = "unsigned")]
impl Real {
    /// `KESTREL_TRY` names a folder that already has the game's files.
    fn new() -> Self {
        let root = std::path::PathBuf::from(std::env::var_os("KESTREL_TRY").unwrap());
        let own = std::env::var_os("LOCALAPPDATA").map(|l| Path::new(&l).join("Kestrel"));
        assert!(own.is_none_or(|own| !root.starts_with(own)) && root.is_absolute());
        // Everything but the game's own files starts over.
        for file in fs::read_dir(&root).unwrap().flatten() {
            if file.file_name() != "minecraft" && file.file_name() != "shots" {
                let gone = if file.path().is_dir() {
                    fs::remove_dir_all(file.path())
                } else {
                    fs::remove_file(file.path())
                };
                gone.unwrap();
            }
        }
        let _ = fs::remove_dir_all(root.join("minecraft/game"));
        fs::create_dir_all(root.join("minecraft/game")).unwrap();
        Self { root }
    }
    fn game(&self) -> std::path::PathBuf {
        self.root.join("minecraft/game")
    }
    fn act(&self, desk: &mut Desk, name: &str, args: &[Value]) -> Vec<Ask> {
        let command = kestrel_interface::Command {
            name: name.into(),
            args: args.into(),
        };
        let mut asks = Vec::new();
        desk.act(&command, &mut asks).unwrap();
        desk.refresh();
        asks
    }
    /// Start the game, follow the steps in it and return how it ended.
    fn play(&self, desk: &mut Desk, how: &str, pictures: &str, steps: &str) -> Option<i32> {
        let folder = self.root.join("shots").join(pictures);
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("steps.txt"), steps).unwrap();
        let options = format!(
            "-Dkestrel.trial={} -Dkestrel.menus={}",
            folder.display(),
            folder.join("steps.txt").display()
        );
        // SAFETY: these tests run one after the other.
        unsafe { std::env::set_var("JAVA_TOOL_OPTIONS", options) };
        let (how, what) = how.split_once(' ').unwrap_or((how, ""));
        let what = (!what.is_empty()).then(|| what.into());
        let asks = self.act(desk, how, what.as_slice());
        let Some(Ask::Get(place, ..)) = asks.first() else {
            panic!("{asks:?}");
        };
        let ready = kestrel_stock::install(place, &|_| ()).map(crate::launch::Ready::Old);
        assert!(desk.got(Checked::Same, ready), "{}", desk.notice);
        let mut child = desk.running.as_mut().unwrap().child.take().unwrap();
        let start = std::time::Instant::now();
        let mut held = false;
        loop {
            if let Some(status) = child.try_wait().unwrap() {
                assert!(held, "The add-on never locked game.lock");
                return status.code();
            }
            held |= crate::last::open(&self.root);
            if start.elapsed().as_secs() > 300 {
                child.kill().unwrap();
                child.wait().unwrap();
                panic!("The game didn't close by itself.");
            }
            std::thread::sleep(std::time::Duration::from_millis(200));
        }
    }
    fn live(&self) -> String {
        let text = fs::read_to_string(self.game().join("options.txt")).unwrap();
        text.replace("\r\n", "\n")
    }
    fn log(&self) -> String {
        let logs = fs::read_dir(self.root.join("logs")).unwrap().flatten();
        let file = logs.max_by_key(|f| f.metadata().unwrap().modified().unwrap());
        fs::read_to_string(file.unwrap().path()).unwrap_or_default()
    }
}

/// Plays the original game off-screen, muted and with test data. It needs a build
/// of the add-on with `--trial` in out/mod/addon and a folder that already has the
/// game: `KESTREL_TRY=FOLDER cargo test -p kestrel-launcher --features unsigned
/// real_games -- --ignored --nocapture --test-threads 1`. The tests empty that
/// folder and only keep the game's own files.
#[test]
#[ignore = "starts the original game"]
#[cfg(feature = "unsigned")]
fn real_games_follow_their_profile() {
    let real = Real::new();
    let (root, game) = (real.root.clone(), real.game());
    let live = || real.live();
    let log = || real.log();
    // A player from before profiles had their own settings.
    let old = "soundCategory_master:0.0\nrenderDistance:7\nlang:en_US\nfov:0.25\n";
    fs::write(game.join("options.txt"), old).unwrap();
    let kestrel = r#"{"schema":1,"game":{"vsync":false},"preset":"original"}"#;
    fs::write(game.join("kestrel-options.json"), kestrel).unwrap();

    let mut desk = Desk::open(&root).unwrap();
    assert!(desk.notice.contains("part of your profile"));
    let first = desk.library.data()["profiles"].list()[0].field("id");
    real.act(&mut desk, "backup_make", std::slice::from_ref(&first));
    let backup = desk.library.data()["backups"].list()[0].field("id");
    let code = real.play(
        &mut desk,
        "play",
        "first",
        "wait 6\nshot title\ndistance 9\nwait 1",
    );
    desk.finished(code);
    assert_eq!((code, desk.notice.as_str()), (Some(0), ""), "{}", log());
    assert!(live().contains("renderDistance:9\n"), "{}", live());

    // Another profile starts the same and then goes its own way.
    real.act(
        &mut desk,
        "profile_duplicate",
        &[first.clone(), "Bed Wars".into()],
    );
    let steps = "wait 6\nshot title\ndistance 5\nwait 1";
    let code = real.play(&mut desk, "play", "second", steps);
    desk.finished(code);
    assert!(live().contains("renderDistance:5\n"));
    assert!(
        desk.library
            .own_folder()
            .join("kestrel-options.json")
            .is_file()
    );

    // Back in the first one, without plugins, the game crashes.
    real.act(&mut desk, "profile_use", std::slice::from_ref(&first));
    let code = real.play(
        &mut desk,
        "play_safe",
        "safe",
        "wait 6\nshot title\ntell\ncrash\nwait 60",
    );
    assert!(log().contains("view 9"), "{}", log());
    // This launcher closed before it could notice.
    drop(desk);
    assert!(code != Some(0));
    let mut desk = Desk::open(&root).unwrap();
    let crash = desk.ui.lookup_data("crash");
    assert!(crash.field("safe").truthy(), "{crash:?}");
    println!("{} {:?}", desk.notice, desk.library.data()["profile"]);

    // The backup from the beginning still has the old distance.
    real.act(&mut desk, "backup_restore", &[backup, first]);
    assert!(live().contains("renderDistance:7\n"), "{}", live());
    let code = real.play(&mut desk, "play", "restored", "wait 6\ntell");
    desk.finished(code);
    assert!(log().contains("view 7"), "{}", log());
    assert_eq!(desk.library.last_game().0, crate::last::Now::Quiet);
}

/// Like the test above, in one game and one world.
#[test]
#[ignore = "starts the original game"]
#[cfg(feature = "unsigned")]
fn real_games_switch_profiles_while_open() {
    let real = Real::new();
    let old = "soundCategory_master:0.0\nrenderDistance:7\nlang:en_US\nfov:0.25\n";
    fs::write(real.game().join("options.txt"), old).unwrap();
    let mut desk = Desk::open(&real.root).unwrap();
    let first = desk.library.data()["profiles"].list()[0].field("id");
    real.act(
        &mut desk,
        "profile_duplicate",
        &[first.clone(), "Bed Wars".into()],
    );
    // The second one is different in every way.
    let own = desk.library.own_folder();
    let pack = real.game().join("resourcepacks/Test");
    fs::create_dir_all(&pack).unwrap();
    let about = r#"{"pack":{"pack_format":1,"description":"For a test"}}"#;
    fs::write(pack.join("pack.mcmeta"), about).unwrap();
    let lines = [
        "soundCategory_master:0.0",
        "renderDistance:4",
        "fov:1.0",
        "key_key.jump:44",
        "mipmapLevels:0",
        "resourcePacks:[\"Test\"]\n",
    ];
    fs::write(own.join("options.txt"), lines.join("\n")).unwrap();
    let kestrel = r#"{"schema":1,"preset":"balanced","shader":{"fov":110}}"#;
    fs::write(own.join("kestrel-options.json"), kestrel).unwrap();
    let theme = themes::copy(&real.root, "kestrel").unwrap();
    let file = themes::location(&real.root, &theme).unwrap();
    let look = include_str!("../../../themes/kestrel/game.kui");
    let look = look.replace("let accent = style.accent", "let accent = #ffb185");
    fs::write(file.join("game.kui"), look).unwrap();
    desk.use_theme(&theme).unwrap();
    let plugins = real.root.join("plugins.json");
    let choose = |id: &Value, list: &[(&str, bool)]| {
        let id = id.num().unwrap() as u64;
        let (mut choices, _) = kestrel_plugins::Choices::open(&plugins, id);
        for (name, on) in list {
            choices.switch(name, *on).unwrap();
        }
    };
    let second = desk.library.data()["profile"].field("id");
    choose(&second, &[("fps", false), ("keystrokes", false)]);
    choose(&first, &[("fps", true), ("keystrokes", true)]);
    real.act(&mut desk, "profile_use", std::slice::from_ref(&first));

    // The profile page opens from the pause menu. The places are for this size.
    let page = "pause\nwait 1\nclick 176 554\nwait 1\n";
    let play = "key 1\nwait 1\nkey 1\nwait 3\n";
    let steps = [
        "wait 6\nfresh\nsize 1280 720\nstart try\nworld\nwait 5\ntell\nshot 1 first\n",
        page,
        "shot 2 page\nclick 910 267\nwait 3\ntell\nshot 3 switched\n",
        "click 1137 267\nwait 1\nshot 4 backed up\n",
        play,
        "shot 5 second\ndistance 3\n",
        page,
        "click 895 208\nwait 3\ntell\n",
        play,
        "shot 6 first again\n",
        page,
        "click 910 267\nwait 3\n",
        play,
    ];
    let code = real.play(&mut desk, "play", "live", &steps.concat());
    let log = real.log();
    assert_eq!(code, Some(0), "{log}");
    let told: Vec<_> = log.lines().filter(|l| l.contains("Trial screen")).collect();
    let is = |line: &str, all: [&str; 4]| all.iter().all(|w| line.contains(w));
    let one = ["jump 57", "view 7", "fov 80.0", "packs []"];
    let two = ["jump 44", "view 4", "fov 110.0", "packs [Test]"];
    assert!(
        is(told[0], one) && is(told[1], two) && is(told[2], one),
        "{told:?}"
    );
    // The launcher follows, and each profile kept what was changed in it.
    assert_eq!(desk.library.profile().1, "Default");
    assert!(desk.finished(code), "Another theme shows");
    assert_eq!(
        (desk.library.profile().1, &*desk.theme),
        ("Bed Wars", &*theme)
    );
    let lines = |id: &Value| {
        let folder = real.root.join("profiles").join(id.text().as_ref());
        fs::read_to_string(folder.join("options.txt")).unwrap()
    };
    assert!(
        lines(&first).contains("renderDistance:7") && lines(&second).contains("renderDistance:3")
    );
    let data = desk.library.data();
    let made = data["backups"].list().iter();
    let made = made.filter(|b| *b.field("why").text() == *"made");
    let names: Vec<_> = made.map(|b| b.field("name").text().to_string()).collect();
    assert_eq!(names, ["Bed Wars"]);
    // What Kestrel fills in is what the game writes for a new player.
    let fresh = real.root.join("shots/live/fresh/options.txt");
    let fresh = fs::read_to_string(fresh).unwrap();
    let ours = include_str!("../../../crates/store/src/minecraft.txt");
    let own = |l: &&str| !l.starts_with("key_Quick menu:") && !l.is_empty();
    for line in ours.lines().filter(own) {
        assert!(fresh.lines().any(|l| l.trim_end() == line), "{line}");
    }

    // Plugins stay off for one game and are back in the next.
    real.act(&mut desk, "profile_use", &[first]);
    let steps = [
        "wait 6\nsize 1280 720\nstart safe\nworld\nwait 4\nshot 1 world\npause\nwait 1\nshot 2 pause\n",
        "click 176 502\nwait 1\nclick 130 601\nwait 1\nshot 3 plugins\n",
    ];
    let code = real.play(&mut desk, "play_safe", "without", &steps.concat());
    desk.finished(code);
    assert_eq!(code, Some(0), "{}", real.log());
    let steps = "wait 6\nsize 1280 720\nstart safe\nworld\nwait 4\nshot 1 world\n";
    let code = real.play(&mut desk, "play", "with", steps);
    desk.finished(code);
    assert_eq!((code, desk.notice.as_str()), (Some(0), ""));
}

/// The first setup and an import, and the game that follows from them. `KESTREL_FROM`
/// is a folder of another launcher, with a world called Valley.
#[test]
#[ignore = "starts the original game"]
#[cfg(feature = "unsigned")]
fn real_games_start_after_the_setup() {
    let real = Real::new();
    fs::remove_dir_all(real.game()).unwrap();
    let from = std::path::PathBuf::from(std::env::var_os("KESTREL_FROM").unwrap());
    let mut desk = Desk::open(&real.root).unwrap();
    assert!(desk.library.saved.setup);
    let run = |desk: &mut Desk, mut left: Vec<Ask>| {
        while let Some(ask) = left.pop() {
            let Ask::Do(work) = ask else {
                panic!("{ask:?}")
            };
            let done = work.run(&mut |_| ());
            left.extend(desk.worked(done));
        }
    };
    real.act(&mut desk, "setting", &["menus".into(), "familiar".into()]);
    let work = desk.picked_folder(&from);
    run(&mut desk, vec![Ask::Do(work)]);
    let asks = real.act(&mut desk, "import_copy", &[]);
    run(&mut desk, asks);
    real.act(&mut desk, "setup_done", &[]);
    let steps = "wait 6\nsize 1280 720\nshot 1 title\nstart Valley\nworld\nwait 4\ntell\nshot 2 world\ntap 54\nwait 2\nshot 5 quick\nkey 1\nwait 1\npause\nwait 1\nshot 3 pause\ninventory\nwait 1\nshot 4 inventory\n";
    let code = real.play(&mut desk, "play", "familiar", steps);
    desk.finished(code);
    let log = real.log();
    assert_eq!((code, desk.notice.as_str()), (Some(0), ""), "{log}");
    // The settings, keys and world from the other launcher.
    let told = log.lines().find(|l| l.contains("Trial screen")).unwrap();
    for part in ["jump 44", "view 6", "fov 90.0", "Valley"] {
        assert!(told.contains(part), "{part} in {told}");
    }
    real.act(&mut desk, "setup_look", &["enhanced".into()]);
    desk.bring.machine = Some(kestrel_store::machine::Machine {
        gpu: "Test".into(),
        strong: true,
        size: [2560, 1440],
        hz: 144,
        memory: 0.,
        threads: 12,
    });
    real.act(&mut desk, "setup_speed", &[]);
    let steps = "wait 6\nsize 1280 720\nshot 1 title\nstart Valley\nworld\nwait 6\ntell\nshot 2 world\npause\nwait 1\nshot 3 pause\n";
    let code = real.play(&mut desk, "play", "enhanced", steps);
    desk.finished(code);
    let log = real.log();
    assert_eq!((code, desk.notice.as_str()), (Some(0), ""), "{log}");
    let told = log.lines().find(|l| l.contains("Trial screen")).unwrap();
    for part in ["jump 44", "view 16", "fov 90.0"] {
        assert!(told.contains(part), "{part} in {told}");
    }
    assert!(real.live().contains("maxFps:150\n"), "{}", real.live());
}

/// The plugins for PvP, and what Kestrel keeps while someone plays.
#[test]
#[ignore = "starts the original game"]
#[cfg(feature = "unsigned")]
fn real_games_keep_notes_and_stats() {
    let real = Real::new();
    let old =
        "soundCategory_master:0.0\nrenderDistance:7\nlang:en_US\nfov:0.25\nfancyGraphics:true\n";
    fs::write(real.game().join("options.txt"), old).unwrap();
    let mut desk = Desk::open(&real.root).unwrap();
    let first = desk.library.data()["profiles"].list()[0].field("id");
    real.act(
        &mut desk,
        "profile_duplicate",
        &[first.clone(), "Bed Wars".into()],
    );
    let second = desk.library.data()["profile"].field("id");
    real.act(&mut desk, "profile_use", std::slice::from_ref(&first));
    let number = |id: &Value| id.num().unwrap() as u64;
    let (mut rules, _) = kestrel_store::rules::Rules::open(&real.root);
    let summit = kestrel_store::rules::At::Server("summit.example");
    let rule = rules.value.put(0, summit, number(&second));
    rule.unwrap();
    rules.changed = true;
    rules.save().unwrap();
    let plugins = real.root.join("plugins.json");
    let (mut choices, _) = kestrel_plugins::Choices::open(&plugins, number(&first));
    let all = serde_json::json!({
        "frame_graph": true, "compass": true, "inventory": true, "graphics_card": true,
        "notifications": true, "hand": true, "crosshair": true,
    });
    let one = serde_json::json!({"on": all, "set": {"compass": {"places": true}}});
    choices.import(number(&first), &one).unwrap();
    let two = serde_json::json!({"on": all, "set": {
        "compass": {"degrees": false, "width": 500.0},
        "hand": {"x": -20.0, "y": 10.0, "size": 60.0},
        "inventory": {},
        "crosshair": {"moving": "Spread"},
    }});
    choices.import(number(&second), &two).unwrap();
    let steps = include_str!("walk_pvp.txt");
    let code = real.play(&mut desk, "play", "pvp", steps);
    let log = real.log();
    assert_eq!(code, Some(0), "{log}");
    assert!(!log.contains("failed"), "{log}");
}

/// `KESTREL_RECORD=FILE` also keeps moments for `replay` in `kestrel-bridge`.
#[test]
#[ignore = "starts the original game"]
#[cfg(feature = "unsigned")]
fn real_games_show_where_the_time_goes() {
    let real = Real::new();
    let old = "soundCategory_master:0.0\nrenderDistance:12\nmaxFps:260\nenableVsync:false\nlang:en_US\nfancyGraphics:true\n";
    fs::write(real.game().join("options.txt"), old).unwrap();
    let mut desk = Desk::open(&real.root).unwrap();
    real.act(&mut desk, "setup_look", &["enhanced".into()]);
    let file = std::env::var_os("STEPS").map(|f| fs::read_to_string(f).unwrap());
    let steps = file.as_deref().unwrap_or(include_str!("walk_speed.txt"));
    let code = real.play(&mut desk, "play", "speed", steps);
    let log = real.log();
    assert_eq!(code, Some(0), "{log}");
    assert!(!log.contains("failed"), "{log}");
    if file.is_none() {
        // The recommended settings came after a backup.
        let made = |f: &fs::DirEntry| {
            let about = fs::read_to_string(f.path().join("backup.json"));
            about.is_ok_and(|a| a.contains(r#""why": "made""#))
        };
        let all = fs::read_dir(real.root.join("backups")).unwrap();
        assert_eq!(all.flatten().filter(made).count(), 1);
        let options = real.root.join("profiles/1/kestrel-options.json");
        let options = fs::read_to_string(options).unwrap();
        assert!(options.contains(r#""adaptive": true"#), "{options}");
        assert!(!options.contains(r#""max_fps": 260"#), "{options}");
    }
}

/// Anything else worth a look: `STEPS` names the file with steps, `WITH` a folder
/// whose files go into Kestrel's first, `HOW` the action that starts it, such as
/// `world_play 777`, and `SHOTS` where the pictures go.
#[test]
#[ignore = "starts the original game"]
#[cfg(feature = "unsigned")]
fn real_games_try_anything() {
    let real = Real::new();
    let mut desk = Desk::open(&real.root).unwrap();
    desk.library.list_profiles().unwrap();
    drop(desk);
    fn put(from: &Path, to: &Path) {
        for file in fs::read_dir(from).unwrap().flatten() {
            let to = to.join(file.file_name());
            if file.path().is_dir() {
                fs::create_dir_all(&to).unwrap();
                put(&file.path(), &to);
            } else {
                fs::copy(file.path(), to).unwrap();
            }
        }
    }
    if let Some(with) = std::env::var_os("WITH") {
        put(Path::new(&with), &real.root);
    }
    let mut desk = Desk::open(&real.root).unwrap();
    let steps = fs::read_to_string(std::env::var_os("STEPS").unwrap()).unwrap();
    let shots = std::env::var("SHOTS").unwrap_or("any".into());
    let how = std::env::var("HOW").unwrap_or("play".into());
    let code = real.play(&mut desk, &how, &shots, &steps);
    let log = real.log();
    assert_eq!(code, Some(0), "{log}");
    assert!(!log.contains("failed"), "{log}");
}

#[test]
fn home_opens_worlds_and_servers_and_tells_what_went_out() {
    let dir = tempfile::tempdir().unwrap();
    let mut w = Walk::new(dir.path(), "kestrel");
    assert!(w.sees("Your worlds and servers show up here") && w.sees("Nothing today"));
    let game = w.desk.library.play_folder();
    bring::world(&game.join("saves/Valley"), "Birch hill");
    let lib = &mut w.desk.library;
    lib.apply(
        "server_add",
        &["Summit".into(), "Summit.example:25565".into()],
    )
    .unwrap();
    let places = game.join("kestrel places");
    fs::create_dir_all(&places).unwrap();
    fs::write(places.join("summit.example_25565.dat"), "").unwrap();
    let [Ask::SignIn(stop)] = &w.sign_in()[..] else {
        panic!("The browser doesn't open")
    };
    w.desk.signed(stop, Ok(robin()));
    w.desk.ui.shortcut("escape");
    let asks = vec![w.desk.look_home()];
    w.look(asks);
    assert!(w.sees("Birch hill") && w.sees("Server, you left just now"));
    assert!(w.sees("2 connections, none to Kestrel"));
    w.click("What left this computer");
    assert!(w.sees("To sign you in") && w.sees("Your name and skin"));

    let asks = w.click("Open Birch hill");
    assert!(matches!(&asks[..], [Ask::Get(_, Some(_), None)]));
    assert!(w.sees("Starting Minecraft"));
}

#[test]
fn several_accounts_can_be_signed_in() {
    let dir = tempfile::tempdir().unwrap();
    let mut w = Walk::new(dir.path(), "kestrel");
    let wren: kestrel_account::Account = serde_json::from_value(serde_json::json!({
        "name": "WrenFilms", "id": "1".repeat(32), "session": "s", "until": 1, "refresh": "r",
    }))
    .unwrap();
    let lib = &mut w.desk.library;
    lib.sign_in(robin()).unwrap();
    lib.sign_in(wren.clone()).unwrap();
    // The profile always plays as someone, until the player switches here.
    let id = lib.profile().0 as f64;
    lib.apply("profile_account", &[id.into(), wren.id().into()])
        .unwrap();
    lib.use_account(robin().id()).unwrap();
    assert!(lib.look.account.is_none());
    w.desk.refresh();
    w.wait();
    w.click("Account Robin_1. Switch or add one");
    w.click("WrenFilms, switch to this account");
    assert_eq!(w.desk.library.player(), "WrenFilms");
    // Switching while the game gets ready can't start it as somebody else.
    w.click("Play");
    w.desk.library.use_account(robin().id()).unwrap();
    assert!(!w.desk.got(Checked::Offline, Err("No files.".into())));
    w.wait();
    assert!(w.sees("The account changed"));
    // A renewed session belongs to the one it was for.
    w.desk.library.renewed(wren).unwrap();
    assert_eq!(w.desk.library.player(), "Robin_1");

    w.click("Account Robin_1. Switch or add one");
    w.click("Sign out of Robin_1");
    assert!(w.sees("Your worlds and profiles stay."));
    w.click("Sign out");
    assert_eq!(w.desk.library.player(), "WrenFilms");
    let again = Desk::open(dir.path()).unwrap();
    if cfg!(windows) {
        assert_eq!(again.library.player(), "WrenFilms");
        assert_eq!(again.library.accounts.len(), 1);
        // The game added one, and plays as that one now.
        robin().keep(dir.path()).unwrap();
        w.desk.refresh();
        assert_eq!(w.desk.library.player(), "Robin_1");
        assert_eq!(w.desk.library.accounts.len(), 2);
    }
}

#[test]
fn how_minecraft_starts_is_chosen_in_the_settings() {
    let dir = tempfile::tempdir().unwrap();
    let mut walk = Walk::new(dir.path(), "kestrel");
    walk.click("Settings");
    walk.click("Game settings");
    let automatic = f64::from(walk.desk.library.automatic_memory()) / 1024.;
    walk.click(&format!("Memory, Automatic ({automatic} GB)"));
    walk.click("Up to 4 GB of memory");
    walk.click("Window size, Minecraft's own");
    walk.click("A window of 1600 x 900");
    walk.click("For people who know Java, closed");
    walk.click("Java options");
    walk.write("-Da=\"open");
    walk.click("Save the Java options");
    assert!(walk.sees("missing a closing quote"));
    walk.click("Java options");
    walk.write("-Da=b");
    walk.click("Save the Java options");
    let start = &Desk::open(dir.path()).unwrap().library.saved.start;
    assert_eq!(start.java(2048).unwrap(), ["-Xmx4G", "-Da=b"]);
    assert_eq!(start.size, [1600, 900]);
}

#[test]
fn a_shortcut_plays_a_profile_or_a_server() {
    let dir = tempfile::tempdir().unwrap();
    let mut walk = Walk::new(dir.path(), "kestrel");
    let desk = &mut walk.desk;
    let library = &mut desk.library;
    library.apply("profile_add", &["PvP".into()]).unwrap();
    library.apply("profile_use", &[1.0.into()]).unwrap();
    library
        .apply("server_add", &["Summit".into(), "summit.example".into()])
        .unwrap();
    desk.use_profile("PvP").unwrap();
    assert_eq!(desk.library.profile().1, "PvP");
    assert!(desk.use_profile("Gone").is_err());
    desk.play_first(Some((false, "gone.example".into())));
    assert!(desk.first.is_none() && desk.notice.contains("gone.example"));
    desk.play_first(Some((false, "summit.example".into())));
    let first = desk.first.take().unwrap();
    assert_eq!(&*first.name, "join");
    // Without an account, a normal build says what is missing. A test build plays.
    let asks = desk.does(&first);
    assert!(matches!(asks[..], [Ask::Get(..)]) || desk.notice.contains("Sign in"));
}

#[test]
fn a_screen_reader_can_use_the_launcher() {
    use accesskit::{Action, ActionRequest, NodeId, Role, TreeId};
    let dir = tempfile::tempdir().unwrap();
    let mut w = Walk::new(dir.path(), "kestrel");
    let find = |w: &Walk, role: Role, name: &str| -> NodeId {
        let page = crate::aloud::page(&w.desk.ui, 2.);
        let named =
            |n: &&(NodeId, accesskit::Node)| n.1.role() == role && n.1.label() == Some(name);
        let found = page.nodes.iter().find(named);
        found
            .unwrap_or_else(|| panic!("{name} in {:?}", page.nodes))
            .0
    };
    let ask = |w: &mut Walk, action, target_node| {
        let asked = ActionRequest {
            action,
            target_tree: TreeId::ROOT,
            target_node,
            data: None,
        };
        crate::aloud::act(&mut w.desk.ui, asked);
    };
    let settings = find(&w, Role::Button, "Settings");
    ask(&mut w, Action::Focus, settings);
    assert_eq!(crate::aloud::page(&w.desk.ui, 1.).focus, settings);
    let before = w.desk.ui.shown_text();
    ask(&mut w, Action::Click, settings);
    w.wait();
    assert_ne!(w.desk.ui.shown_text(), before);
}

#[test]
fn the_launcher_clicks_until_the_player_turns_it_off() {
    let root = tempfile::tempdir().unwrap();
    let mut w = Walk::new(root.path(), "kestrel");
    w.point("Settings");
    w.wait();
    assert!(w.desk.hear().unwrap().starts_with("hover"));
    assert_eq!(w.desk.hear(), None);
    w.click("Settings");
    assert_eq!(w.desk.hear().as_deref(), Some("press"));
    w.click("Search");
    w.desk.hear();
    w.desk.ui.shortcut("escape");
    w.done();
    assert_eq!(w.desk.hear().as_deref(), Some("back"));
    w.click("Reduce motion, off");
    assert_eq!(w.desk.hear().as_deref(), Some("toggle"));
    w.click("Sounds, on");
    assert_eq!(w.desk.hear(), None);
    w.click("Settings");
    assert_eq!(w.desk.hear(), None);
    w.click("Sounds, off");
    assert_eq!(w.desk.hear().as_deref(), Some("toggle"));
}

#[test]
#[cfg(feature = "unsigned")]
fn launch_control_opens_by_itself_and_can_stop_a_start() {
    let dir = tempfile::tempdir().unwrap();
    let mut w = Walk::new(dir.path(), "kestrel");
    let asks = w.click("Play");
    assert!(matches!(&asks[..], [Ask::Get(..)]), "{asks:?}");
    assert!(w.sees("Starting Minecraft") && w.sees("Check your sign-in"));
    assert!(w.sees("Step 1 of 6"));
    w.desk.progress(3, [false; 2]);
    w.wait();
    assert!(w.sees("Step 2 of 6"));
    // It stays where it is while the player looks at something else.
    w.click("Plugins");
    assert!(!w.sees("Starting Minecraft"));
    w.click("Home");
    w.click("Open launch control");
    w.click("Stop the start");
    assert!(w.sees("You stopped it before it was open"));
    // The check still goes on, and a second start takes it over.
    assert!(w.click("Play again").is_empty());
    assert!(w.sees("Starting Minecraft"));
    w.click("Stop the start");
    assert!(!w.desk.got(Checked::Same, Err("Too late.".into())));
    w.wait();
    assert!(!w.sees("Too late."));

    // A problem before the game is there leads back.
    w.click("Play again");
    w.desk.got(Checked::Same, Err("No connection.".into()));
    w.wait();
    assert!(w.sees("No connection.") && w.has("Play"));

    // It is optional.
    w.click("Settings");
    w.click("General settings");
    w.click("Launch control, on");
    assert!(!Desk::open(dir.path()).unwrap().library.saved.launch);
    w.click("Home");
    w.click("Play");
    assert!(w.sees("Getting ready, 0%") && !w.sees("Starting Minecraft"));
    w.click("Open launch control");
    assert!(w.sees("Starting Minecraft"));
}

/// Another build has no steps, and its log shows the same.
#[cfg(unix)]
#[test]
fn launch_control_shows_the_log_and_ends_a_frozen_game() {
    let dir = tempfile::tempdir().unwrap();
    let mut w = Walk::new(dir.path(), "kestrel");
    w.desk.library.add_build(Path::new("/bin/sh")).unwrap();
    let id = w.desk.library.saved.build.unwrap() as f64;
    let script = r#"-c "echo Fine$((1+1)); echo java.lang.Error: Bad$((1+1)); sleep 60""#;
    let options = [id.into(), script.into()];
    w.desk.library.apply("build_options", &options).unwrap();
    w.desk.refresh();
    w.wait();
    w.click("Play");
    assert!(w.sees("Minecraft is running"));
    let child = w.desk.running.as_mut().unwrap().child.take().unwrap();
    let control = w.desk.control.as_ref().unwrap();
    let (log, stop) = (control.log.clone(), control.stop.clone());
    let (send, hear) = std::sync::mpsc::channel();
    let game = std::thread::spawn(move || {
        crate::control::watch(child, &log, Default::default(), &stop, |l| {
            send.send(l).unwrap();
        })
    });
    while !w.sees("Bad2") {
        let lines = hear.recv_timeout(std::time::Duration::from_secs(5));
        w.desk.wrote(lines.unwrap());
        w.wait();
    }
    assert!(w.sees("Fine2"));
    w.click("Show Errors");
    assert!(!w.sees("Fine2") && w.sees("Bad2"));
    w.click("Search the log");
    w.write("nowhere");
    w.done();
    assert!(w.sees("Nothing in the log matches."));
    w.write("BAD2");
    w.done();
    let asks = w.click("Copy log");
    let [Ask::Copy(text)] = &asks[..] else {
        panic!("{asks:?}")
    };
    assert!(text.contains("Bad2") && !text.contains("Fine2"));
    w.click("Force Minecraft to close");
    w.click("Force it to close");
    let code = game.join().unwrap();
    w.desk.finished(code);
    w.wait();
    assert!(w.sees("You forced it to close") && w.has("Play again"));
}

#[test]
fn a_menu_that_hangs_open_never_keeps_the_rest_out_of_reach() {
    let dir = tempfile::tempdir().unwrap();
    let mut w = Walk::new(dir.path(), "kestrel");
    w.desk.add_build(&std::env::current_exe().unwrap());
    w.desk.refresh();
    w.wait();
    let at = |w: &mut Walk, name: &str| {
        w.point(name);
        let area = w.desk.ui.controls().into_iter().find(|c| c.0 == name);
        let a = area.unwrap().2;
        [a.x + a.w / 2., a.y + a.h / 2.]
    };
    let press = |w: &mut Walk, at: [f32; 2]| {
        w.desk.ui.pointer_moved(Some(at));
        w.desk.ui.pointer_down();
        w.wait();
        w.desk.ui.pointer_up();
        w.done()
    };
    let open = |w: &Walk| w.desk.ui.state("pop").text().to_string();
    let ways = at(&mut w, "Other ways to start");
    let page = at(&mut w, "Plugins");
    press(&mut w, ways);
    assert_eq!(open(&w), "ways");
    press(&mut w, ways);
    assert_eq!(open(&w), "", "The same button closes it");
    press(&mut w, ways);
    press(&mut w, page);
    assert_eq!(open(&w), "");
    assert_eq!(w.desk.ui.state("page").text().as_ref(), "plugins");
}

#[test]
fn the_search_knows_other_names() {
    let dir = tempfile::tempdir().unwrap();
    let mut w = Walk::new(dir.path(), "kestrel");
    let count = |w: &Walk, name: &str| w.controls().iter().filter(|c| *c == name).count();
    for (word, name) in [
        ("nickname", "FPS counter"),
        ("addons", "Plugins"),
        ("preferences", "Settings"),
    ] {
        let before = count(&w, name);
        w.desk.ui.shortcut("ctrl+k");
        w.wait();
        w.write(word);
        assert_eq!(count(&w, name), before + 1, "{word}: {:?}", w.controls());
        w.desk.ui.shortcut("ctrl+k");
        w.wait();
    }
}

/// Set KESTREL_PORT to the Rust port's program and KESTREL_FILES to a folder with
/// Minecraft's files. It opens a real window for a few seconds.
#[cfg(feature = "port")]
#[test]
#[ignore = "needs the private Rust port"]
fn the_rust_port_starts_with_the_players_account() {
    let of = |name: &str| std::path::PathBuf::from(std::env::var_os(name).unwrap());
    let dir = tempfile::tempdir().unwrap();
    let mut w = Walk::new(dir.path(), "kestrel");
    w.desk.library.add_build(&of("KESTREL_PORT")).unwrap();
    w.desk.refresh();
    let play = kestrel_interface::Command {
        name: "play".into(),
        args: [].into(),
    };
    let mut asks = Vec::new();
    let refused = w.desk.act(&play, &mut asks).unwrap_err();
    assert!(refused.contains("Sign in"), "{refused}");
    let secret = "not-a-real-session";
    let someone = serde_json::json!({
        "name": "Robin_1", "id": "0".repeat(32), "session": secret, "until": 1, "refresh": "r",
    });
    let someone = serde_json::from_value(someone).unwrap();
    w.desk.library.sign_in(someone).unwrap();
    w.desk.act(&play, &mut asks).unwrap();
    assert!(
        matches!(&asks[..], [Ask::Get(_, Some(_), None)]),
        "{asks:?}"
    );
    let own = w.desk.library.port_folder();
    fs::create_dir_all(&own).unwrap();
    fs::write(own.join("options.txt"), "soundCategory_master:0.0\n").unwrap();
    let ready =
        kestrel_stock::install(&of("KESTREL_FILES"), &|_| ()).map(crate::launch::Ready::Old);
    assert!(w.desk.got(Checked::Same, ready), "{}", w.desk.notice);
    let run = w.desk.running.as_mut().unwrap();
    let mut child = run.child.take().unwrap();
    println!("process {}\n{}", child.id(), run.command);
    std::thread::sleep(std::time::Duration::from_secs(12));
    let over = child.try_wait().unwrap();
    let _ = child.kill();
    let log = fs::read_to_string(&run.log).unwrap();
    println!("{log}");
    assert!(over.is_none(), "It closed with {over:?}");
    assert!(!log.contains(secret) && !run.command.contains(secret));
    assert!(!w.desk.library.play_folder().exists());
}

#[test]
fn the_newer_minecraft_is_one_of_the_versions() {
    let dir = tempfile::tempdir().unwrap();
    let mut w = Walk::new(dir.path(), "kestrel");
    let program = dir.path().join("kestrel-26.4.1.exe");
    fs::write(&program, "").unwrap();
    w.desk.library.add_build(&program).unwrap();
    w.desk.library.sign_in(robin()).unwrap();
    w.desk.refresh();
    // Home changes the version for good.
    w.wait();
    w.click("Minecraft 26.4.1. Choose another version");
    w.click("Use Minecraft 1.8.9");
    assert_eq!(w.desk.library.client(), "java");
    w.click("Minecraft 1.8.9. Choose another version");
    w.click("Use Minecraft 26.4.1");
    assert_eq!(w.desk.library.client(), "newer");
    let build = w.desk.library.build().unwrap().clone();
    assert_eq!(build.name, "Minecraft 26.4.1");
    let play = |name: &str, args: &[&str]| kestrel_interface::Command {
        name: name.into(),
        args: args.iter().map(|a| (*a).into()).collect(),
    };
    let folder = dir.path().join("minecraft");
    let tools = Some(dir.path().into());
    let mut asks = Vec::new();
    w.desk.act(&play("play", &[]), &mut asks).unwrap();
    assert_eq!(
        asks,
        [Ask::Get(folder.clone(), Some(robin()), tools.clone())]
    );
    // Files of one version never start another.
    let id = (build.id as f64).into();
    w.desk
        .library
        .apply("client_use", &["java".into()])
        .unwrap();
    assert_eq!(w.desk.library.client(), "java");
    w.desk.library.apply("build_use", &[id]).unwrap();
    assert!(!w.desk.got(Checked::Same, Err("No connection.".into())));
    // From the original game, it can start once without being chosen.
    w.desk
        .library
        .apply("client_use", &["java".into()])
        .unwrap();
    asks.clear();
    w.desk
        .act(&play("play_with", &["newer"]), &mut asks)
        .unwrap();
    assert_eq!(asks, [Ask::Get(folder, Some(robin()), tools)]);
    assert_eq!(w.desk.library.client(), "java");
    // Neither is it taken for the Rust client of 1.8.9.
    let refused = w.desk.library.apply("client_use", &["rust".into()]);
    assert!(refused.is_ok() && w.desk.library.client() == "rust");
    assert!(w.desk.library.build().is_none());
}

/// Set KESTREL_NEWER to the program of Minecraft 26.4.1, KESTREL_FILES to a folder for
/// Minecraft's files, and KESTREL_OPTIONS to its options, such as `--offscreen`. It downloads and
/// prepares what is missing and plays for KESTREL_SECONDS.
#[cfg(feature = "unsigned")]
#[test]
#[ignore = "needs the Rust build of 26.4.1"]
fn the_newer_minecraft_starts_with_the_players_account() {
    let of = |name: &str| std::env::var(name).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let mut w = Walk::new(dir.path(), "kestrel");
    let program = std::path::PathBuf::from(of("KESTREL_NEWER"));
    w.desk.library.add_build(&program).unwrap();
    let id = w.desk.library.build().unwrap().id as f64;
    let options = of("KESTREL_OPTIONS");
    w.desk
        .library
        .apply("build_options", &[id.into(), options.as_str().into()])
        .unwrap();
    let secret = "not-a-real-session";
    let someone = serde_json::json!({
        "name": "Robin_1", "id": "0".repeat(32), "session": secret, "until": 1, "refresh": "r",
    });
    let someone = serde_json::from_value(someone).unwrap();
    w.desk.library.sign_in(someone).unwrap();
    let play = kestrel_interface::Command {
        name: "play".into(),
        args: [].into(),
    };
    let mut asks = Vec::new();
    w.desk.act(&play, &mut asks).unwrap();
    let Some(Ask::Get(_, _, Some(tools))) = asks.first() else {
        panic!("{asks:?}");
    };
    let own = w.desk.library.newer_folder();
    fs::create_dir_all(&own).unwrap();
    fs::write(own.join("options.txt"), "soundCategory_master:0.0\n").unwrap();
    let last = std::sync::Mutex::new(101);
    let files = std::path::PathBuf::from(of("KESTREL_FILES"));
    let ready = kestrel_stock::install_newer(&files, tools, &|p| {
        let percent = p.done * 100 / p.total.max(1);
        if std::mem::replace(&mut *last.lock().unwrap(), percent) != percent {
            println!("{percent}%");
        }
    });
    let ready = ready.map(crate::launch::Ready::Newer);
    assert!(w.desk.got(Checked::Same, ready), "{}", w.desk.notice);
    let run = w.desk.running.as_mut().unwrap();
    let mut child = run.child.take().unwrap();
    println!("process {}\n{}", child.id(), run.command);
    let seconds = of("KESTREL_SECONDS").parse().unwrap();
    std::thread::sleep(std::time::Duration::from_secs(seconds));
    let over = child.try_wait().unwrap();
    let _ = child.kill();
    let log = fs::read_to_string(&run.log).unwrap();
    println!("{log}");
    assert!(!log.contains(secret) && !run.command.contains(secret));
    assert!(over.is_none_or(|o| o.success()), "It closed with {over:?}");
    assert!(own.join("plugins.json").exists() || !w.desk.library.play_folder().exists());
}
