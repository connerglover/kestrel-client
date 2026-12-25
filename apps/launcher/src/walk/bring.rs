//! The first setup, imports, the Files page and sharing, the way a person uses them.
use super::*;
use crate::files::{Done, Work, tests::BASES};
use kestrel_store::{import::Bases, machine::Machine};
use std::{io::Write, path::PathBuf};

fn put(path: &Path, bytes: impl AsRef<[u8]>) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, bytes).unwrap();
}
/// A world's own description, as small as it gets.
fn level(name: &str) -> Vec<u8> {
    let mut all = vec![10, 0, 0, 10, 0, 4];
    all.extend(b"Data");
    all.extend([8, 0, 9]);
    all.extend(b"LevelName");
    all.extend((name.len() as u16).to_be_bytes());
    all.extend(name.as_bytes());
    all.extend([3, 0, 8]);
    all.extend(b"GameType");
    all.extend([0, 0, 0, 1, 0, 0]);
    let mut zip = flate2::write::GzEncoder::new(Vec::new(), Default::default());
    zip.write_all(&all).unwrap();
    zip.finish().unwrap()
}
pub fn world(folder: &Path, name: &str) {
    put(&folder.join("level.dat"), level(name));
    put(&folder.join("region/r.0.0.mca"), [7; 5000]);
}
fn pack(folder: &Path, format: u32) {
    let about = format!(r#"{{"pack":{{"pack_format":{format},"description":"For a test"}}}}"#);
    put(&folder.join("pack.mcmeta"), about);
}
/// Another launcher's game with one of everything.
fn game(at: &Path) {
    put(
        &at.join("options.txt"),
        "fov:0.5\nrenderDistance:6\nkey_key.jump:44\nlastServer:secret.example\n",
    );
    world(&at.join("saves/Valley"), "Valley");
    pack(&at.join("resourcepacks/Soft"), 1);
    pack(&at.join("resourcepacks/Later"), 8);
    put(&at.join("screenshots/a.png"), "picture");
    put(&at.join("launcher_accounts.json"), "secret");
}

impl Walk {
    /// Do what takes a while, and whatever follows from it.
    fn run(&mut self, asks: Vec<Ask>) {
        let mut left = asks;
        while let Some(ask) = left.pop() {
            let Ask::Do(work) = ask else {
                panic!("{ask:?}")
            };
            self.wait();
            let done = work.run(&mut |_| ());
            left.extend(self.desk.worked(done));
        }
        self.wait();
    }
    fn go(&mut self, name: &str) {
        let asks = self.click(name);
        self.run(asks);
    }
    /// The one control that starts with these words.
    fn like(&self, start: &str) -> String {
        let all = self.controls();
        let found = all.iter().find(|c| c.starts_with(start));
        found
            .unwrap_or_else(|| panic!("No {start:?} in {all:?}"))
            .clone()
    }
    fn play(&self) -> PathBuf {
        self.desk.library.play_folder()
    }
    fn options(&self) -> String {
        fs::read_to_string(self.desk.library.own_folder().join("options.txt")).unwrap()
    }
    fn save(&mut self, name: &str) -> (String, Vec<u8>) {
        match &self.click(name)[..] {
            [Ask::Save(name, bytes)] => (name.clone(), bytes.to_vec()),
            other => panic!("{other:?}"),
        }
    }
    fn fits(&self) {
        let [width, height] = self.size;
        for (name, _, a) in self.desk.ui.controls() {
            assert!(
                a.w > 0. && a.x >= -1. && a.x + a.w <= width + 1.,
                "{name} at {:?}: {a:?}",
                self.size
            );
        }
        // What moves on has to be in sight without scrolling.
        for name in ["Continue", "Finish", "Close the import", "Cancel"] {
            for (_, _, a) in self.desk.ui.controls().iter().filter(|c| c.0 == name) {
                assert!(a.y >= 0. && a.y + a.h <= height, "{name} at {a:?}");
            }
        }
    }
}
fn machine(strong: bool) -> Machine {
    Machine {
        gpu: "Test card".into(),
        strong,
        size: [2560, 1440],
        hz: 144,
        memory: 0.,
        threads: 12,
    }
}

#[test]
fn recommended_settings_are_shown_before_they_change_anything() {
    let dir = tempfile::tempdir().unwrap();
    let mut w = Walk::new(dir.path(), "kestrel");
    w.desk.bring.machine = Some(machine(true));
    w.desk.library.set_look("photoreal4").unwrap();
    w.desk.refresh();
    w.wait();
    w.click("Settings");
    w.click("General settings");
    let before = w.desk.library.speed();
    w.click("Look at them");
    assert!(w.sees("Test card, 2560 x 1440 at 144 Hz") && w.sees("Photoreal 2"));
    w.click("Keep mine");
    assert_eq!(w.desk.library.speed(), before);
    w.click("Look at them");
    w.click("Use these");
    let now = w.desk.library.speed();
    assert_eq!((now.look.0.as_str(), now.chunks), ("photoreal2", 16));
    assert_eq!((now.frames, now.wait, now.adaptive), (150, false, true));
    assert!(w.desk.notice.contains("Backups"));
    // Now there is nothing left to change.
    w.wait();
    assert!(w.sees("Your settings already match"));
}

#[test]
fn a_new_player_goes_through_the_setup() {
    let dir = tempfile::tempdir().unwrap();
    let mut w = Walk::first(dir.path(), "kestrel");
    w.desk.bring.machine = Some(machine(true));
    w.desk.refresh();
    w.wait();
    assert!(w.sees("Bring your things along?") && !w.has("Home") && !w.has("Back"));
    w.click("Continue");
    assert!(w.has("Kestrel HUD, chosen") && w.has("Kestrel menus in the game, chosen"));
    // The HUD stays as it is shown when the menus change.
    w.click("Familiar menus in the game");
    assert!(w.has("Kestrel HUD, chosen") && w.has("Familiar menus in the game, chosen"));
    w.click("Classic HUD");
    assert_eq!(w.desk.library.hud(), "Classic");
    w.click("Go to world");
    assert!(w.has("Enhanced shader, chosen"));
    w.click("Fantasy shader");
    assert_eq!(w.desk.library.speed().look.0, "fancy", "Not yet");
    w.click("Go to hud");
    w.click("Continue");
    assert!(w.has("Fantasy shader, chosen"));
    // A second click works without moving the pointer.
    w.desk.ui.pointer_down();
    w.desk.ui.pointer_up();
    w.done();
    assert_eq!(w.desk.library.speed().look.0, "fantasy2");
    let options = w.options();
    for line in ["renderDistance:16\n", "maxFps:150\n", "enableVsync:false\n"] {
        assert!(options.contains(line), "{line} in {options}");
    }
    assert!(w.sees("Check your controls"));
    w.click("Reduce motion, off");
    assert!(w.has("Reduce motion, on"));
    w.click("Back");
    assert!(w.sees("Test card, 2560 x 1440 at 144 Hz") && w.sees("16 chunks"));
    w.click("Use the recommended settings, on");
    w.click("Go to account");
    assert!(w.sees("Sign in to play"));
    w.click("Finish without an account");
    assert!(w.has("Home") && w.sees("You're set."));
    drop(w);

    // It never comes by itself again, but the player can ask for it.
    let mut w = Walk::first(dir.path(), "kestrel");
    assert!(!w.sees("Welcome"));
    w.click("Settings");
    w.click("Go through the first setup again");
    assert!(w.sees("Bring your things along?"));
    w.click("Go to world");
    // Its suggestions would replace what the player has, so they wait to be asked.
    w.desk.bring.machine = Some(machine(false));
    w.desk.refresh();
    w.wait();
    assert!(w.has("Fantasy shader, chosen"));
    assert!(w.has("Use the recommended settings, off"));
    w.click("Continue");
    assert!(w.options().contains("renderDistance:16\n"));
    w.click("Skip setup");
    assert!(w.has("Home"));
}

#[test]
fn someone_who_had_kestrel_skips_the_setup() {
    let dir = tempfile::tempdir().unwrap();
    put(&dir.path().join("launcher.json"), "{}");
    let w = Walk::first(dir.path(), "kestrel");
    assert!(w.has("Home"));
    let dir = tempfile::tempdir().unwrap();
    put(&dir.path().join("minecraft/game/options.txt"), "fov:0.1\n");
    let w = Walk::first(dir.path(), "kestrel");
    assert!(w.has("Home"));
}

#[test]
fn the_setup_brings_another_launchers_game() {
    let dir = tempfile::tempdir().unwrap();
    let other = tempfile::tempdir().unwrap();
    let place = other
        .path()
        .join("data/PrismLauncher/instances/Old/.minecraft");
    game(&place);
    put(
        &place.parent().unwrap().join("instance.cfg"),
        "name=Old one\n",
    );
    BASES.with(|b| *b.borrow_mut() = Some(Bases::at(other.path())));
    let mut w = Walk::first(dir.path(), "kestrel");
    w.desk.bring.machine = Some(machine(true));
    let asks = w.desk.list_again();
    w.run(asks);
    assert!(w.sees("Not found") && w.sees("Found"));

    // Nothing there: another one, or a folder.
    w.go("Import from Lunar");
    assert!(w.sees("Nothing was found there"));
    let empty = tempfile::tempdir().unwrap();
    assert_eq!(w.click("Choose a folder"), [Ask::PickFolder]);
    let work = w.desk.picked_folder(empty.path());
    w.run(vec![Ask::Do(work)]);
    assert!(w.sees("Nothing was found there"));

    w.go("Import from Prism");
    assert!(w.sees("1 world") && w.sees("Valley") && w.sees("1 resource pack"));
    assert!(w.sees("Left out"));
    assert!(w.has("Continue without these") && !w.has("Continue"));
    let tick = w.like("1 world, on");
    w.click(&tick);
    w.click("1 world, off");
    w.go("Copy these");
    assert!(w.sees("The originals are untouched."), "{:?}", w.controls());
    assert!(w.play().join("saves/Valley/level.dat").is_file());
    assert!(w.play().join("resourcepacks/Soft/pack.mcmeta").is_file());
    assert!(!w.play().join("resourcepacks/Later").exists());
    assert!(!w.play().join("screenshots/a.png").exists());
    let options = w.options();
    assert!(options.contains("renderDistance:6\n") && options.contains("key_key.jump:44\n"));
    assert!(!options.contains("secret"));
    // The settings that came along win over the suggested ones.
    w.click("Continue");
    w.click("Continue");
    assert!(w.has("Use the recommended settings, off"));
    w.click("Continue");
    assert!(w.options().contains("renderDistance:6\n"));
    assert!(place.join("launcher_accounts.json").is_file());
}

#[test]
fn an_import_can_be_stopped_or_left_alone() {
    let dir = tempfile::tempdir().unwrap();
    let other = tempfile::tempdir().unwrap();
    game(other.path());
    let mut w = Walk::new(dir.path(), "kestrel");
    let begin = |w: &mut Walk| {
        let work = w.desk.picked_folder(other.path());
        w.run(vec![Ask::Do(work)]);
        w.click("Copy these")
    };
    w.go("Files");
    w.click("Import");
    let asks = begin(&mut w);
    assert!(w.has("Stop copying"));
    w.click("Stop copying");
    w.run(asks);
    assert!(w.sees("You stopped it.") && !w.play().join("saves/Valley").exists());
    w.click("Import more");
    let asks = begin(&mut w);
    w.click("Close the import");
    assert!(!w.has("Stop copying"));
    w.run(asks);
    assert!(w.desk.notice.contains("copied"), "{}", w.desk.notice);
    assert!(w.has("Show Valley"));
    // The same world once more is a second one, told apart by its folder.
    w.click("Import");
    let work = w.desk.picked_folder(other.path());
    w.run(vec![Ask::Do(work)]);
    assert!(w.sees("the Default profile, which is backed up first"));
    w.go("Copy these");
    w.click("Close the import");
    assert!(w.has("Show Valley in Valley") && !w.has("Show Valley"));
    assert_eq!(fs::read_dir(w.play().join("saves")).unwrap().count(), 2);
}

#[test]
fn files_are_found_deleted_and_brought_back() {
    let dir = tempfile::tempdir().unwrap();
    let mut w = Walk::new(dir.path(), "kestrel");
    w.go("Files");
    assert!(w.sees("No worlds yet"));
    let play = w.play();
    world(&play.join("saves/One"), "First home");
    world(&play.join("saves/Two"), "Second home");
    pack(&play.join("resourcepacks/Soft"), 1);
    for i in 0..60 {
        put(&play.join(format!("screenshots/{i:02}.png")), "picture");
    }
    let again = w.desk.list_again();
    w.run(again);
    assert!(w.sees("First home") && w.sees("Creative"));
    assert!(matches!(&w.click("Show First home")[..], [Ask::Show(p)] if p.ends_with("One")));
    w.click("Search files");
    w.write("second");
    w.done();
    assert!(!w.sees("First home") && w.sees("Second home"));
    w.write("nothing like it");
    w.done();
    assert!(w.sees("Nothing with that name"));
    w.write("");
    w.done();

    w.click("Delete First home");
    w.click("Cancel");
    assert!(play.join("saves/One").is_dir());
    w.click("Delete First home");
    assert!(w.sees("It moves to the folder called deleted files."));
    w.go("Delete it");
    assert!(!play.join("saves/One").exists() && !w.sees("Delete First home"));
    assert!(dir.path().join("deleted files/One/level.dat").is_file());

    w.go("Show screenshots");
    let shown = |w: &Walk| {
        let all = w.controls();
        all.iter().filter(|c| c.starts_with("Look at ")).count()
    };
    assert_eq!(shown(&w), 50);
    w.go("Show more");
    assert_eq!(shown(&w), 60);
    // They come a few at a time, and one opens large.
    w.desk.fly([640, 400], 1.);
    put(&play.join("screenshots/99.png"), w.desk.scene());
    let again = w.desk.list_again();
    w.run(again);
    let picture = |w: &Walk, at: &str| w.desk.ui.lookup_data("files").field(at);
    let rows = picture(&w, "rows");
    let drawn = rows.list().iter().filter(|r| r.field("picture").truthy());
    let drawn: Vec<_> = drawn.map(|r| r.field("name")).collect();
    assert_eq!(drawn, ["99".into()]);
    w.go("Look at 99");
    assert!(picture(&w, "large").truthy());
    w.click("Close the picture");
    w.go("Show resource packs");
    assert!(w.sees("Not in use"));
    w.go("Show themes");
    assert!(w.sees("Comes with Kestrel") && !w.has("Delete Kestrel"));
    // A theme that a profile uses stays.
    let id = themes::copy(dir.path(), "kestrel").unwrap();
    w.desk.use_theme(&id).unwrap();
    w.wait();
    w.go("Files");
    w.go("Show themes");
    let mine = w.like("Delete ");
    w.click(&mine);
    assert!(w.sees("is in use") && !w.has("Delete it"));
    w.click("OK");

    w.go("Show worlds");
    assert!(matches!(&w.click("Open folder")[..], [Ask::Open(p)] if p.ends_with("saves")));
}

#[test]
fn backups_come_back_from_the_files_page() {
    let dir = tempfile::tempdir().unwrap();
    let mut w = Walk::new(dir.path(), "kestrel");
    w.click("Profiles");
    w.click("Open Default");
    w.click("Backups, closed");
    w.click("Back up now");
    let saved = w.play().join("backups/Valley 2026-12-23 10-11-12.zip");
    fs::create_dir_all(saved.parent().unwrap()).unwrap();
    let mut zip = zip::ZipWriter::new(fs::File::create(&saved).unwrap());
    let plain = zip::write::SimpleFileOptions::default();
    zip.start_file("Valley/level.dat", plain).unwrap();
    zip.write_all(&level("Valley")).unwrap();
    zip.finish().unwrap();
    w.go("Files");
    w.go("Show backups");
    let of_world = w.like("Restore Valley, ");
    w.click(&of_world);
    assert!(w.sees("beside the ones you have"));
    w.go("Restore it");
    assert!(w.play().join("saves/Valley/level.dat").is_file());

    w.go("Show backups");
    let of_profile = w.like("Restore Default, ");
    w.click(&of_profile);
    w.click("In a new profile");
    w.click("Restore it");
    assert_eq!(profiles(&w).len(), 2);
    w.go("Files");
    w.go("Show backups");
    let gone = w.like("Delete Default, ");
    w.click(&gone);
    w.go("Delete it");
    assert!(backups(&w).is_empty(), "{:?}", backups(&w));

    w.go("Keep 30");
    assert_eq!(
        w.desk.library.data()["settings"].field("keep"),
        Value::from(30.)
    );
    w.go("Keep all");
    assert_eq!(
        w.desk.library.data()["settings"].field("keep"),
        Value::from(0.)
    );
}

#[test]
fn a_profile_is_shared_and_added_on_another_computer() {
    let here = tempfile::tempdir().unwrap();
    let there = tempfile::tempdir().unwrap();
    crate::library::plugin(here.path(), "own", "glow", "Glow");
    let mut w = Walk::new(here.path(), "kestrel");
    let mut other = Walk::new(there.path(), "kestrel");
    w.click("Plugins");
    w.click("Glow, off");
    w.click("Profiles");
    w.click("Open Default");
    w.click("Rename");
    w.write("Bed Wars");
    w.click("Rename it");
    w.click("Share this profile");
    assert!(w.sees("Share Bed Wars") && w.sees("server addresses"));
    w.click("HUD, on");
    let (name, bytes) = w.save("Save file");
    assert_eq!(name, "Bed Wars.kprofile");
    let file = there.path().join("Bed Wars.kprofile");
    fs::write(&file, &bytes).unwrap();

    other.click("Profiles");
    assert_eq!(other.click("Add a profile from a file"), [Ask::PickShared]);
    let work = other.desk.dropped(&file).unwrap();
    assert_eq!(work, Work::Read(file.clone()));
    other.run(vec![Ask::Do(work)]);
    assert!(other.sees("Add Bed Wars?") && other.sees("1 plugin is missing"));
    assert!(!other.has("HUD, on"));
    other.click("Cancel");
    assert_eq!(profiles(&other), ["Default*"]);
    let work = other.desk.dropped(&file).unwrap();
    other.run(vec![Ask::Do(work)]);
    other.click("Add as a new profile");
    assert_eq!(profiles(&other), ["Default", "Bed Wars*"]);

    // A damaged file, and one that is something else.
    for bad in [&bytes[..bytes.len() / 2], b"hello"] {
        fs::write(&file, bad).unwrap();
        let work = other.desk.dropped(&file).unwrap();
        other.run(vec![Ask::Do(work)]);
        assert!(other.sees("This file can't be added"));
        other.click("OK");
        assert_eq!(profiles(&other).len(), 2);
    }
}

#[test]
fn a_theme_is_shared_as_a_file() {
    let here = tempfile::tempdir().unwrap();
    let there = tempfile::tempdir().unwrap();
    let mut w = Walk::new(here.path(), "kestrel");
    let id = themes::copy(here.path(), "kestrel").unwrap();
    w.desk.reload();
    w.wait();
    w.click("Settings");
    w.click("Theme settings");
    assert!(!w.has("Share Kestrel"));
    let share = format!("Share {}", themes::name(&id));
    let (name, bytes) = w.save(&share);
    let file = there.path().join(&name);
    fs::write(&file, bytes).unwrap();
    let mut other = Walk::new(there.path(), "kestrel");
    let work = other.desk.dropped(&file).unwrap();
    other.run(vec![Ask::Do(work)]);
    assert!(other.sees("can't run anything") && !other.has("Add as a new profile"));
    other.click("Add theme");
    assert!(
        other.has(&format!("Use {}", themes::name(&id))),
        "{:?}",
        other.controls()
    );
}

#[test]
fn dropped_files_go_where_they_belong() {
    let dir = tempfile::tempdir().unwrap();
    let from = tempfile::tempdir().unwrap();
    world(&from.path().join("Valley"), "Valley");
    pack(&from.path().join("Soft"), 1);
    pack(&from.path().join("Later"), 8);
    put(&from.path().join("notes.txt"), "hello");
    let mut w = Walk::new(dir.path(), "kestrel");
    for (name, says) in [
        ("Valley", "in your worlds"),
        ("Soft", "in your resource packs"),
        ("Later", "another version"),
        ("notes.txt", "doesn't know what to do"),
    ] {
        let work = w.desk.dropped(&from.path().join(name)).unwrap();
        w.run(vec![Ask::Do(work)]);
        assert!(w.desk.notice.contains(says), "{}", w.desk.notice);
        assert!(w.sees(says));
    }
    assert!(w.play().join("saves/Valley/level.dat").is_file());
    assert!(w.play().join("resourcepacks/Soft").is_dir());
    assert!(w.play().join("resourcepacks/Later").is_dir());
    assert!(from.path().join("Valley/level.dat").is_file());
}

#[test]
fn setup_and_dialogs_fit_at_each_size() {
    let dir = tempfile::tempdir().unwrap();
    let other = tempfile::tempdir().unwrap();
    game(other.path());
    for size in [[1920., 1080.], [1260., 790.], [720., 480.]] {
        let mut w = Walk::new(dir.path(), "kestrel");
        w.size = size;
        w.desk.library.saved.setup = true;
        w.desk.bring.machine = Some(machine(true));
        w.desk.refresh();
        for step in 0..5 {
            w.desk.ui.set_state("step", f64::from(step).into());
            w.wait();
            w.fits();
        }
        w.desk.library.saved.setup = false;
        w.desk.refresh();
        w.wait();
        w.go("Files");
        w.click("Import");
        w.fits();
        let work = w.desk.picked_folder(other.path());
        w.run(vec![Ask::Do(work)]);
        assert!(w.has("Copy these"));
        w.fits();
        w.desk.worked(Done::Shared(Box::new(Err("No.".into()))));
        w.wait();
        w.fits();
    }
}

#[test]
fn packs_come_from_modrinth_when_asked() {
    use crate::shop::tests::serve;
    let dir = tempfile::tempdir().unwrap();
    let mut w = Walk::new(dir.path(), "kestrel");
    serve("v1", "one", None);
    w.go("Files");
    w.go("Show resource packs");
    assert!(!w.sees("Someone"));
    w.go("Get more packs");
    assert!(w.sees("Calm colors") && w.sees("By Someone, 19.0 million downloads"));
    // What isn't an id never becomes part of an address.
    assert!(!w.has("Get No"));
    w.go("Get Soft");
    assert!(w.sees("Soft is in your resource packs") && w.sees("You have it"));
    assert!(w.play().join("resourcepacks/Soft.zip").is_file());
    serve("v2", "two", None);
    w.go("Update them");
    assert!(w.sees("1 pack is newer now"));
    w.click("Search Modrinth");
    w.write("nothing like it");
    w.desk.ui.press(Press::Enter);
    let asks = w.done();
    w.run(asks);
    assert!(w.sees("Nothing with that name"));
    w.go("Your packs");
    assert!(w.sees("Soft.zip") || w.sees("Soft"));
}

#[test]
fn servers_are_only_asked_when_the_player_wants_it() {
    use crate::ping::tests::{serve, status};
    let dir = tempfile::tempdir().unwrap();
    let mut w = Walk::new(dir.path(), "kestrel");
    let address = serve(status(r#"{"players":{"online":3,"max":20}}"#));
    let apply = |w: &mut Walk| {
        let args = ["Mine".into(), address.as_str().into()];
        w.desk.library.apply("server_add", &args).unwrap();
        w.desk.refresh();
    };
    apply(&mut w);
    w.go("Settings");
    w.go("Servers settings");
    assert!(w.sees("Mine") && !w.sees("playing, "));
    w.go("See who is playing");
    assert!(w.sees("3 of 20 playing, "));
}

#[test]
fn text_grows_as_far_as_the_window_has_room() {
    let dir = tempfile::tempdir().unwrap();
    let mut w = Walk::new(dir.path(), "kestrel");
    w.go("Settings");
    w.click("Largest text");
    let [x, y] = w.desk.window.least.map(|n| n as f32);
    let large = |by: f32, dpi: f32| {
        let size = [x, y].map(|n| (n * by * dpi).ceil() as u32);
        w.desk.larger(size, dpi)
    };
    assert_eq!(
        [large(3., 1.), large(3., 2.), large(0.5, 1.)],
        [1.5, 1.5, 1.]
    );
    assert!((large(1.2, 1.) - 1.2).abs() < 0.01);
}

#[test]
fn another_language_changes_what_shows_and_not_what_people_named() {
    let dir = tempfile::tempdir().unwrap();
    let mut w = Walk::new(dir.path(), "kestrel");
    w.desk
        .library
        .apply("profile_add", &["Home".into()])
        .unwrap();
    w.go("Settings");
    w.click("Language, English");
    w.click("Deutsch");
    let german = kestrel_interface::Words::of("de").unwrap();
    let home = german.say(&"Home".into());
    assert_ne!(&*home, "Home");
    assert!(w.sees(&german.say(&"When the game starts".into())));
    assert_eq!(&*w.desk.ui.state("tab").text(), "General");
    // It is kept, and English comes back.
    assert_eq!(w.desk.library.saved.language, "de");
    let line = format!("{}, Deutsch", german.say(&"Language".into()));
    w.click(&line);
    w.click("English");
    assert!(w.sees("When the game starts"));
    let odd = w
        .desk
        .library
        .apply("setting", &["language".into(), "xx".into()]);
    assert!(odd.is_err());
}
