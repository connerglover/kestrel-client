//! Exercise actual native controllers in isolation. Never create a desktop window.
use super::*;
use tempfile::TempDir;

fn setup() -> (TempDir, Studio, Canvas) {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    for (index, file) in ["fps", "keystrokes"].into_iter().enumerate() {
        let guest = signals::fixture(index);
        std::fs::write(dir.join(format!("{file}.wasm")), guest).unwrap();
    }
    let mut studio = Studio::open(dir, dir).unwrap();
    let mut c = Canvas::new();
    c.reset(1320, 790);
    studio.draw(&mut c);
    assert_eq!(studio.signals.available(), [true, true]);
    (tmp, studio, c)
}

fn fps_package(body: &str) -> Vec<u8> {
    use kestrel_runtime::package::*;
    let module = wat::parse_str(format!(
        r#"(module (func (export "kestrel_fps_v1") (param i32) (result i32) {body}))"#
    ))
    .unwrap();
    encode(
        &Metadata {
            id: "test.display".into(),
            name: "Test".into(),
            publisher: "Local".into(),
            version: "1.0.0".into(),
            sdk_version: SDK_VERSION.into(),
            host_requirement: format!("={HOST_VERSION}"),
        },
        &module,
    )
    .unwrap()
}

#[test]
fn emergency_shortcut_retires_workers_grants_and_unsent_prompts() {
    use kestrel_policy::{Acknowledgment, CONFIRMATION, Choice, Installation, Operation, Status};
    use kestrel_store::LockdownState;
    let (tmp, mut s, mut canvas) = setup();
    let path = tmp.path().join("profiles.json");
    let profiles = std::fs::read(&path).unwrap();
    s.bind_installation(Session::at(tmp.path()));
    s.focus(true);
    let bytes = fps_package("i32.const 77");
    let guest = kestrel_runtime::package::inspect(&bytes).unwrap();
    s.activate_fps_package(&guest, guest.package_sha256())
        .unwrap();
    s.prepare_fps_capture().unwrap();
    let now = Instant::now();
    let acknowledgment = Acknowledgment {
        reached_end: true,
        device_and_data: true,
        privacy_and_account: true,
        emergency_lockdown: true,
    };
    s.broker
        .enable_expert(acknowledgment, CONFIRMATION)
        .unwrap();
    let op = Operation::ReadLocalMediaTitle;
    let mut live = None;
    for plugin in [1, 2] {
        let install = Installation {
            plugin,
            generation: 1,
            package_digest: [1; 32],
            publisher_digest: [2; 32],
        };
        let key = s.broker.activate(install, vec![op.clone()], now).unwrap();
        let Status::Pending(id) = s.broker.request(key, op.clone(), now).unwrap() else {
            panic!("missing permission prompt")
        };
        if plugin == 1 {
            s.broker.decide(id, Choice::AllowAlways, now).unwrap();
            live = Some(s.broker.consume(key, id, &op, now).unwrap());
        }
    }
    let live = live.unwrap();
    assert!(live.is_live(now));
    assert_eq!(s.broker.pending(now).count(), 1);
    assert_eq!(s.broker.grants().count(), 1);
    s.mode(false);
    s.keyboard(K::KeyW, true, false, Some("w"));
    for _ in 0..24 {
        s.presented();
        s.signals.update();
    }
    assert!(s.signals.session_active());
    assert!(s.signals.input.actions != 0);
    s.keyboard(K::ShiftRight, true, false, None);
    chord(&mut s, K::F12);
    s.keyboard(K::ShiftRight, false, false, None);
    assert!(s.locked() && s.edit && !s.local_only);
    assert!(!live.is_live(now));
    assert_eq!(s.broker.pending(now).count(), 0);
    assert_eq!(s.broker.grants().count(), 0);
    assert_eq!(
        s.broker.enable_expert(acknowledgment, CONFIRMATION),
        Err(kestrel_policy::Error::Locked)
    );
    assert_eq!(s.signals.input.actions, 0);
    let marker = LockdownState::read(tmp.path()).unwrap();
    assert!(marker.locked());
    LockdownState::release(tmp.path(), marker.generation()).unwrap();
    s.restart();
    assert!(s.choose(2).is_err());
    assert!(
        s.activate_fps_package(&guest, guest.package_sha256())
            .is_err()
    );
    for clean in [true, false] {
        canvas.reset(1320, 790);
        if clean {
            s.draw_clean_capture(&mut canvas, None)
        } else {
            s.draw(&mut canvas)
        }
        assert_eq!(s.bounds, [[0.; 4]; 2]);
        assert_eq!(s.signals.available(), [false, false]);
        assert_eq!(s.signals.fps, None);
    }
    assert_eq!(std::fs::read(path).unwrap(), profiles);
    let fresh = Studio::open(tmp.path(), tmp.path()).unwrap();
    assert_eq!(fresh.signals.available(), [true, true]);
    assert!(!fresh.signals.session_active());
}

#[test]
fn lockdown_freezes_an_invalid_draft_even_if_persistence_fails() {
    let (tmp, mut s, _) = setup();
    s.bind_installation(Session::at(tmp.path()));
    s.focus(true);
    s.code = true;
    assert!(s.editor.edit("#fps {").is_err());
    let marker = tmp.path().join("kestrel-lockdown.json");
    std::fs::write(&marker, "malformed").unwrap();
    s.keyboard(K::ControlRight, true, false, None);
    s.keyboard(K::ShiftLeft, true, false, None);
    tap(&mut s, K::F12);
    assert!(s.locked() && s.local_only);
    assert!(s.command(Command::Reset).is_err());
    s.pointer([70., 150.], true);
    tap(&mut s, K::ArrowLeft);
    assert_eq!(s.editor.draft(), "#fps {");
    assert_eq!(std::fs::read_to_string(marker).unwrap(), "malformed");
    let mut recovery = Studio::recovery().unwrap();
    assert!(recovery.locked());
    assert!(recovery.store.save().is_err());
}

#[test]
fn capture_rechecks_lockdown_without_a_running_window() {
    let (tmp, mut s, _) = setup();
    let bytes = fps_package("i32.const 77");
    let guest = kestrel_runtime::package::inspect(&bytes).unwrap();
    let session = Session::at(tmp.path());
    s.bind_installation(session.clone());
    s.activate_fps_package(&guest, guest.package_sha256())
        .unwrap();
    session.engage().unwrap();
    assert!(s.prepare_fps_capture().is_err());
    assert!(s.locked());
    assert!(!s.signals.session_active());
}

#[test]
fn safe_mode_keeps_guests_disabled_while_recovering_profiles() {
    let (tmp, normal, mut canvas) = setup();
    let root = tmp.path();
    let path = root.join("profiles.json");
    let original = std::fs::read(&path).unwrap();
    drop(normal);

    let mut studio = Studio::open_safe_mode(root).unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), original);
    assert_eq!(studio.visible, [true, true]);
    let bytes = fps_package("i32.const 77");
    let package = kestrel_runtime::package::inspect(&bytes).unwrap();
    for profile in [1, 2, 1] {
        studio.choose(profile).unwrap();
        for command in [
            Command::Toggle("fps"),
            Command::Undo,
            Command::Redo,
            Command::Select("fps"),
            Command::Reset,
        ] {
            studio.command(command).unwrap();
            studio.draw(&mut canvas);
            assert_eq!(studio.signals.available(), [false, false]);
            assert_eq!(studio.signals.fps, None);
            assert_eq!(studio.signals.keys, None);
        }
        let error = studio
            .activate_fps_package(&package, package.package_sha256())
            .unwrap_err();
        assert_eq!(error.to_string(), "FPS packages are disabled in safe mode");
        assert!(!studio.signals.session_active());
    }
    let recovered = format!("{DEFAULT}\n/* recovered */");
    studio.editor.edit(&recovered).unwrap();
    studio.command(Command::Toggle("keystrokes")).unwrap();
    studio.command(Command::Save).unwrap();
    let store = Store::open(root).unwrap();
    assert_eq!(store.selected().kss, recovered);
    assert_eq!(store.selected().references.plugins, ["fps"]);
    assert_eq!(
        Studio::open(root, root).unwrap().signals.available(),
        [true, false]
    );
}

#[test]
fn safe_mode_does_not_write_on_fresh_entry_or_invalid_style() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("profiles.json");
    let mut studio = Studio::open_safe_mode(tmp.path()).unwrap();
    assert!(!path.exists());
    studio.save().unwrap();
    let mut store = Store::open(tmp.path()).unwrap();
    assert_eq!(store.selected().name, "Competitive");
    store.set_kss(1, "#fps {").unwrap();
    store.save().unwrap();
    let invalid = std::fs::read(&path).unwrap();
    assert!(Studio::open_safe_mode(tmp.path()).is_err());
    assert_eq!(std::fs::read(&path).unwrap(), invalid);
}

#[test]
fn duplicated_profile_survives_selection_and_independent_edits() {
    let (tmp, mut original, _) = setup();
    let mut external = Store::open(tmp.path()).unwrap();
    let id = external
        .save_changes(|draft| draft.duplicate(1, "Practice", None))
        .unwrap();
    assert!(original.save().is_err());
    let mut fresh = Studio::open(tmp.path(), tmp.path()).unwrap();
    assert_eq!(fresh.store.selected().id, 1);
    fresh.choose(id).unwrap();
    assert_eq!(fresh.visible, [true, true]);
    fresh.command(Command::Toggle("keystrokes")).unwrap();
    fresh.choose(1).unwrap();
    assert_eq!(fresh.visible, [true, true]);
    fresh.choose(id).unwrap();
    drop(fresh);
    let reopened = Studio::open(tmp.path(), tmp.path()).unwrap();
    assert_eq!(reopened.store.selected().name, "Practice");
    assert_eq!(reopened.visible, [true, false]);
}

#[test]
fn explicit_fps_grant_expires_on_hide_or_profile_change() {
    let (tmp, mut s, _) = setup();
    let bytes = fps_package("i32.const 77");
    let plugin = kestrel_runtime::package::inspect(&bytes).unwrap();
    let digest = plugin.package_sha256();
    s.activate_fps_package(&plugin, digest).unwrap();
    assert!(s.activate_fps_package(&plugin, [0; 32]).is_err());
    s.command(Command::Toggle("keystrokes")).unwrap();
    s.prepare_fps_capture().unwrap();
    assert_eq!(s.signals.fps, Some(77));
    s.command(Command::Toggle("fps")).unwrap();
    assert!(!s.signals.session_active());
    assert!(s.activate_fps_package(&plugin, digest).is_err());
    s.command(Command::Undo).unwrap();
    assert!(!s.signals.session_active());
    s.activate_fps_package(&plugin, digest).unwrap();
    s.choose(2).unwrap();
    assert!(!s.signals.session_active());
    s.choose(1).unwrap();
    assert!(!s.signals.session_active());
    assert!(
        !Studio::open(tmp.path(), tmp.path())
            .unwrap()
            .signals
            .session_active()
    );
}

#[test]
fn trap_reverts_to_bundled_fps_and_substituted_keys_are_never_loaded() {
    let (tmp, mut s, _) = setup();
    let replacement = wat::parse_str(
        r#"(module (func (export "kestrel_keys_v1") (param i32) (result i32) i32.const 1))"#,
    )
    .unwrap();
    std::fs::write(tmp.path().join("keystrokes.wasm"), replacement).unwrap();
    s.restart();
    assert_eq!(s.signals.available(), [true, false]);
    let bytes = fps_package("unreachable");
    let package = kestrel_runtime::package::inspect(&bytes).unwrap();
    s.activate_fps_package(&package, package.package_sha256())
        .unwrap();
    assert!(s.prepare_fps_capture().is_err());
    assert!(!s.signals.session_active());
    s.signals.input.fps = 123;
    let deadline = Instant::now() + Duration::from_secs(3);
    while s.signals.fps != Some(123) && Instant::now() < deadline {
        s.signals.update();
        std::thread::sleep(Duration::from_millis(2));
    }
    assert_eq!(s.signals.fps, Some(123));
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
#[ignore = "requires a wgpu adapter, run with --ignored"]
fn gpu_background_fit_alpha_corners_and_replacement() {
    use kestrel_runtime::theme::HudImage;
    use kestrel_styles::BackgroundSize::*;
    use std::sync::Arc;
    let mut gpu = capture::Offscreen::new().unwrap();
    let mut canvas = Canvas::new();
    let first = Arc::new(HudImage {
        size: [4, 1],
        rgba: vec![
            255, 0, 0, 255, 0, 255, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255,
        ],
    });
    let second = Arc::new(HudImage {
        size: [1, 1],
        rgba: vec![255, 0, 0, 128],
    });
    let draw = |canvas: &mut Canvas, second: &Arc<HudImage>| {
        canvas.reset(120, 24);
        canvas.images = [Some(first.clone()), Some(second.clone())];
        let style = Style {
            background_image: true,
            background: [0, 0, 255, 255],
            border_radius: 0.,
            opacity: 1.,
            ..Style::default()
        };
        for (i, fit) in [Cover, Contain, Stretch, Tile].into_iter().enumerate() {
            canvas.image_box(
                [i as f32 * 24., 0., 24., 24.],
                Style {
                    background_size: fit,
                    ..style
                },
                0,
            );
        }
        canvas.image_box(
            [96., 0., 24., 24.],
            Style {
                opacity: 0.5,
                border_radius: 10.,
                border: Some(kestrel_styles::Border {
                    width: 2.,
                    color: [0, 255, 0, 255],
                }),
                ..style
            },
            1,
        );
    };
    draw(&mut canvas, &second);
    let (image, stats) = gpu.readback(&canvas).unwrap();
    assert_eq!(
        (stats.draws, stats.instances, stats.image_bytes),
        (1, 5, 20)
    );
    let rgb = |x: usize, y: usize| &image[(y * 120 + x) * 4..][..3];
    assert_eq!(rgb(0, 12), [0, 255, 0]); // Cover crops to the center.
    assert_eq!(rgb(24, 1), [0, 0, 255]); // Contain exposes the base fill.
    assert_eq!(rgb(24, 12), [255, 0, 0]);
    assert_eq!(rgb(48, 1), [255, 0, 0]); // Stretch fills the box.
    for x in [72, 76, 80, 84, 88, 92] {
        assert_eq!(rgb(x, 6), [255, 0, 0]);
        assert_eq!(rgb(x + 3, 6), [0, 0, 255]);
    }
    assert_eq!(rgb(96, 0), [0, 0, 0]);
    // The sRGB target blends box opacity over black in linear light.
    // A half-transparent red image leaves [128,0,127] before this step.
    let over_black = |v: f32| {
        let linear = ((v / 255. + 0.055) / 1.055).powf(2.4) * (128. / 255.);
        (255. * (1.055 * linear.powf(1. / 2.4) - 0.055)).round() as u8
    };
    for (pixel, expected) in [
        (rgb(108, 0), [0, over_black(255.), 0]),
        (rgb(108, 12), [over_black(128.), 0, over_black(127.)]),
    ] {
        assert!(
            pixel.iter().zip(expected).all(|(a, b)| a.abs_diff(b) <= 1),
            "{pixel:?} != {expected:?}"
        );
    }
    draw(&mut canvas, &second);
    let (same, stats) = gpu.readback(&canvas).unwrap();
    assert_eq!(image, same);
    assert_eq!((stats.image_bytes, stats.uploaded_bytes), (0, 0));
    draw(
        &mut canvas,
        &Arc::new(HudImage {
            size: [1, 1],
            rgba: vec![255; 4],
        }),
    );
    let (changed, stats) = gpu.readback(&canvas).unwrap();
    assert_ne!(changed, image);
    assert_eq!((stats.image_bytes, stats.uploaded_bytes), (4, 0));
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
fn tap(s: &mut Studio, k: K) {
    s.keyboard(k, true, false, None);
    s.keyboard(k, false, false, None);
}

fn chord(s: &mut Studio, k: K) {
    s.keyboard(K::ControlLeft, true, false, None);
    tap(s, k);
    s.keyboard(K::ControlLeft, false, false, None);
}

#[test]
fn keyboard_redo_in_visual_editing_preserves_other_held_modifiers() {
    let (_tmp, mut s, _) = setup();
    s.focus(true);
    tap(&mut s, K::ArrowRight);
    let first = s.snapshot();
    tap(&mut s, K::ArrowRight);
    let second = s.snapshot();
    assert_ne!(first, second);

    s.keyboard(K::ControlLeft, true, false, None);
    s.keyboard(K::ControlRight, true, false, None);
    s.keyboard(K::ControlLeft, false, false, None);
    s.keyboard(K::KeyZ, true, false, None);
    s.keyboard(K::KeyZ, true, true, None);
    s.keyboard(K::KeyZ, false, false, None);
    assert_eq!(s.snapshot(), first);

    s.keyboard(K::ShiftLeft, true, false, None);
    s.keyboard(K::ShiftRight, true, false, None);
    s.keyboard(K::ShiftLeft, false, false, None);
    tap(&mut s, K::KeyZ);
    assert_eq!(s.snapshot(), second);
    s.keyboard(K::ControlRight, false, false, None);
    s.keyboard(K::ShiftRight, false, false, None);
    assert!(s.edit);

    chord(&mut s, K::KeyZ);
    assert_eq!(s.snapshot(), first);
    chord(&mut s, K::KeyY);
    assert_eq!(s.snapshot(), second);
    chord(&mut s, K::KeyZ);
    tap(&mut s, K::ArrowDown);
    let branch = s.snapshot();
    assert_ne!(branch, first);
    chord(&mut s, K::KeyY);
    assert_eq!(s.snapshot(), branch);
}

#[test]
fn keyboard_kss_redo_restores_valid_style_and_clears_replace_all() {
    let (_tmp, mut s, _) = setup();
    s.focus(true);
    s.command(Command::Code(true)).unwrap();
    let initial = s.snapshot();
    chord(&mut s, K::KeyA);
    s.keyboard(K::F24, true, false, Some("#fps { x: 320px; }"));
    let edited = s.snapshot();
    assert_eq!(s.editor.style("fps", false).x, 320.);
    chord(&mut s, K::KeyA);
    assert!(s.all);

    chord(&mut s, K::KeyZ);
    assert_eq!(s.snapshot(), initial);
    assert!(!s.all);
    s.keyboard(K::ShiftRight, true, false, None);
    chord(&mut s, K::KeyZ);
    s.keyboard(K::ShiftRight, false, false, None);
    assert_eq!(s.snapshot(), edited);
    assert_eq!(s.editor.diagnostic(), None);
    assert!(s.code && s.edit);
    chord(&mut s, K::KeyZ);
    chord(&mut s, K::KeyY);
    assert_eq!(s.snapshot(), edited);
}

#[test]
fn keyboard_focus_loss_finishes_valid_typing_and_cancels_held_keys() {
    let (_tmp, mut s, _) = setup();
    s.focus(true);
    s.command(Command::Code(true)).unwrap();
    chord(&mut s, K::KeyA);
    s.keyboard(K::F24, true, false, Some("#fps { x: 320px; }"));
    let before_blur = s.snapshot();
    s.keyboard(K::ShiftRight, true, false, None);
    s.keyboard(K::ControlLeft, true, false, None);
    s.focus(false);
    s.keyboard(K::KeyZ, true, false, None);
    s.focus(true);
    s.keyboard(K::ShiftRight, false, false, None);
    s.keyboard(K::F24, true, false, Some(" "));
    assert_ne!(s.snapshot(), before_blur);
    assert!(s.code && s.edit);
    chord(&mut s, K::KeyZ);
    assert_eq!(s.snapshot(), before_blur);

    tap(&mut s, K::Escape);
    s.keyboard(K::ShiftRight, true, false, None);
    s.keyboard(K::ControlLeft, true, false, None);
    s.focus(false);
    s.focus(true);
    s.keyboard(K::ShiftRight, false, false, None);
    let style = s.editor.style("keystrokes", false);
    tap(&mut s, K::ArrowRight);
    assert_eq!(s.editor.style("keystrokes", false).x, style.x + 1.);
    assert!(s.edit);
}

#[test]
fn keyboard_right_shift_tap_does_not_switch_modes_when_chorded() {
    let (_tmp, mut s, _) = setup();
    s.focus(true);
    s.keyboard(K::ControlLeft, true, false, None);
    tap(&mut s, K::ShiftRight);
    s.keyboard(K::ControlLeft, false, false, None);
    assert!(s.edit);

    s.keyboard(K::ShiftLeft, true, false, None);
    s.keyboard(K::ShiftRight, true, false, None);
    s.keyboard(K::ShiftLeft, false, false, None);
    let style = s.editor.style("keystrokes", false);
    tap(&mut s, K::ArrowRight);
    assert_eq!(s.editor.style("keystrokes", false).x, style.x + 10.);
    s.keyboard(K::ShiftRight, false, false, None);
    assert!(s.edit);

    s.keyboard(K::ShiftRight, true, false, None);
    s.focus(false);
    s.focus(true);
    s.keyboard(K::ShiftRight, false, false, None);
    assert!(s.edit);
    tap(&mut s, K::ShiftRight);
    assert!(!s.edit);
}

#[test]
fn keyboard_native_release_sync_and_control_navigation() {
    let (_tmp, mut s, _) = setup();
    s.focus(true);
    chord(&mut s, K::Tab);
    assert!(!s.panels.has_focus());
    s.keyboard(K::ShiftLeft, true, false, None);
    tap(&mut s, K::Tab);
    s.keyboard(K::ShiftLeft, false, false, None);
    assert!(s.panels.has_focus());
    chord(&mut s, K::Enter);
    assert!(s.edit);
    tap(&mut s, K::Enter);
    assert!(!s.edit);
    tap(&mut s, K::ShiftRight);

    s.keyboard(K::ControlLeft, true, false, None);
    s.keyboard(K::ShiftLeft, true, false, None);
    s.keyboard(K::ShiftRight, true, false, None);
    s.modifiers_changed(ModifiersState::SHIFT);
    let style = s.editor.style("keystrokes", false);
    tap(&mut s, K::ArrowRight);
    assert_eq!(s.editor.style("keystrokes", false).x, style.x + 10.);
    s.modifiers_changed(ModifiersState::empty());
    s.keyboard(K::ShiftLeft, false, false, None);
    tap(&mut s, K::ArrowRight);
    assert_eq!(s.editor.style("keystrokes", false).x, style.x + 11.);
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

#[test]
#[ignore = "requires a wgpu adapter, run with --ignored"]
fn gpu_scene_depth_cache_and_live_overlay() {
    use kestrel_scene::{
        gpu::{Camera, Renderer, Stats},
        mesh::mesh,
        stream::Ready,
    };
    let (_tmp, mut studio, mut canvas) = setup();
    let mut session = capture::Offscreen::new().unwrap();
    let mut scene = Renderer::new(session.device(), capture::FORMAT);
    let mut palette = [[0; 4]; 256];
    palette[1] = [254, 20, 10, 255];
    palette[2] = [10, 246, 30, 255];
    let batch = |region, revision, color| Ready {
        region,
        revision,
        mesh: mesh(&[color; 4096], &palette, [None; 6]),
    };
    let mut cache = kestrel_scene::cache::Cache::new(3, palette);
    for (region, color) in [
        ([0, 0, 0], 2),
        ([0, 0, 0], 1),
        ([0, 0, 2], 2),
        ([120, 0, 0], 1),
    ] {
        cache
            .insert(region, std::sync::Arc::new([color; 4096]))
            .unwrap();
    }
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut uploaded = 0;
    while cache.pending() > 0 {
        assert!(Instant::now() < deadline, "mesh worker timed out");
        if let Some(ready) = cache.try_recv() {
            uploaded += scene.upload(&ready).unwrap();
        } else {
            std::thread::yield_now();
        }
    }
    assert!(uploaded > 0);
    assert_eq!(scene.upload(&batch([0, 0, 0], 1, 2)), Ok(0));
    let mut malformed = batch([0, 0, 0], 5, 2);
    malformed.mesh.indices[0] = u16::MAX;
    assert_eq!(
        scene.upload(&malformed),
        Err(kestrel_scene::gpu::Error::Mesh)
    );
    // Custom triangular batches need two padding bytes for a mapped upload.
    let mut triangle = batch([7, 0, 0], 1, 2);
    triangle.mesh.indices.truncate(3);
    triangle.mesh.vertices.truncate(3);
    assert_eq!(scene.upload(&triangle), Ok(12 + 24 + 8));
    scene.remove(triangle.region);
    let camera = Camera {
        eye: [8., 8., -24.],
        yaw: std::f32::consts::PI,
        pitch: 0.,
        fov_y: 1.,
        near: 0.05,
        far: 150.,
    };
    let mut render = |scene: &mut Renderer, canvas: &Canvas| {
        let mut stats = Stats::default();
        let (pixels, overlay) = session
            .readback_with(canvas, |q, e, t, size| {
                stats = scene.render(q, e, t, size, camera).unwrap();
                Ok(true)
            })
            .unwrap();
        (pixels, stats, overlay)
    };
    let width = 961;
    let height = 575;
    let offset = |x: usize, y: usize| 4 * (y * width as usize + x);
    let center = offset(480, 287);
    canvas.reset(width, height);
    let (bare, first, _) = render(&mut scene, &canvas);
    assert_eq!(uploaded, first.resident_bytes);
    // A nearer red surface must occlude the farther green drawn second.
    assert!(bare[center] > 110 && bare[center + 1] < 30);
    assert_eq!((first.draws, first.culled, first.triangles), (2, 1, 24));
    studio.mode(false);
    studio.draw_overlay(&mut canvas);
    let (composed, steady, hud) = render(&mut scene, &canvas);
    assert_eq!(steady.uniform_bytes, 0);
    assert!(hud.instances > 6 && hud.draws == 1 && hud.uploaded_bytes > 0);
    // Known HUD tile and an exposed area of the red surface.
    let a = offset(400, 210);
    assert_ne!(bare[a..a + 3], composed[a..a + 3]);
    let b = offset(535, 230);
    assert_eq!(bare[b..b + 3], composed[b..b + 3]);
    let (repeat, _, unchanged) = render(&mut scene, &canvas);
    assert_eq!(unchanged.uploaded_bytes, 0);
    assert!(repeat == composed);
    assert!(cache.remove([0, 0, 0]));
    scene.remove([0, 0, 0]);
    canvas.reset(width, height);
    let (far, after, _) = render(&mut scene, &canvas);
    assert!(far[center + 1] > 110 && far[center] < 30);
    assert_eq!(after.draws, 1);
    assert!(after.resident_bytes < first.resident_bytes);
    cache.reset();
    scene.clear();
    canvas.reset(320, 240);
    let (_, cleared, _) = render(&mut scene, &canvas);
    assert_eq!((cleared.resident_bytes, cleared.draws), (0, 0));
    eprintln!(
        "scene {first:?}, steady {steady:?}, HUD {} instances, repeat upload {} bytes",
        hud.instances, unchanged.uploaded_bytes
    );
}

#[test]
#[ignore = "requires a wgpu adapter, run with --ignored"]
fn gpu_light_changes_without_cell_edits() {
    use kestrel_scene::{
        gpu::Camera,
        lighting::{Optics, Volume},
        session::{Budget, Error, Frame},
    };
    use std::sync::Arc;
    let (_tmp, hud, mut empty) = setup();
    empty.reset(641, 481);
    let mut gpu = capture::Offscreen::new().unwrap();
    let mut presenter = host::Presenter::new(
        gpu.device(),
        gpu.queue(),
        capture::FORMAT,
        hud,
        1,
        [[255; 4]; 256],
    );
    let epoch = presenter.epoch();
    let camera = Camera {
        eye: [8., 8., 40.],
        yaw: 0.,
        pitch: 0.,
        fov_y: 1.,
        near: 0.05,
        far: 150.,
    };
    let mut volume = Volume::new([18; 3]).unwrap();
    // White cube. Neighbor samples at z=17 are outside the resident region.
    for x in 1..=16 {
        for y in 1..=16 {
            for z in 1..=16 {
                volume.set([x, y, z], Optics::SOLID);
            }
        }
    }
    let cells = Arc::new([1; 4096]);
    let mut number = 0;
    let mut sample = |seq, volume: &mut Volume| {
        volume.solve();
        let light = Arc::new(volume.section([1; 3]).unwrap());
        presenter
            .update_lit(&epoch, seq, [0; 3], cells.clone(), light.clone())
            .unwrap();
        assert_eq!(
            presenter.update_lit(&epoch, seq, [0; 3], cells.clone(), light),
            Err(Error::OutOfOrder)
        );
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            let mut stats = None;
            let (pixels, _) = gpu
                .readback_with(&empty, |q, e, target, _| {
                    let frame = Frame {
                        epoch: &epoch,
                        number,
                        target,
                        camera,
                        budget: Budget::default(),
                    };
                    stats = Some(presenter.encode(q, e, frame, None).unwrap().scene);
                    Ok(true)
                })
                .unwrap();
            number += 1;
            let stats = stats.unwrap();
            if stats.pending == 0 {
                let start = 4 * (641 * 240 + 320);
                return (pixels[start..start + 3].to_vec(), stats);
            }
            assert!(Instant::now() < deadline);
        }
    };
    let (day, plain) = sample(1, &mut volume);
    assert!(day[0] > 160 && day[0] == day[2]);
    for x in 0..18 {
        for z in 0..18 {
            volume.set([x, 17, z], Optics::SOLID);
        }
    }
    let (night, dim) = sample(2, &mut volume);
    assert!(night[0] < day[0] / 2 && dim.uploaded > 0);
    volume.set([9, 9, 17], Optics::new(0, 15).unwrap());
    let (warm, lit) = sample(3, &mut volume);
    assert!(
        warm[0] > 230 && warm[0] > warm[1] && warm[1] > warm[2],
        "{warm:?}"
    );
    assert!(lit.geometry.triangles > plain.geometry.triangles);
    let (steady, cached) = sample(4, &mut volume);
    assert_eq!((steady, cached.uploaded), (warm, 0));
    volume.set([9, 9, 17], Optics::AIR);
    assert_eq!(sample(5, &mut volume).0, night);
}

#[test]
#[ignore = "requires a wgpu adapter, run with --ignored"]
fn gpu_shader_changes_only_world_color_and_handles_resize() {
    use kestrel_scene::{
        gpu::{Camera, Renderer},
        shader::Pack,
    };
    let pack = Pack::builtin().unwrap();
    let camera = Camera {
        eye: [0., 0., 1.],
        yaw: 0.,
        pitch: 0.,
        fov_y: 1.,
        near: 0.1,
        far: 100.,
    };
    let run = |srgb: bool| {
        let mut gpu = capture::Offscreen::rgba8(srgb).unwrap();
        let mut renderer = Renderer::new(
            gpu.device(),
            if srgb {
                capture::FORMAT
            } else {
                wgpu::TextureFormat::Rgba8Unorm
            },
        );
        let mut canvas = Canvas::new();
        let mut capture = |r: &mut Renderer, w: u32, passes: usize, bypassed: bool| {
            canvas.reset(w, 64);
            canvas.rect([1., 1., 15., 12.], 0., [219, 90, 67, 255]);
            let (pixels, _) = gpu
                .readback_with(&canvas, |q, e, t, size| {
                    let stats = r.render(q, e, t, size, camera).unwrap();
                    assert_eq!((stats.post_passes, stats.post_bypassed), (passes, bypassed));
                    assert_eq!(stats.post_bytes, passes.min(2) as u64 * 64 * 64 * 4);
                    assert_eq!(
                        stats.post_samples,
                        match passes {
                            0 => 0,
                            1 => 64 * 64,
                            3 => 7 * 64 * 64,
                            _ => panic!("Unexpected pass count"),
                        }
                    );
                    Ok(true)
                })
                .unwrap();
            pixels
        };
        let direct = capture(&mut renderer, 64, 0, false);
        renderer
            .set_shader(
                pack.prepare("cinematic", &Default::default(), [64, 64], 1 << 20)
                    .unwrap(),
            )
            .unwrap();
        let after = capture(&mut renderer, 64, 3, false);
        let hud = 4 * (64 * 5 + 5);
        assert_eq!(direct[hud..hud + 4], after[hud..hud + 4]);
        assert_eq!(after[hud + 3], 255);
        assert!(after[hud] > 150);
        assert_ne!(&direct[0..4], &after[0..4]);
        assert!(after[2] < after[(32 * 64 + 32) * 4 + 2]);
        let resized = capture(&mut renderer, 65, 0, true);
        assert_eq!(direct[0..4], resized[0..4]);
        assert_eq!(capture(&mut renderer, 64, 3, false), after);
        let plan = |name, size| {
            pack.prepare(name, &Default::default(), size, 128 << 20)
                .unwrap()
        };
        let mut trial = None;
        let rejected: std::result::Result<(), String> =
            renderer.try_shader(plan("balanced", [64, 64]), |r| {
                trial = Some(capture(r, 64, 1, false));
                Err("source changed after readback".into())
            });
        assert_eq!(rejected, Err("source changed after readback".into()));
        let balanced = trial.unwrap();
        assert_ne!(balanced, after);
        assert_eq!(capture(&mut renderer, 64, 3, false), after);
        let rejected: std::result::Result<(), String> =
            renderer.try_shader(plan("balanced", [60, 64]), |r| {
                assert_eq!(capture(r, 64, 0, true), direct);
                Err("stale viewport".into())
            });
        assert!(rejected.is_err());
        assert_eq!(capture(&mut renderer, 64, 3, false), after);
        let oversized: std::result::Result<(), String> = renderer
            .try_shader(plan("cinematic", [4096, 4096]), |_| {
                panic!("rejected before allocation")
            });
        assert!(oversized.unwrap_err().contains("128 MiB"));
        assert_eq!(capture(&mut renderer, 64, 3, false), after);
        renderer
            .try_shader(plan("balanced", [64, 64]), |r| {
                assert_eq!(capture(r, 64, 1, false), balanced);
                Ok::<_, String>(())
            })
            .unwrap();
        assert_eq!(capture(&mut renderer, 64, 1, false), balanced);
        renderer.clear_shader();
        assert_eq!(capture(&mut renderer, 64, 0, false), direct);
        after
    };
    let a = run(true);
    let b = run(false);
    assert!(a.iter().zip(&b).all(|(x, y)| x.abs_diff(*y) <= 2));
}

#[test]
#[ignore = "requires a wgpu adapter, run with --ignored"]
fn gpu_world_controls_light_and_fog_without_post_processing() {
    use kestrel_scene::{
        gpu::{Camera, Renderer},
        mesh::mesh,
        shader::Pack,
        stream::Ready,
    };
    let pack = Pack::builtin().unwrap();
    let plan = |azimuth, width| {
        let values = serde_json::from_value(serde_json::json!({
            "sunlight": true, "sun_azimuth": azimuth, "sun_elevation": 0,
            "ambient": 0, "sun_strength": 1,
            "fog": true, "fog_start": 16, "fog_span": 8,
            "fog_red": 0, "fog_green": 0, "fog_blue": 1
        }))
        .unwrap();
        pack.prepare("potato", &values, [width, 64], 0).unwrap()
    };
    let camera = Camera {
        eye: [8., 8., 32.],
        yaw: 0.,
        pitch: 0.,
        fov_y: std::f32::consts::FRAC_PI_2,
        near: 0.1,
        far: 100.,
    };
    // Three red faces with +Z normals at forward depths 16, 18 and 28.
    let mut cells = [0; 4096];
    for (x, z) in [(0, 15), (6, 13), (12, 3)] {
        for y in 6..10 {
            let start = x + 16 * (y + 16 * z);
            cells[start..start + 4].fill(1);
        }
    }
    let ready = Ready {
        region: [0; 3],
        revision: 1,
        mesh: mesh(&cells, &[[255, 0, 0, 255]; 256], [None; 6]),
    };
    let mut canvas = Canvas::new();
    canvas.reset(64, 64);
    for format in [capture::FORMAT, wgpu::TextureFormat::Rgba8Unorm] {
        let mut gpu = capture::Offscreen::rgba8(format.is_srgb()).unwrap();
        let mut renderer = Renderer::new(gpu.device(), format);
        renderer.upload(&ready).unwrap();
        let mut draw = |r: &mut Renderer, stale| {
            let mut upload = None;
            let (pixels, _) = gpu
                .readback_with(&canvas, |q, e, t, size| {
                    let s = r.render(q, e, t, size, camera).unwrap();
                    assert_eq!((s.post_passes, s.post_bytes, s.post_samples), (0, 0, 0));
                    assert_eq!(s.post_bypassed, stale);
                    upload = Some(s.uniform_bytes);
                    Ok(true)
                })
                .unwrap();
            (pixels, upload.unwrap())
        };
        let pixel = |frame: &[u8], x: usize| -> [u8; 4] {
            let i = 4 * (32 * 64 + x);
            frame[i..i + 4].try_into().unwrap()
        };
        let (direct, first_upload) = draw(&mut renderer, false);
        assert_eq!(first_upload, 128);
        // Establish that the far sample is geometry before fog hides it.
        assert_eq!(pixel(&direct, 39), pixel(&direct, 20));
        assert_ne!(pixel(&direct, 39), pixel(&direct, 0));
        renderer.set_shader(plan(0, 64)).unwrap();
        let (lit, light_upload) = draw(&mut renderer, false);
        assert_eq!(light_upload, 48);
        assert_eq!(pixel(&lit, 20), [255, 0, 0, 255]);
        // smoothstep(16, 24, 18) = 5/32. Mix in linear light before encoding.
        let [r, g, b, a] = pixel(&lit, 32);
        assert_eq!((g, a), (0, 255));
        assert!(r.abs_diff(237) <= 2 && b.abs_diff(110) <= 2, "{r} {b}");
        assert_eq!(pixel(&lit, 39), [0, 0, 255, 255]);
        assert_eq!(pixel(&lit, 0), pixel(&lit, 39));
        let rejected: std::result::Result<(), String> = renderer.try_shader(plan(180, 64), |r| {
            assert_eq!(pixel(&draw(r, false).0, 20), [0, 0, 0, 255]);
            Err("discard trial".into())
        });
        assert_eq!(rejected.unwrap_err(), "discard trial");
        assert_eq!(draw(&mut renderer, false).0, lit);
        assert_eq!(draw(&mut renderer, false).1, 0);
        renderer.set_shader(plan(0, 65)).unwrap();
        assert_eq!(draw(&mut renderer, true).0, direct);
        renderer.clear_shader();
        assert_eq!(draw(&mut renderer, false).0, direct);
    }
}

#[test]
#[ignore = "requires a wgpu adapter, run with --ignored"]
fn gpu_saved_shader_activation_is_profile_and_epoch_scoped() {
    use kestrel_scene::{gpu::Camera, session::Frame, shader::DAYLIGHT};
    use kestrel_store::ShaderSettings;
    let (tmp, mut studio, mut empty) = setup();
    let local = [DAYLIGHT, b"\n"].concat();
    let settings = |bytes: &[u8]| ShaderSettings {
        sha256: kestrel_runtime::package::sha256_hex(bytes),
        preset: "balanced".into(),
        overrides: [("sharpening".into(), true.into())].into(),
    };
    studio
        .store
        .save_changes(|d| {
            d.set_shader(1, Some(("daylight", settings(DAYLIGHT))))?;
            d.set_shader(2, Some(("local", settings(&local))))
        })
        .unwrap();
    drop(studio);
    let studio = Studio::open_capture(tmp.path(), None).unwrap();
    let mut gpu = capture::Offscreen::new().unwrap();
    let mut presenter = host::Presenter::new(
        gpu.device(),
        gpu.queue(),
        capture::FORMAT,
        studio,
        2,
        [[255; 4]; 256],
    );
    let epoch = presenter.epoch();
    let size = [640, 480];
    empty.reset(size[0], size[1]);
    let mut number = 0;
    let mut draw = |p: &mut host::Presenter, passes| {
        number += 1;
        gpu.readback_with(&empty, |q, e, target, _| {
            let report = p
                .encode(
                    q,
                    e,
                    Frame {
                        epoch: &p.epoch(),
                        number,
                        target,
                        budget: Default::default(),
                        camera: Camera {
                            eye: [0.; 3],
                            yaw: 0.,
                            pitch: 0.,
                            fov_y: 1.,
                            near: 0.1,
                            far: 100.,
                        },
                    },
                    None,
                )
                .unwrap();
            assert_eq!(report.scene.geometry.post_passes, passes);
            Ok(true)
        })
        .unwrap();
    };
    // Opening a profile, including a shared one, never activates its references.
    draw(&mut presenter, 0);
    presenter
        .activate_profile_shader(&epoch, None, size, 4 << 20)
        .unwrap();
    draw(&mut presenter, 2);
    assert!(
        presenter
            .activate_profile_shader(&epoch, None, size, 0)
            .is_err()
    );
    draw(&mut presenter, 2);
    presenter.editor().choose(2).unwrap();
    assert!(
        presenter
            .activate_profile_shader(&epoch, None, size, 4 << 20)
            .is_err()
    );
    draw(&mut presenter, 0);
    presenter
        .activate_profile_shader(&epoch, Some(&local), size, 4 << 20)
        .unwrap();
    draw(&mut presenter, 2);
    assert!(
        presenter
            .activate_profile_shader(&epoch, Some(DAYLIGHT), size, 4 << 20)
            .is_err()
    );
    draw(&mut presenter, 2);
    let current = presenter.reset();
    assert!(
        presenter
            .activate_profile_shader(&epoch, Some(&local), size, 4 << 20)
            .is_err()
    );
    draw(&mut presenter, 0);
    presenter
        .activate_profile_shader(&current, Some(&local), size, 4 << 20)
        .unwrap();
    presenter.editor().lockdown();
    assert!(
        presenter
            .activate_profile_shader(&current, Some(&local), size, 4 << 20)
            .is_err()
    );
    draw(&mut presenter, 0);
}

#[test]
#[ignore = "requires a wgpu adapter, run with --ignored"]
fn gpu_host_budget_session_and_device_recovery() {
    use kestrel_scene::{
        gpu::Camera,
        session::{Budget, Epoch, Error, Frame},
        stream::SubmitError,
    };
    use std::sync::Arc;
    let (tmp, hud, mut empty) = setup();
    let mut gpu = capture::Offscreen::new().unwrap();
    let mut presenter = host::Presenter::new(
        gpu.device(),
        gpu.queue(),
        capture::FORMAT,
        hud,
        2,
        [[251, 15, 8, 255]; 256],
    );
    presenter.editor().focus(true);
    let epoch = presenter.epoch();
    let a = [0; 3];
    let b = [500, 0, 0];
    let red = Arc::new([1; 4096]);
    let camera = Camera {
        eye: [8., 8., 40.],
        yaw: 0.,
        pitch: 0.,
        fov_y: 1.0,
        near: 0.05,
        far: 150.,
    };
    let budget = Budget {
        regions: 1,
        bytes: 1024,
    };
    let mut frame_no = 0;
    empty.reset(640, 480);
    let mut render = |gpu: &mut capture::Offscreen,
                      presenter: &mut host::Presenter,
                      token: &Epoch,
                      budget: Budget,
                      keys: Option<u8>| {
        let number = frame_no;
        frame_no += 1;
        let mut result = None;
        let (pixels, _) = gpu
            .readback_with(&empty, |q, enc, target, _| {
                let make = || Frame {
                    epoch: token,
                    number,
                    target,
                    camera,
                    budget,
                };
                let report = presenter.encode(q, enc, make(), keys).unwrap();
                assert_eq!(
                    presenter.encode(q, enc, make(), keys).unwrap_err(),
                    Error::OutOfOrder
                );
                assert!(
                    report.scene.completed <= budget.regions
                        && report.scene.uploaded <= budget.bytes
                );
                assert_eq!(report.hud.draws, 1);
                result = Some(report.scene);
                Ok(true)
            })
            .unwrap();
        // The test timestamps are synthetic and cannot measure display latency.
        let at = Duration::from_millis(number * 10);
        assert!(presenter.presented(token, number, at));
        assert!(!presenter.presented(token, number, at));
        (result.unwrap(), pixels[4 * (640 * 240 + 320)])
    };
    let deadline = Instant::now() + Duration::from_secs(15);
    presenter.update(&epoch, 0, a, Some(red.clone())).unwrap();
    assert_eq!(presenter.update(&epoch, 0, a, None), Err(Error::OutOfOrder));
    loop {
        let (stats, r) = render(&mut gpu, &mut presenter, &epoch, budget, Some(255));
        if stats.pending == 0 {
            assert!(r > 120);
            assert_eq!(stats.geometry.draws, 1);
            break;
        }
        assert!(Instant::now() < deadline);
    }
    assert_eq!(presenter.editor().signals.input.actions, 31);
    let pack = kestrel_scene::shader::Pack::builtin().unwrap();
    let prepared = pack
        .prepare("balanced", &Default::default(), [640, 480], 2 << 20)
        .unwrap();
    presenter.set_shader(&epoch, Some(prepared)).unwrap();
    let (filtered, _) = render(&mut gpu, &mut presenter, &epoch, budget, None);
    assert_eq!(filtered.geometry.post_passes, 1);
    presenter.set_shader(&epoch, None).unwrap();
    presenter.update(&epoch, 1, a, Some(red.clone())).unwrap();
    let (unchanged, _) = render(&mut gpu, &mut presenter, &epoch, budget, None);
    assert_eq!(
        (
            unchanged.pending,
            unchanged.geometry.draws,
            unchanged.uploaded
        ),
        (0, 1, 0)
    );
    assert_eq!(presenter.editor().signals.input.actions, 0);
    assert_eq!(presenter.pacing().unwrap().p99, Duration::from_millis(10));

    let checker = Arc::new(std::array::from_fn(|i| {
        ((i ^ (i >> 4) ^ (i >> 8)) & 1) as u8
    }));
    presenter.update(&epoch, 2, b, Some(checker)).unwrap();
    assert_eq!(
        presenter.update(&epoch, 3, [2; 3], Some(red.clone())),
        Err(Error::Worker(SubmitError::Full))
    );
    // Wait for the large job to become ready, without accepting it.
    loop {
        let (stats, _) = render(&mut gpu, &mut presenter, &epoch, budget, None);
        if stats.deferred_bytes > 0 {
            assert_eq!(stats.deferred_bytes, 12 + 12_288 * (4 * 8 + 6 * 2));
            break;
        }
        assert!(Instant::now() < deadline);
    }
    presenter
        .update(&epoch, 3, a, Some(Arc::new([0; 4096])))
        .unwrap();
    loop {
        let (stats, r) = render(&mut gpu, &mut presenter, &epoch, budget, None);
        assert_eq!(stats.geometry.draws, 0);
        assert!(r < 80, "obsolete red geometry");
        if stats.pending == 1 {
            break;
        }
        assert!(Instant::now() < deadline);
    }
    presenter.update(&epoch, 4, a, Some(red)).unwrap();
    let before_rebind = loop {
        let (stats, r) = render(&mut gpu, &mut presenter, &epoch, budget, None);
        if stats.pending == 1 {
            assert!(r > 120);
            break r;
        }
        assert!(Instant::now() < deadline);
    };
    let mut tile = Vec::new();
    let mut encoder = png::Encoder::new(&mut tile, 1, 2);
    encoder.set_color(png::ColorType::Rgba);
    encoder
        .write_header()
        .unwrap()
        .write_image_data(&[24, 24, 24, 255, 164, 164, 164, 255])
        .unwrap();
    let directory = tmp.path().join("assets/minecraft/textures");
    std::fs::create_dir_all(directory.join("blocks")).unwrap();
    std::fs::create_dir_all(directory.join("font")).unwrap();
    std::fs::write(directory.join("blocks/stone.png"), tile).unwrap();
    std::fs::write(
        directory.join("blocks/stone.png.mcmeta"),
        br#"{"animation":{"frametime":3}}"#,
    )
    .unwrap();
    std::fs::write(directory.join("font/ascii.png"), font_fixture()).unwrap();
    let prepare =
        || resources::PreparedResources::load(Some(tmp.path()), &[], &[(1, "blocks/stone")]);
    let stale = prepare().unwrap();
    let materials = stale.materials.clone();
    presenter
        .activate_resources(&epoch, gpu.queue(), prepare().unwrap())
        .unwrap();
    assert_eq!(presenter.texture_tick(&epoch, gpu.queue(), 2), Ok(0));
    let (_, first) = render(&mut gpu, &mut presenter, &epoch, budget, None);
    assert!(first < 50);
    assert_eq!(presenter.texture_tick(&epoch, gpu.queue(), 3), Ok(16));
    assert_eq!(presenter.texture_tick(&epoch, gpu.queue(), 3), Ok(0));
    assert_eq!(
        presenter.texture_tick(&epoch, gpu.queue(), 1),
        Err(Error::OutOfOrder)
    );
    assert!(presenter.editor().hud_font.is_some());
    std::fs::write(directory.join("font/ascii.png"), b"invalid font").unwrap();
    assert!(prepare().is_err());
    assert!(presenter.editor().hud_font.is_some());
    let (stats, textured) = render(&mut gpu, &mut presenter, &epoch, budget, None);
    assert!(textured > 80 && textured + 30 < before_rebind);
    assert_eq!(stats.uploaded, 0);
    presenter.update(&epoch, 5, b, None).unwrap();
    let mut second = capture::Offscreen::rgba8(false).unwrap();
    presenter.rebind(
        second.device(),
        second.queue(),
        wgpu::TextureFormat::Rgba8Unorm,
    );
    assert!(presenter.pacing().is_none());
    loop {
        let (stats, r) = render(&mut second, &mut presenter, &epoch, budget, None);
        if stats.pending == 0 {
            assert!(textured.abs_diff(r) <= 1);
            assert_eq!(stats.uploaded, 276);
            break;
        }
        assert!(Instant::now() < deadline);
    }
    assert_eq!(presenter.texture_tick(&epoch, second.queue(), 5), Ok(0));
    assert_eq!(presenter.texture_tick(&epoch, second.queue(), 6), Ok(16));
    let (_, wrapped) = render(&mut second, &mut presenter, &epoch, budget, None);
    assert!(wrapped.abs_diff(first) <= 1);
    let next = presenter.reset();
    assert_eq!(
        presenter.set_shader(
            &epoch,
            Some(
                pack.prepare("balanced", &Default::default(), [640, 480], 2 << 20)
                    .unwrap()
            )
        ),
        Err(Error::WrongSession)
    );
    assert_eq!(
        presenter.texture_tick(&epoch, second.queue(), 7),
        Err(Error::WrongSession)
    );
    assert_eq!(presenter.texture_tick(&next, second.queue(), 1), Ok(0));
    assert_eq!(
        presenter.activate_resources(&epoch, second.queue(), stale),
        Err(Error::WrongSession)
    );
    assert!(presenter.editor().hud_font.is_none());
    assert_eq!(
        presenter.set_materials(&epoch, second.queue(), materials),
        Err(Error::WrongSession)
    );
    assert_eq!(
        presenter.update(&epoch, 6, a, None),
        Err(Error::WrongSession)
    );
    assert!(!presenter.presented(&epoch, 0, Duration::ZERO));
    assert!(presenter.pacing().is_none());
    let (stats, r) = render(&mut second, &mut presenter, &next, budget, None);
    assert_eq!((stats.pending, stats.geometry.resident_bytes), (0, 0));
    assert!(r < 80);
    assert!(presenter.editor().signals.keys.unwrap_or_default() == 0);
    presenter
        .update(&next, 1, a, Some(Arc::new([1; 4096])))
        .unwrap();
    loop {
        let (stats, r) = render(&mut second, &mut presenter, &next, budget, None);
        if stats.pending == 0 {
            assert!(before_rebind.abs_diff(r) <= 1, "tile survived detach");
            break;
        }
        assert!(Instant::now() < deadline);
    }
}

#[test]
#[ignore = "requires a wgpu adapter, run with --ignored"]
fn gpu_resource_artwork_and_presented_pointer() {
    use host::Artwork::{Crop, Panel, Theme};
    use kestrel_scene::{gpu::Camera, session::Frame};
    use sprite::PanelLayout;
    let (tmp, mut hud, mut empty) = setup();
    hud.visible = [false, false];
    empty.reset(640, 480);
    let mut gpu = capture::Offscreen::new().unwrap();
    let mut host = host::Presenter::new(
        gpu.device(),
        gpu.queue(),
        capture::FORMAT,
        hud,
        1,
        [[255; 4]; 256],
    );
    host.editor().focus(true);
    let path = tmp.path().join("assets/minecraft/textures/gui/panel.png");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let load = || {
        resources::PreparedResources::with_artwork(Some(tmp.path()), &[], &[], Some("gui/panel"))
    };
    let missing = load().unwrap();
    assert!(missing.sprite.is_none());
    let rgb = [
        201, 54, 21, 255, 255, 255, 255, 0, 22, 183, 42, 255, 42, 53, 236, 255,
    ];
    std::fs::write(&path, tile_png(&rgb)).unwrap();
    let epoch = host.epoch();
    host.activate_resources(&epoch, gpu.queue(), load().unwrap())
        .unwrap();
    let theme = Editor::new("#fps {background:#223344; opacity:1; border-radius:0px;}")
        .unwrap()
        .style("fps", false);
    let layout = PanelLayout {
        id: 77,
        size: [20; 2],
    };
    let changed = PanelLayout { id: 78, ..layout };
    let rect = [20., 20., 80., 80.];
    let clip = [0., 0., 640., 480.];
    let render =
        |host: &mut host::Presenter, gpu: &mut capture::Offscreen, number, expected_bytes| {
            let epoch = host.epoch();
            let mut panel = None;
            let mut crop = None;
            let (pixels, _) = gpu
                .readback_with(&empty, |q, enc, target, _| {
                    let frame = Frame {
                        epoch: &epoch,
                        number,
                        target,
                        camera: Camera {
                            eye: [8., 8., 32.],
                            yaw: 0.,
                            pitch: 0.,
                            fov_y: 1.,
                            near: 0.1,
                            far: 90.,
                        },
                        budget: Default::default(),
                    };
                    let report = host
                        .encode_with_artwork(q, enc, frame, None, |pass| {
                            pass.draw(Theme, rect, theme);
                            if number == 4 {
                                // Hide the sheet while retaining its resource selection.
                                pass.draw(Theme, [127.25, 20., 61.5, 40.], theme);
                                pass.draw(Theme, [220., 20., 240., 80.], theme);
                                return;
                            }
                            panel = pass.draw(
                                Panel {
                                    registered: layout,
                                    current: layout,
                                },
                                rect,
                                theme,
                            );
                            crop = pass.draw(Crop([1, 1, 1, 1]), [127.25, 20., 61.5, 40.], theme);
                            assert!(
                                pass.draw(
                                    Panel {
                                        registered: layout,
                                        current: changed
                                    },
                                    [220., 20., 80., 80.],
                                    theme
                                )
                                .is_none()
                            );
                            assert!(
                                pass.draw(
                                    Panel {
                                        registered: layout,
                                        current: layout
                                    },
                                    [320., 20., 80., 50.],
                                    theme
                                )
                                .is_none()
                            );
                            assert!(
                                pass.draw(Crop([2, 1, 1, 1]), [420., 20., 40., 40.], theme)
                                    .is_none()
                            );
                        })
                        .unwrap();
                    assert_eq!(
                        (report.hud.draws, report.hud.sprite_bytes),
                        (1, expected_bytes)
                    );
                    if number == 2 {
                        assert_eq!(report.hud.uploaded_bytes, 0);
                    }
                    Ok(true)
                })
                .unwrap();
            let check = |x: usize, y: usize, expected: [u8; 3]| {
                let start = 4 * (y * 640 + x);
                let actual = &pixels[start..start + 3];
                assert!(
                    actual
                        .iter()
                        .zip(expected)
                        .all(|(&a, b)| a.abs_diff(b) <= 1),
                    "{x},{y} -> {actual:?}, expected {expected:?}"
                );
            };
            let fallback = [34, 51, 68];
            for x in [80, 240, 340, 440] {
                check(x, 40, fallback);
            }
            if let Some(art) = panel.as_ref() {
                check(40, 40, [201, 54, 21]);
                check(40, 80, [22, 183, 42]);
                for x in [128, 187] {
                    check(x, 40, [42, 53, 236]);
                }
                assert!(host.panel_pointer(art, layout, [40., 40.], clip).is_none());
            } else {
                check(40, 40, fallback);
                check(150, 40, fallback);
            }
            // Frame two is presented within the same clock quantum as frame one.
            let at = Duration::from_millis(if number == 2 { 10 } else { number * 10 });
            assert!(host.presented(&epoch, number, at));
            assert!(!host.presented(&epoch, number, at + Duration::from_millis(1)));
            if let Some(art) = crop {
                assert!(
                    host.panel_pointer(&art, layout, [150., 40.], clip)
                        .is_none()
                );
            }
            panel
        };
    let first = render(&mut host, &mut gpu, 1, 16).unwrap();
    let hit = |host: &host::Presenter, art: &host::DrawnArtwork| {
        host.panel_pointer(art, layout, [40., 80.], clip)
    };
    assert_eq!(hit(&host, &first), Some([5., 15.]));
    assert!(
        host.panel_pointer(&first, changed, [40., 80.], clip)
            .is_none()
    );
    assert!(
        host.panel_pointer(&first, layout, [40., 80.], [0., 0., 40., 100.])
            .is_none()
    );
    host.editor().focus(false);
    assert!(hit(&host, &first).is_none());
    host.editor().focus(true);
    host.editor().mode(true);
    assert!(hit(&host, &first).is_none());
    host.editor().mode(false);
    std::fs::write(&path, b"invalid").unwrap();
    assert!(load().is_err());
    let second = render(&mut host, &mut gpu, 2, 0).unwrap();
    assert!(host.pacing().is_none());
    assert!(hit(&host, &first).is_none());
    assert_eq!(hit(&host, &second), Some([5., 15.]));
    let mut linear = capture::Offscreen::rgba8(false).unwrap();
    host.rebind(
        linear.device(),
        linear.queue(),
        wgpu::TextureFormat::Rgba8Unorm,
    );
    assert!(hit(&host, &second).is_none());
    let third = render(&mut host, &mut linear, 3, 16).unwrap();
    assert_eq!(hit(&host, &third), Some([5., 15.]));
    assert!(render(&mut host, &mut linear, 4, 0).is_none());
    assert!(hit(&host, &third).is_none());
    let shown = render(&mut host, &mut linear, 5, 0).unwrap();
    assert_eq!(hit(&host, &shown), Some([5., 15.]));
    std::fs::write(&path, tile_png(&rgb)).unwrap();
    host.activate_resources(&epoch, linear.queue(), load().unwrap())
        .unwrap();
    assert!(hit(&host, &shown).is_none());
    let reloaded = render(&mut host, &mut linear, 6, 16).unwrap();
    host.activate_resources(&epoch, linear.queue(), missing)
        .unwrap();
    assert!(hit(&host, &reloaded).is_none());
    assert!(render(&mut host, &mut linear, 7, 0).is_none());
    host.reset();
    assert!(render(&mut host, &mut linear, 1, 0).is_none());
}

#[test]
fn invalid_slot_layouts_fail_before_drawing() {
    use host::{PanelOrigin::Fixed, Slot, SlotPanel};
    let layout = sprite::PanelLayout {
        id: 9,
        size: [16; 2],
    };
    let first = Slot {
        id: 41,
        bounds: [0, 0, 8, 8],
    };
    let open =
        |slots: &[Slot], scale| SlotPanel::open(layout, slots, Fixed([0.; 2]), scale, [320, 200]);
    assert!(open(&[], 1.).is_none());
    for scale in [0., -1., f32::NAN, f32::INFINITY, 0.01] {
        assert!(open(&[first], scale).is_none());
    }
    for bounds in [
        [7, 7, 2, 2],
        [0, 0, 0, 1],
        [15, 0, 2, 1],
        [u32::MAX, 0, 8, 8],
    ] {
        assert!(open(&[first, Slot { id: 5, bounds }], 1.).is_none());
    }
    assert!(
        open(
            &[
                first,
                Slot {
                    id: 41,
                    bounds: [8, 0, 8, 8]
                }
            ],
            1.
        )
        .is_none()
    );
}

#[test]
#[ignore = "requires a wgpu adapter, run with --ignored"]
fn gpu_trusted_slots_match_theme_and_whole_sheet_across_presentations() {
    use host::{PanelOrigin, Slot, SlotPanel};
    use kestrel_scene::{gpu::Camera, session::Frame};
    use sprite::PanelLayout;
    let (tmp, mut hud, mut canvas) = setup();
    hud.visible = [false; 2];
    let mut gpu = capture::Offscreen::new().unwrap();
    let mut host = host::Presenter::new(
        gpu.device(),
        gpu.queue(),
        capture::FORMAT,
        hud,
        1,
        [[255; 4]; 256],
    );
    host.editor().focus(true);
    let epoch = host.epoch();
    let path = tmp.path().join("assets/minecraft/textures/gui");
    std::fs::create_dir_all(&path).unwrap();
    std::fs::write(
        path.join("sheet.png"),
        tile_png(
            &[
                [255, 0, 0, 255],
                [0, 255, 0, 255],
                [0, 0, 255, 255],
                [255; 4],
            ]
            .concat(),
        ),
    )
    .unwrap();
    let assets =
        resources::PreparedResources::with_artwork(Some(tmp.path()), &[], &[], Some("gui/sheet"))
            .unwrap();
    host.activate_resources(&epoch, gpu.queue(), assets)
        .unwrap();
    let layout = PanelLayout {
        id: 12,
        size: [20; 2],
    };
    let slots = [
        Slot {
            id: 31,
            bounds: [10, 0, 10, 10],
        },
        Slot {
            id: 9,
            bounds: [0, 0, 10, 10],
        },
        Slot {
            id: 100,
            bounds: [1, 12, 8, 7],
        },
    ];
    let viewport = [320, 200];
    let panel = SlotPanel::open(
        layout,
        &slots,
        PanelOrigin::BesideCursor {
            at_open: [310., 190.],
            gap: 8.,
        },
        2.5,
        viewport,
    )
    .unwrap();
    let style=Editor::new("#back { background:#123456; opacity:1; border-radius:0px; } #slot { background:#ff00ff; opacity:1; border-radius:0px; }").unwrap();
    let clip = [0., 0., 320., 200.];
    let mut last = None;
    for (number, size, registered) in [
        (1, viewport, Some(layout)),
        (2, viewport, None),
        (3, [220, 150], Some(PanelLayout { id: 13, ..layout })),
        (4, viewport, Some(layout)),
    ] {
        canvas.reset(size[0], size[1]);
        let mut receipt = None;
        let (pixels, _) = gpu
            .readback_with(&canvas, |q, e, t, _| {
                let frame = Frame {
                    epoch: &epoch,
                    number,
                    target: t,
                    camera: Camera {
                        eye: [8., 8., 32.],
                        yaw: 0.,
                        pitch: 0.,
                        fov_y: 1.,
                        near: 0.1,
                        far: 90.,
                    },
                    budget: Default::default(),
                };
                host.encode_with_artwork(q, e, frame, None, |pass| {
                    receipt = pass.draw_slots(
                        &panel,
                        registered,
                        style.style("back", false),
                        style.style("slot", false),
                    );
                })
                .unwrap();
                Ok(true)
            })
            .unwrap();
        let map = receipt.unwrap();
        let [x, y, w, h] = map.panel_rect();
        assert_eq!([w, h], [50., 50.]);
        assert_eq!(
            [x, y],
            if number == 3 {
                [170., 100.]
            } else {
                [252., 150.]
            }
        );
        assert_eq!(map.using_pack(), registered == Some(layout));
        let hit = |host: &host::Presenter, dx, dy| host.slot_at(&map, size, [x + dx, y + dy], clip);
        assert_eq!(hit(&host, 5., 5.), None);
        assert!(host.presented(&epoch, number, Duration::from_millis(number)));
        if let Some(old) = last.take() {
            assert_eq!(host.slot_at(&old, size, [x + 5., y + 5.], clip), None);
        }
        assert_eq!(hit(&host, 0., 0.), Some(9));
        assert_eq!(hit(&host, 24.99, 5.), Some(9));
        assert_eq!(hit(&host, 25., 5.), Some(31));
        assert_eq!(hit(&host, 50., 5.), None);
        assert_eq!(hit(&host, 5., 35.), Some(100));
        assert_eq!(hit(&host, 35., 35.), None);
        assert_eq!(
            host.slot_at(&map, size, [x + 5., y + 5.], [x + 6., y, 44., 50.]),
            None
        );
        assert_eq!(host.slot_at(&map, [320, 199], [x + 5., y + 5.], clip), None);
        let rgb = |dx: usize, dy: usize| {
            let i = ((y as usize + dy) * size[0] as usize + x as usize + dx) * 4;
            &pixels[i..i + 3]
        };
        if map.using_pack() {
            assert_eq!(rgb(5, 5), [255, 0, 0]);
            assert_eq!(rgb(35, 5), [0, 255, 0]);
        } else {
            assert_eq!(rgb(5, 5), [255, 0, 255]);
            assert_eq!(rgb(35, 35), [18, 52, 86]);
        }
        host.editor().focus(false);
        assert_eq!(hit(&host, 5., 5.), None);
        host.editor().focus(true);
        last = Some(map);
    }
    host.reset();
    assert_eq!(
        host.slot_at(&last.unwrap(), viewport, [257., 155.], clip),
        None
    );
}

fn tile_png(data: &[u8]) -> Vec<u8> {
    let mut bytes = Vec::new();
    let mut encoder = png::Encoder::new(&mut bytes, 2, 2);
    encoder.set_color(png::ColorType::Rgba);
    encoder
        .write_header()
        .unwrap()
        .write_image_data(data)
        .unwrap();
    bytes
}

#[test]
#[ignore = "requires a wgpu adapter, run with --ignored"]
fn gpu_blended_color_matches_across_display_formats_and_resizes() {
    use kestrel_scene::{
        gpu::{Camera, Renderer},
        material::Materials,
        mesh::mesh_with_materials,
        stream::Ready,
    };
    let mut strip = Vec::new();
    let mut encoder = png::Encoder::new(&mut strip, 1, 2);
    encoder.set_color(png::ColorType::Rgba);
    encoder
        .write_header()
        .unwrap()
        // RGB hidden beneath zero alpha must not bleed into a red transition.
        .write_image_data(&[0, 255, 0, 0, 255, 0, 0, 255])
        .unwrap();
    let meta = br#"{"animation":{"frametime":4,"interpolate":true}}"#;
    let m = Materials::decode_with_alpha([(1, strip.as_slice(), Some(meta.as_slice()))], &[], &[1])
        .unwrap();
    let mut cells = [2; 4096];
    cells[15 * 256..].fill(1);
    let mut palette = [[255; 4]; 256];
    palette[2] = [0, 0, 255, 255];
    let ready = Ready {
        region: [0; 3],
        revision: 1,
        mesh: mesh_with_materials(&cells, &palette, [None; 6], &m),
    };
    let capture = |srgb: bool| {
        let mut gpu = capture::Offscreen::rgba8(srgb).unwrap();
        let mut r = Renderer::new(
            gpu.device(),
            if srgb {
                capture::FORMAT
            } else {
                wgpu::TextureFormat::Rgba8Unorm
            },
        );
        let mut c = Canvas::new();
        let mut values = Vec::new();
        for (i, width) in [64, 65, 65, 64, 64, 64].into_iter().enumerate() {
            if i == 4 {
                // Change display paths while a world-only plan is installed.
                // Fog replaces the blue rear face at z=15, leaving the red
                // animated face at z=16 and its alpha untouched.
                let options = serde_json::from_value(serde_json::json!({
                    "fog": true, "fog_start": 16, "fog_span": 1,
                    "fog_red": 0, "fog_green": 1, "fog_blue": 0
                }))
                .unwrap();
                let pack = kestrel_scene::shader::Pack::builtin().unwrap();
                r.set_shader(pack.prepare("potato", &options, [64, 64], 0).unwrap())
                    .unwrap();
            }
            if i == 0 || i == 4 {
                r.set_materials(gpu.queue(), &m);
                r.upload(&ready).unwrap();
            } else if i == 3 {
                r.clear_materials();
            }
            r.texture_tick(gpu.queue(), if i == 5 { 2 } else { i as u64 });
            c.reset(width as u32, 64);
            let (pixels, _) = gpu
                .readback_with(&c, |q, e, t, size| {
                    let stats = r
                        .render(
                            q,
                            e,
                            t,
                            size,
                            Camera {
                                eye: [8., 8., 32.],
                                yaw: 0.,
                                pitch: 0.,
                                fov_y: 1.0,
                                near: 0.1,
                                far: 128.,
                            },
                        )
                        .unwrap();
                    assert_eq!(stats.draws, if i == 3 { 0 } else { 2 + usize::from(!srgb) });
                    Ok(true)
                })
                .unwrap();
            let p = 4 * (32 * width + 32);
            values.push([pixels[p], pixels[p + 1], pixels[p + 2], pixels[p + 3]]);
        }
        values
    };
    let srgb = capture(true);
    assert_eq!(srgb, capture(false));
    assert_eq!(srgb[0][0], 0);
    assert_eq!(srgb[2][1], 0);
    assert!(srgb[1][0] > 0 && srgb[1][0] < srgb[1][2]);
    assert!(srgb[2][0].abs_diff(srgb[2][2]) <= 1);
    assert_eq!(srgb[4][2], 0);
    assert_eq!(srgb[4][0], srgb[0][2]);
    assert_eq!(srgb[5][0], srgb[2][0]);
    assert!(srgb[5][1].abs_diff(188) <= 1);
    assert_eq!(srgb[5][2], 0);
}

#[test]
#[ignore = "requires a wgpu adapter, run with --ignored"]
fn gpu_blend_orders_faces_and_regions_and_keeps_solid_depth() {
    use kestrel_scene::{
        gpu::{Camera, Renderer},
        mesh::mesh_with_materials,
        stream::Ready,
    };
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("assets/minecraft/textures/blocks");
    std::fs::create_dir_all(&root).unwrap();
    for (name, rgba) in [
        ("red", [255, 0, 0, 128]),
        ("green", [0, 255, 0, 128]),
        ("blue", [0, 0, 255, 255]),
        ("hole", [255, 255, 255, 0]),
    ] {
        std::fs::write(root.join(format!("{name}.png")), tile_png(&rgba.repeat(4))).unwrap();
    }
    let load = |cutouts: &[u8], blended: &[u8]| {
        resources::PreparedResources::with_alpha(
            Some(tmp.path()),
            &[],
            &[
                (1, "blocks/red"),
                (2, "blocks/green"),
                (3, "blocks/blue"),
                (4, "blocks/hole"),
            ],
            None,
            cutouts,
            blended,
        )
    };
    for bad in [&[0, 1, 2][..], &[1, 1, 2], &[1, 2, 4], &[1, 2, 99], &[1]] {
        assert!(load(&[4], bad).is_err());
    }
    let m = load(&[4], &[1, 2]).unwrap().materials;
    let mut gpu = capture::Offscreen::new().unwrap();
    let mut renderer = Renderer::unlit_probe(gpu.device());
    renderer.set_materials(gpu.queue(), &m);
    let mut canvas = Canvas::new();
    canvas.reset(64, 64);
    let upload = |renderer: &mut Renderer, z, revision, layers: &[(usize, u8)]| {
        let mut cells = [0; 4096];
        for &(layer, id) in layers {
            cells[layer * 256..(layer + 1) * 256].fill(id);
        }
        let mesh = mesh_with_materials(&cells, &[[255; 4]; 256], [None; 6], &m);
        renderer
            .upload(&Ready {
                region: [0, 0, z],
                revision,
                mesh,
            })
            .unwrap()
    };
    let mut sample = |r: &mut Renderer, front: bool| {
        let camera = Camera {
            eye: [8., 8., if front { 40. } else { -8. }],
            yaw: if front { 0. } else { std::f32::consts::PI },
            pitch: 0.,
            near: 0.1,
            far: 100.,
            fov_y: 1.0,
        };
        let mut stats = None;
        let (pixels, _) = gpu
            .readback_with(&canvas, |q, e, t, size| {
                stats = Some(r.render(q, e, t, size, camera).unwrap());
                Ok(true)
            })
            .unwrap();
        let p = 4 * (32 * 64 + 32);
        assert_eq!(pixels[p + 3], 255);
        ([pixels[p], pixels[p + 1], pixels[p + 2]], stats.unwrap())
    };
    let check = |got: [u8; 3], want: [u8; 3]| {
        assert!(
            got.iter().zip(want).all(|(&a, b)| a.abs_diff(b) <= 2),
            "{got:?} vs {want:?}"
        )
    };
    // Through half-red, then half-green, to the dark clear color. Same ID
    // neighbors must not deposit a second layer. A cutout has no depth here.
    upload(&mut renderer, 0, 1, &[(2, 2), (9, 1), (10, 1), (14, 4)]);
    let (front, stats) = sample(&mut renderer, true);
    check(front, [188, 139, 32]);
    assert_eq!(stats.blended_draws, 1);
    let (repeat, stats) = sample(&mut renderer, true);
    assert_eq!(front, repeat);
    assert_eq!((stats.order_bytes, stats.uniform_bytes), (0, 0));
    let (back, stats) = sample(&mut renderer, false);
    check(back, [138, 189, 32]);
    assert_eq!(stats.uniform_bytes, 80);
    assert!(stats.order_bytes > 0);
    // Separate regions, deliberately uploaded in reverse order.
    renderer.clear();
    upload(&mut renderer, 1, 2, &[(2, 1)]);
    upload(&mut renderer, 0, 2, &[(2, 2)]);
    let (split, stats) = sample(&mut renderer, true);
    assert_eq!(stats.blended_draws, 2);
    assert_eq!(split, front);
    assert_eq!(sample(&mut renderer, false).0, back);
    upload(&mut renderer, 0, 3, &[(2, 2), (5, 3)]);
    check(sample(&mut renderer, true).0, [188, 0, 187]);
    upload(&mut renderer, 1, 4, &[(2, 1), (5, 3)]);
    assert_eq!(sample(&mut renderer, true).0, [0, 0, 255]);
    renderer.clear_materials();
    assert_eq!(sample(&mut renderer, true).1.resident_bytes, 0);
}

#[test]
#[ignore = "requires a wgpu adapter, run with --ignored"]
fn gpu_cutouts_keep_background_depth_and_rebuild_only_on_policy_change() {
    use kestrel_scene::{
        gpu::Camera,
        material::Materials,
        session::{Budget, Frame, Scene},
    };
    use std::sync::Arc;
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("assets/minecraft/textures/blocks");
    std::fs::create_dir_all(&root).unwrap();
    let mut bytes = Vec::new();
    let mut encoder = png::Encoder::new(&mut bytes, 2, 4);
    encoder.set_color(png::ColorType::Rgba);
    encoder
        .write_header()
        .unwrap()
        .write_image_data(
            &[127, 128, 127, 128, 255, 0, 255, 0]
                .map(|alpha| [0, 255, 0, alpha])
                .concat(),
        )
        .unwrap();
    std::fs::write(root.join("screen.png"), bytes).unwrap();
    std::fs::write(
        root.join("screen.png.mcmeta"),
        br#"{"animation":{"frametime":4,"interpolate":true}}"#,
    )
    .unwrap();
    let load = |ids: &[u8]| {
        resources::PreparedResources::with_cutouts(
            Some(tmp.path()),
            &[],
            &[(2, "blocks/screen")],
            None,
            ids,
        )
    };
    assert!(load(&[]).is_err());
    let mut gpu = capture::Offscreen::new().unwrap();
    let mut palette = [[255; 4]; 256];
    palette[1] = [255, 0, 0, 255];
    let mut scene = Scene::new(gpu.device(), capture::FORMAT, 1, palette);
    let epoch = scene.epoch();
    let mut cells = [1; 4096];
    cells[15 * 256..].fill(2);
    scene
        .update(&epoch, 0, [0; 3], Some(Arc::new(cells)))
        .unwrap();
    let mut canvas = Canvas::new();
    canvas.reset(512, 512);
    let mut number = 0;
    let mut render = |gpu: &mut capture::Offscreen, scene: &mut Scene, budget: Budget| {
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            number += 1;
            let mut stats = None;
            let (pixels, _) = gpu
                .readback_with(&canvas, |q, e, t, _| {
                    stats = Some(
                        scene
                            .render(
                                q,
                                e,
                                Frame {
                                    number,
                                    epoch: &epoch,
                                    target: t,
                                    budget,
                                    camera: Camera {
                                        eye: [8., 8., 32.],
                                        yaw: 0.,
                                        pitch: 0.,
                                        fov_y: std::f32::consts::FRAC_PI_2,
                                        near: 0.1,
                                        far: 90.,
                                    },
                                },
                            )
                            .unwrap(),
                    );
                    Ok(true)
                })
                .unwrap();
            let stats = stats.unwrap();
            if stats.pending == 0 || budget.regions == 0 {
                let samples = [260, 268, 276].map(|x: usize| {
                    let i = 4 * (512 * 260 + x);
                    [pixels[i], pixels[i + 1], pixels[i + 2]]
                });
                return (samples, stats);
            }
            assert!(Instant::now() < deadline);
        }
    };
    let normal = Budget::default();
    let (solid, _) = render(&mut gpu, &mut scene, normal);
    assert_eq!(solid[0], solid[1]);
    assert!(solid[0][0] > 150 && solid[0][1] > 150);
    scene
        .set_materials(&epoch, gpu.queue(), load(&[2]).unwrap().materials)
        .unwrap();
    let (_, queued) = render(
        &mut gpu,
        &mut scene,
        Budget {
            bytes: 0,
            regions: 0,
        },
    );
    assert_eq!((queued.pending, queued.geometry.draws), (1, 0));
    let ([red, green, next], stats) = render(&mut gpu, &mut scene, normal);
    assert_eq!(next, red);
    assert_eq!(stats.geometry.draws, 1);
    assert!(red[0] > 150 && red[1..] == [0, 0], "{red:?}");
    assert_eq!(green, [0, red[0], 0]);
    assert_eq!(scene.texture_tick(&epoch, gpu.queue(), 1), Ok(16));
    let (changed, stats) = render(&mut gpu, &mut scene, normal);
    assert_eq!(changed, [green, red, green]);
    assert_eq!(stats.uploaded, 0);
    scene
        .set_materials(&epoch, gpu.queue(), load(&[2]).unwrap().materials)
        .unwrap();
    let (reloaded, stats) = render(&mut gpu, &mut scene, normal);
    assert_eq!((reloaded, stats.uploaded), ([red, green, red], 0));
    scene
        .set_materials(&epoch, gpu.queue(), Arc::new(Materials::default()))
        .unwrap();
    assert_eq!(render(&mut gpu, &mut scene, normal).0, solid);

    // The +Z faces are on the second index page. Check real pixel output.
    let white = tile_png(&[255; 16]);
    let masks =
        Materials::decode_with_cutouts([(1, white.as_slice(), None), (2, &white, None)], &[1, 2])
            .unwrap();
    scene
        .set_materials(&epoch, gpu.queue(), Arc::new(masks))
        .unwrap();
    let dense = std::array::from_fn(|i| 1 + ((i ^ (i >> 4) ^ (i >> 8)) & 1) as u8);
    scene
        .update(&epoch, 1, [0; 3], Some(Arc::new(dense)))
        .unwrap();
    let (front, stats) = render(&mut gpu, &mut scene, normal);
    // At z=15 the samples hit (8,7), (8,7), (9,7) respectively.
    assert_eq!(front, [red, red, solid[2]]);
    assert_eq!(
        (
            stats.geometry.draws,
            stats.geometry.triangles,
            stats.uploaded
        ),
        (2, 49_152, 1_081_356)
    );
}

#[test]
#[ignore = "requires a wgpu adapter, run with --ignored"]
fn gpu_repeating_materials() {
    use kestrel_scene::{
        gpu::{Camera, Renderer},
        material::Materials,
        mesh::mesh,
        stream::Ready,
    };
    let mut gpu = capture::Offscreen::new().unwrap();
    let mut scene = Renderer::new(gpu.device(), capture::FORMAT);
    let mut canvas = Canvas::new();
    canvas.reset(512, 512);
    // One merged front face projects to 256 square pixels per cell.
    let camera = Camera {
        eye: [8., 8., 32.],
        yaw: 0.,
        pitch: 0.,
        fov_y: std::f32::consts::FRAC_PI_2,
        near: 0.1,
        far: 90.,
    };
    let batch = Ready {
        region: [0; 3],
        revision: 1,
        mesh: mesh(&[255; 4096], &[[255; 4]; 256], [None; 6]),
    };
    assert_eq!(scene.upload(&batch), Ok(276));
    let render = |gpu: &mut capture::Offscreen, scene: &mut Renderer| {
        gpu.readback_with(&canvas, |q, e, t, size| {
            let stats = scene.render(q, e, t, size, camera).unwrap();
            assert_eq!(
                (stats.draws, stats.triangles, stats.resident_bytes),
                (1, 12, 276)
            );
            Ok(true)
        })
        .unwrap()
        .0
    };
    let tile = tile_png(&[
        255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 255, 255, 255, 255,
    ]);
    let other = tile_png(&[0; 4].map(|_| [0, 0, 0, 255]).concat());
    let layers = Materials::decode([(2, other.as_slice()), (255, tile.as_slice())]).unwrap();
    scene.set_materials(gpu.queue(), &layers);
    let pixels = render(&mut gpu, &mut scene);
    let pixel = |x: usize, y: usize| {
        let i = 4 * (y * 512 + x);
        &pixels[i..i + 3]
    };
    assert!(pixel(132, 132)[0] > 150 && pixel(132, 132)[1..] == [0, 0]);
    assert!(pixel(140, 132)[1] > 150 && pixel(132, 140)[2] > 150);
    assert_eq!(pixel(132, 132), pixel(148, 148));
    if let Some(path) = std::env::var_os("KESTREL_TEST_TILE") {
        let bytes = kestrel_store::read_local_png(std::path::Path::new(&path)).unwrap();
        let local = Materials::decode([(255, bytes.as_slice())]).unwrap();
        scene.set_materials(gpu.queue(), &local);
        let image = render(&mut gpu, &mut scene);
        let rows = image.as_chunks::<2048>().0;
        let mut colors = std::collections::HashSet::new();
        for y in 128..144 {
            let cell = &rows[y][512..576];
            assert_eq!(cell, &rows[y][576..640]);
            assert_eq!(cell, &rows[y + 16][512..576]);
            colors.extend(cell.as_chunks::<4>().0.iter().copied());
        }
        assert!(colors.len() > 1);
        eprintln!(
            "Local tile repeated on both axes with {} colors in one draw",
            colors.len()
        );
    }
    scene.clear_materials();
    let restored = render(&mut gpu, &mut scene);
    let i = 4 * (132 * 512 + 132);
    assert_eq!(&restored[i..i + 3], pixel(140, 140));
}

fn font_fixture() -> Vec<u8> {
    let mut rgba = vec![0u8; 128 * 128 * 4];
    // A synthetic asymmetrical mask at ASCII A. The adjacent tile is blank.
    for y in 0..8 {
        for x in 0..3 {
            rgba[4 * ((32 + y) * 128 + 8 + x) + 3] = 255;
        }
    }
    let mut png = vec![];
    let mut encoder = png::Encoder::new(&mut png, 128, 128);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder
        .write_header()
        .unwrap()
        .write_image_data(&rgba)
        .unwrap();
    png
}

#[test]
#[ignore = "requires a wgpu adapter, run with --ignored"]
fn gpu_local_bitmap_selection_cache_and_fallback() {
    use kestrel_styles::FontFamily::{Interface, Resource};
    let font = bitmap::BitmapFont::decode(&font_fixture()).unwrap();
    let mut c = Canvas::new();
    c.reset(128, 64);
    c.hud_font = Some(std::sync::Arc::new(font));
    assert_eq!(c.hud_measure("A ", 16., Resource), 16.);
    assert_eq!(
        c.hud_measure("B–", 16., Resource),
        Canvas::measure("B–", 16.)
    );
    assert_eq!(
        c.hud_measure("A", 16., Interface),
        Canvas::measure("A", 16.)
    );
    let measured = c.hud_measure("A B", 16., Resource);
    assert_eq!(
        c.hud_text([4., 4.], "A B", 16., [255, 0, 0, 255], Resource),
        measured
    );
    let mut session = capture::Offscreen::new().unwrap();
    let (pixels, first) = session.readback(&c).unwrap();
    assert_eq!(
        (first.font_bytes, first.draws, first.instances),
        (128 * 128, 1, 2)
    );
    for y in 0..24 {
        for x in 0..16 {
            let on = (4..10).contains(&x) && (4..20).contains(&y);
            assert_eq!(pixels[(y * 128 + x) * 4], if on { 255 } else { 0 });
        }
    }
    let (again, steady) = session.readback(&c).unwrap();
    assert_eq!(steady.font_bytes + steady.uploaded_bytes, 0);
    assert!(pixels == again);
    c.reset(128, 64);
    c.hud_text([4., 4.], "A B", 16., [255, 0, 0, 255], Resource);
    let (fallback, removed) = session.readback(&c).unwrap();
    assert_eq!(removed.font_bytes, 1);
    assert!(fallback != pixels);
    c.reset(128, 64);
    c.text([4., 4.], "A B", 16., [255, 0, 0, 255]);
    let (standard, _) = session.readback(&c).unwrap();
    assert!(fallback == standard);
}

#[test]
fn background_switch_and_edit_respect_profile_and_safe_mode() {
    use kestrel_runtime::theme::Theme;
    let (tmp, mut studio, mut canvas) = setup();
    let file = tmp.path().join("image.ktheme");
    let png = tile_png(&[18, 42, 99, 255].repeat(4));
    let mut profile = studio.store.share(1).unwrap();
    Theme::export_with_images(
        &file,
        &profile.kss,
        "fps",
        None,
        &profile.backgrounds,
        [Some(&png), None],
    )
    .unwrap();
    let theme = Theme::read(&file).unwrap();
    profile.name = "Image test".into();
    profile.kss = theme.apply(&profile.kss, "fps").unwrap();
    profile.backgrounds = theme.overlay_images(&profile.backgrounds, "fps").unwrap();
    let id = studio.store.add(None, profile).unwrap();
    studio.store.save().unwrap();
    studio.choose(id).unwrap();
    studio.draw(&mut canvas);
    assert_eq!(
        canvas.images[0].as_ref().unwrap().rgba,
        [18, 42, 99, 255].repeat(4)
    );
    assert!(canvas.images[1].is_none());
    studio
        .editor
        .set("fps", false, "background-size", "contain")
        .unwrap();
    studio.save().unwrap();
    let safe = Studio::open_safe_mode(tmp.path()).unwrap();
    assert!(safe.images.iter().all(Option::is_none));
    let restored = Studio::open_capture(tmp.path(), None).unwrap();
    assert_eq!(
        restored.images[0].as_ref().unwrap().rgba,
        [18, 42, 99, 255].repeat(4)
    );
    assert_eq!(
        restored.editor.style("fps", false).background_size,
        kestrel_styles::BackgroundSize::Contain
    );
    studio.choose(1).unwrap();
    canvas.reset(800, 600);
    studio.draw(&mut canvas);
    assert!(canvas.images.iter().all(Option::is_none));
    studio
        .editor
        .set("fps", false, "background-image", "asset(self)")
        .unwrap();
    assert!(
        studio
            .save()
            .unwrap_err()
            .to_string()
            .contains("Missing fps.png")
    );
    assert_eq!(
        Store::open_existing(tmp.path()).unwrap().selected().kss,
        DEFAULT
    );
}

#[test]
fn theme_capture_uses_an_existing_profile_without_enabling_guests_or_saving() {
    use std::fs;
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let data = root.join("data");
    let folder = root.join("theme");
    fs::create_dir(&folder).unwrap();
    fs::write(
        folder.join("theme.json"),
        br#"{"format":1,"elements":["fps"],"preview":false}"#,
    )
    .unwrap();
    fs::write(folder.join("style.kss"), "#fps { x: 88px; y: 54px; }").unwrap();
    assert!(Studio::preview_theme(&data, &folder, "fps").is_err());
    assert!(!data.exists());

    let mut store = Store::open(&data).unwrap();
    store
        .set_kss(1, "#fps { x: 12px; } #keystrokes { x: 400px; }")
        .unwrap();
    store
        .set_references(
            1,
            References {
                plugins: vec!["keystrokes".into()],
                ..Default::default()
            },
        )
        .unwrap();
    store.save().unwrap();
    let saved = fs::read(data.join("profiles.json")).unwrap();
    let mut studio = Studio::preview_theme(&data, &folder, "fps").unwrap();
    assert_eq!(studio.signals.available(), [false, false]);
    assert_eq!(studio.visible, [false, true]);
    assert_eq!(studio.editor.style("fps", false).x, 88.);
    assert_eq!(studio.editor.style("keystrokes", false).x, 400.);
    let mut canvas = Canvas::new();
    canvas.reset(900, 640);
    studio.draw_clean_capture(&mut canvas, None);
    assert_eq!(studio.bounds[0], [0.; 4]);
    assert_eq!(studio.bounds[1][0], 400.);
    assert_eq!(fs::read(data.join("profiles.json")).unwrap(), saved);
    assert!(Studio::preview_theme(&data, &folder, "keystrokes").is_err());
}
