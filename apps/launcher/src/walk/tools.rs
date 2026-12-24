//! Adding, trying and making plugins, and arranging a shader pack's settings.
use super::{Ask, Desk, Press, Walk};
use std::{fs, path::Path};

/// A plugin that shows a line, and sets the zoom.
fn made(version: &str, reads: &str, changes: &str, line: &str) -> Vec<u8> {
    let about = format!(
        r#"{{"id":"glow","name":"Glow","note":"Says something.","group":"Tests","version":"{version}","author":"Robin","reads":[{reads}],"changes":[{changes}]}}"#
    )
    .replace('"', "\\22");
    let text = format!("row\\tGlow\\t{line}\\nset\\tzoom\\t4");
    let long = "row\tGlow\t\nset\tzoom\t4".len() + line.len();
    wat::parse_str(format!(
        r#"(module (memory (export "memory") 1 4) (@custom "kestrel" "{about}")
          (data (i32.const 9000) "{text}")
          (func (export "kestrel_input_v2") (result i32) i32.const 0)
          (func (export "kestrel_update_v2") (param i32) (result i64)
            (i64.const {})))"#,
        (9000u64 << 32) | long as u64
    ))
    .unwrap()
}
fn write(file: &Path, bytes: &[u8]) {
    fs::write(file, bytes).unwrap();
}

#[test]
fn a_dropped_plugin_is_shown_before_it_is_added() {
    let dir = tempfile::tempdir().unwrap();
    let from = tempfile::tempdir().unwrap();
    let file = from.path().join("glow.wasm");
    write(&file, &made("0.1.0", r#""player""#, r#""zoom""#, "one"));
    let mut w = Walk::new(dir.path(), "kestrel");
    assert!(w.desk.dropped(&file).is_none());
    w.wait();
    assert!(w.sees("Add Glow?") && w.sees("Version 0.1.0 by Robin") && w.sees("your position"));
    w.click("Don't add it");
    assert!(w.desk.library.active_plugins().is_empty() && !w.sees("Add Glow?"));
    w.desk.dropped(&file);
    w.wait();
    w.click("Add and turn on");
    assert_eq!(w.desk.library.active_plugins(), ["glow"]);

    write(
        &file,
        &made("0.2.0", r#""player", "server""#, r#""zoom""#, "two"),
    );
    w.desk.dropped(&file);
    w.wait();
    assert!(w.sees("Update Glow?") && w.sees("You have 0.1.0") && w.sees("see or change more"));
    w.click("Update and turn on");
    w.click("Plugins");
    w.click("Open Glow");
    w.click("Versions, closed");
    assert!(w.sees("Version 0.2.0") && w.sees("Version 0.1.0") && w.sees("In use"));
    let back = w
        .controls()
        .into_iter()
        .find(|c| c.starts_with("Go back to"));
    w.click(&back.unwrap());
    let again = Desk::open(dir.path()).unwrap();
    let versions = again.library.data()["versions"].clone();
    let names: Vec<_> = versions.list().iter().map(|v| v.field("name")).collect();
    assert_eq!(names, ["Version 0.1.0".into(), "Version 0.2.0".into()]);

    write(&file, b"hello");
    w.desk.dropped(&file);
    w.wait();
    assert!(w.sees("This plugin can't be added") && w.sees("Nothing was added"));
    w.click("OK");
    assert_eq!(w.desk.library.active_plugins(), ["glow"]);
}

#[test]
fn a_theme_without_the_question_still_adds_plugins() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("glow.wasm");
    write(&file, &made("", "", "", "one"));
    let mut w = Walk::new(dir.path(), "classic");
    w.desk.dropped(&file);
    w.wait();
    assert_eq!(w.desk.library.active_plugins(), ["glow"]);
    write(&file, b"hello");
    w.desk.dropped(&file);
    assert!(w.desk.notice.contains("glow.wasm can't be added"));
}

#[test]
fn a_plugin_is_tried_while_it_is_made() {
    let dir = tempfile::tempdir().unwrap();
    let from = tempfile::tempdir().unwrap();
    let file = from.path().join("glow.wasm");
    let mut w = Walk::new(dir.path(), "kestrel");
    w.click("Plugins");
    w.click("Make");
    assert_eq!(w.click("Choose the plugin you are making"), [Ask::PickOwn]);
    let asks = w.desk.make(&file);
    let [Ask::Try(stop)] = &asks[..] else {
        panic!("{asks:?}")
    };
    let turn = |w: &mut Walk| {
        w.desk.try_out();
        w.desk.try_out();
        w.wait();
    };
    turn(&mut w);
    assert!(w.sees("Waiting for the first build"));
    write(&file, &made("0.1.0", "", r#""zoom""#, "one"));
    turn(&mut w);
    assert!(w.sees("Loaded just now") && w.sees("Glow one") && w.sees("Changes zoom to 4"));
    assert_eq!(w.desk.library.active_plugins(), ["glow"]);
    w.click("Situation, Fighting");
    assert!(w.sees("Loaded glow 0.1.0"));

    // A mistake leaves the working build alone, here and in the folder.
    let kept = fs::read(dir.path().join("plugins/glow.wasm")).unwrap();
    write(&file, b"half a plugin");
    turn(&mut w);
    assert!(w.sees("The new build doesn't load") && w.sees("Glow one"));
    assert_eq!(
        fs::read(dir.path().join("plugins/glow.wasm")).unwrap(),
        kept
    );

    write(&file, &made("0.1.1", "", "", "again"));
    turn(&mut w);
    assert!(w.sees("Loaded, but one part is left out") && w.sees("Glow again"));
    assert!(w.sees("It sets zoom, which its description doesn't name."));
    assert!(!stop.0.load(std::sync::atomic::Ordering::Relaxed));
    w.click("Stop watching this plugin");
    assert!(stop.0.load(std::sync::atomic::Ordering::Relaxed));
    assert!(w.sees("Try a plugin while you write it"));
}

#[test]
fn settings_of_a_pack_are_arranged() {
    let dir = tempfile::tempdir().unwrap();
    let mut w = Walk::new(dir.path(), "kestrel");
    w.click("Plugins");
    w.click("Make");
    w.click("New pack");
    assert!(w.sees("My look") && w.sees("What players see"));
    w.click("Add a page");
    w.desk.ui.insert("Weather");
    w.wait();
    w.click("Add it");
    assert!(w.sees("This page is empty"));
    w.click("Add a setting");
    w.click("Label");
    w.write("Rain on glass");
    w.desk.ui.press(Press::Enter);
    w.done();
    w.click("Add a setting");
    w.click("Label");
    w.write("Clouds");
    // Leaving the field for another one keeps what was typed.
    w.click("Kind, Slider");
    assert!(w.sees("Slider, 0 to 100") && w.has("Clouds"));
    // Moving with the keyboard, the way a carried setting moves too.
    w.click("Rain on glass, on");
    w.click("Kind, Choice");
    w.click("Choices, with commas between them");
    w.write("Few, Many");
    w.desk.ui.press(Press::Enter);
    w.done();
    assert!(w.sees("Choice, Few, Many"));
    w.click("Clouds, Many");
    w.click("Back to the packs");
    assert!(w.sees("Leave without saving?"));
    w.click("Keep designing");
    w.click("Save the settings");
    w.click("Back to the packs");
    w.click("Open My look");
    let file = w
        .desk
        .library
        .play_folder()
        .join("shaders/my-look/pack.json");
    let doc: serde_json::Value = serde_json::from_slice(&fs::read(file).unwrap()).unwrap();
    let page = doc["pages"].as_array().unwrap().last().unwrap();
    assert_eq!(page["label"], "Weather");
    assert_eq!(page["controls"][0]["default"], false);
    assert_eq!(page["controls"][1]["default"], "Many");
    for size in [[1920., 1080.], [1260., 790.], [720., 480.]] {
        w.size = size;
        w.wait();
        for (name, _, a) in w.desk.ui.controls() {
            assert!(
                a.w > 0. && a.x >= -1. && a.x + a.w <= size[0] + 1.,
                "{name} at {size:?}: {a:?}"
            );
        }
    }
}
