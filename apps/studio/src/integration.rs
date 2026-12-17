//! Exercise actual native controllers in isolation. Never create a desktop window.
use super::*;
use tempfile::TempDir;

fn setup() -> (TempDir, Studio, Canvas) {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    for (file, entry) in [("fps", "fps"), ("keystrokes", "keys")] {
        let guest = wat::parse_str(format!(
            "(module (func (export \"kestrel_{entry}_v1\") (param i32) (result i32) local.get 0))"
        ))
        .unwrap();
        std::fs::write(dir.join(format!("{file}.wasm")), guest).unwrap();
    }
    let mut studio = Studio::open(dir, dir).unwrap();
    let mut c = Canvas::new();
    c.reset(1320, 790);
    studio.draw(&mut c);
    assert_eq!(studio.signals.available(), [true, true]);
    (tmp, studio, c)
}

#[test]
fn drag_resize_and_undo_are_gestures() {
    let (_tmp, mut s, mut c) = setup();
    let old = s.snapshot();
    s.pointer([406., 300.], true);
    for n in 1..26 {
        s.pointer([406. + n as f32, 300.], true);
        s.draw(&mut c)
    }
    s.pointer([431., 300.], false);
    assert_eq!(s.editor.style("keystrokes", false).x, 411.);
    s.command(Command::Undo).unwrap();
    assert_eq!(s.snapshot(), old);
    s.command(Command::Redo).unwrap();
    s.draw(&mut c);
    let [x, y, w, h] = s.bounds[1];
    let start = [x + w + 6., y + h + 6.];
    let old = s.snapshot();
    s.pointer(start, true);
    for n in 1..26 {
        s.pointer([start[0] + n as f32, start[1]], true)
    }
    s.pointer(start, false);
    assert!(s.editor.style("keystrokes", false).scale > 1.1);
    s.command(Command::Undo).unwrap();
    assert_eq!(s.snapshot(), old);
}
#[test]
fn data_survives_profile_switch_and_failed_edits() {
    let (tmp, mut s, _c) = setup();
    s.command(Command::Set("x", "511px".into())).unwrap();
    s.command(Command::Toggle("fps")).unwrap();
    s.command(Command::Undo).unwrap();
    assert!(s.visible[0]);
    assert!(s.editor.edit("#fps { x: ").is_err());
    assert!(s.choose(2).is_err());
    assert!(s.save().is_err());
    s.editor.discard_draft();
    s.choose(2).unwrap();
    assert_eq!(s.visible, [true, false]);
    s.command(Command::Reset).unwrap();
    assert_eq!(s.visible, [true, false]);
    s.choose(1).unwrap();
    let fresh = Studio::open(tmp.path(), tmp.path()).unwrap();
    assert_eq!(fresh.editor.style("keystrokes", false).x, 511.);
    assert_eq!(fresh.visible, [true, true])
}
#[test]
fn profile_coordinates_survive_temporary_resizes() {
    let (_tmp, mut s, mut c) = setup();
    s.command(Command::Set("x", "950px".into())).unwrap();
    let saved = s.snapshot();
    c.reset(740, 500);
    s.draw(&mut c);
    assert!(s.bounds[1][0] < 740.);
    c.reset(1320, 790);
    s.draw(&mut c);
    assert_eq!(s.bounds[1][0], 950.);
    assert_eq!(s.snapshot(), saved);
}
#[test]
fn missing_plugin_and_preview_recovery() {
    let (tmp, mut s, mut c) = setup();
    s.focus(true);
    s.mode(false);
    s.signals.input.actions = 31;
    s.focus(false);
    assert_eq!(s.signals.input.actions, 0);
    s.pointer([80., 750.], true);
    assert!(s.edit);
    std::fs::remove_file(tmp.path().join("fps.wasm")).unwrap();
    s.restart();
    s.draw(&mut c);
    assert_eq!(s.signals.available(), [false, true]);
    assert_eq!(s.bounds[0], [0.; 4]);
    assert!(s.bounds[1][2] > 0.);
}

#[test]
#[ignore = "requires a wgpu adapter, run with --ignored"]
fn gpu_rounded_gradient_stroke_shadow_and_incremental_uploads() {
    let mut gpu = capture::Offscreen::new().unwrap();
    let mut c = Canvas::new();
    let mut editor = Editor::new(
        "#fps {
      background: linear-gradient(90deg, #ff0000, #0000ff);
      border-radius: 24px 0 0 0;
      border: 3px solid #00ff00;
      box-shadow: 5px 6px 4px #ffffff;
      opacity: 1;
    }",
    )
    .unwrap();
    let draw = |c: &mut Canvas, e: &Editor| {
        c.reset(127, 90); // deliberately exercise non-aligned copy stride
        c.styled_box([10., 10., 90., 50.], e.style("fps", false));
        c.rect([115., 12., 6., 5.], 0., [123, 45, 67, 255]);
    };
    draw(&mut c, &editor);
    let (first, stats) = gpu.readback(&c).unwrap();
    assert_eq!(
        (stats.instances, stats.draws, stats.uploaded_bytes),
        (3, 1, 192)
    );
    let px = |x: usize, y: usize| &first[4 * (y * 127 + x)..4 * (y * 127 + x) + 3];
    assert_eq!(px(11, 11), &[0, 0, 0]);
    assert_eq!(px(98, 11), &[0, 255, 0]);
    assert!(px(16, 38)[0] > 220 && px(16, 38)[2] < 30);
    assert!(px(94, 38)[2] > 220 && px(94, 38)[0] < 30);
    assert!(px(55, 63)[0] > px(55, 66)[0] && px(55, 66)[0] > px(55, 70)[0]);
    let (second, stats) = gpu.readback(&c).unwrap();
    assert_eq!(first, second);
    assert_eq!(stats.uploaded_bytes, 0);
    editor.set("fps", false, "background", "#111111").unwrap();
    draw(&mut c, &editor);
    let (third, stats) = gpu.readback(&c).unwrap();
    assert_eq!(stats.uploaded_bytes, 64);
    assert_ne!(first, third);
    let mid = 4 * (35 * 127 + 55);
    assert_eq!(&third[mid..mid + 3], &[17, 17, 17]);
    c.reset(127, 90);
    let (clear, stats) = gpu.readback(&c).unwrap();
    assert_eq!((stats.draws, stats.uploaded_bytes), (0, 0));
    assert!(
        clear
            .as_chunks::<4>()
            .0
            .iter()
            .all(|p| *p == [0, 0, 0, 255])
    );
    draw(&mut c, &editor);
    assert_eq!(gpu.readback(&c).unwrap().0, third);
}

#[test]
fn keyboard_modifiers_and_clicks_keep_edits_intentional() {
    let (_tmp, mut s, mut c) = setup();
    s.focus(true);
    s.keyboard(K::ShiftRight, true, false, None);
    s.keyboard(K::ArrowLeft, true, false, None);
    s.keyboard(K::ShiftRight, false, false, None);
    assert!(s.edit);
    assert_eq!(s.editor.style("keystrokes", false).x, 376.);
    s.command(Command::Set("x", "958px".into())).unwrap();
    c.reset(770, 500);
    s.draw(&mut c);
    let [x, y, ..] = s.bounds[1];
    s.pointer([x + 75., y + 24.], true);
    s.pointer([x + 75., y + 24.], false);
    assert_eq!(s.editor.style("keystrokes", false).x, 958.);
    s.keyboard(K::ShiftRight, true, false, None);
    s.keyboard(K::ShiftRight, false, false, None);
    assert!(!s.edit);
    s.keyboard(K::KeyW, true, false, Some("w"));
    assert_eq!(s.signals.input.actions, 1);
    s.focus(false);
    s.keyboard(K::KeyS, true, false, Some("s"));
    assert_eq!(s.signals.input.actions, 0);
}

#[test]
fn rejected_profile_switch_leaves_selection_and_disk_unchanged() {
    let (tmp, mut studio, _) = setup();
    let invalid = studio.store.create("Broken", "#bad { invalid }").unwrap();
    studio.store.save().unwrap();
    let before = std::fs::read(tmp.path().join("profiles.json")).unwrap();
    studio.command(Command::Set("x", "525px".into())).unwrap();
    let prior = studio.snapshot();
    assert!(studio.choose(invalid).is_err());
    assert_eq!(studio.snapshot(), prior);
    assert_eq!(studio.store.selected().id, 1);
    assert_eq!(
        std::fs::read(tmp.path().join("profiles.json")).unwrap(),
        before
    );
}
fn chord(s: &mut Studio, k: K) {
    s.keyboard(K::ControlLeft, true, false, None);
    s.keyboard(k, true, false, None);
    s.keyboard(k, false, false, None);
    s.keyboard(K::ControlLeft, false, false, None);
}
#[test]
fn kss_replacement_discards_prefix_and_commits_as_one_edit() {
    let (_tmp, mut s, _) = setup();
    s.focus(true);
    s.command(Command::Code(true)).unwrap();
    let initial = s.snapshot();
    for valid in [false, true] {
        chord(&mut s, K::KeyA);
        for ch in "#fps { x:320px; } #keystrokes { background:#000;".chars() {
            s.keyboard(K::F24, true, false, Some(&ch.to_string()));
        }
        if valid {
            s.keyboard(K::BracketRight, true, false, Some("}"));
            assert!(s.editor.diagnostic().is_none());
            assert_eq!(s.editor.style("fps", false).x, 320.);
            chord(&mut s, K::KeyZ);
        } else {
            assert!(s.editor.diagnostic().is_some());
            assert!(s.save().is_err());
            s.keyboard(K::Escape, true, false, None);
        }
        assert_eq!(s.snapshot(), initial);
    }
}

#[test]
fn fitted_edits_follow_the_screen_and_remain_relative_after_reload() {
    let (tmp, mut s, mut c) = setup();
    s.focus(true);
    s.command(Command::Select("fps")).unwrap();
    s.command(Command::Set("x", "924px".into())).unwrap();
    s.draw(&mut c);
    c.reset(900, 640);
    s.draw(&mut c);
    let initial = s.bounds[0];
    let grip = resize_grip(initial, s.screen);
    assert!(grip[0] + grip[2] < 900.);
    s.keyboard(K::ShiftLeft, true, false, None);
    s.keyboard(K::ArrowLeft, true, false, None);
    s.keyboard(K::ShiftLeft, false, false, None);
    s.draw(&mut c);
    assert_eq!(s.bounds[0][0], initial[0] - 10.);
    s.keyboard(K::ArrowLeft, true, false, None);
    s.draw(&mut c);
    assert_eq!(s.bounds[0][0], initial[0] - 11.);
    chord(&mut s, K::KeyS);
    assert!(s.edit);
    let mut s = Studio::open(tmp.path(), tmp.path()).unwrap();
    s.draw(&mut c);
    assert_eq!(s.bounds[0][0], initial[0] - 11.);
    c.reset(1320, 790);
    s.draw(&mut c);
    assert_eq!(s.bounds[0][0], 913.);
}
