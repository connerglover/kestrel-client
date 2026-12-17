use kestrel_styles::{Border, Editor, Layer, LinearGradient, Shadow, Sheet, resolve};

#[test]
fn offsets_are_signed_lengths_independent_of_layout_and_fit() {
    let src = "#a { x:80px; y:-20px; offset-x: -3px /* nudge */; }";
    let mut e = Editor::new(src).unwrap();
    let other = e.style("other", false);
    assert_eq!((other.offset_x, other.offset_y), (0., 0.));
    e.set_many(
        "a",
        false,
        &[("offset-x", "calc(5px / 2)"), ("offset-y", "-1.5px")],
    )
    .unwrap();
    let style = e.style("a", false);
    assert_eq!((style.x, style.y), (80., -20.));
    assert_eq!((style.offset_x, style.offset_y), (2.5, -1.5));
    assert!(e.source().contains("calc(5px / 2) /* nudge */"));
    for value in ["1", "1%", "1deg", "-1000001px", "calc(0px / 0)"] {
        assert!(e.set_visual("a", false, "offset-y", value).is_err());
        assert_eq!(e.style("a", false), style);
    }
    assert!(e.undo());
    assert_eq!(e.source(), src);
}

#[test]
fn simple_controls_preserve_other_stops_and_corners_with_exact_rollback() {
    let src = "#a { background:linear-gradient(calc(-45deg / 2), /* sky */ #f0c, #1234);\r\n    border-radius: 5px /* top */ 2px; }\r\n";
    let mut e = Editor::new(src).unwrap();
    let initial = e.style("a", false);
    e.set_visual("a", false, "background", "#abc8").unwrap();
    let swatch = e.source().to_owned();
    e.set_visual("a", false, "border-radius", "8px").unwrap();
    let changed = e.source().to_owned();
    assert!(changed.starts_with(src));
    assert!(changed.ends_with("}\r\n"));
    let style = resolve(&changed, "a", false).unwrap();
    assert_eq!(
        style.gradient,
        Some(LinearGradient {
            start: [170, 187, 204, 136],
            ..initial.gradient.unwrap()
        })
    );
    assert_eq!(style.corner_radii, Some([8., 2., 5., 2.]));
    assert!(
        e.set_visual("a", false, "background", "#fff; x:1px")
            .is_err()
    );
    assert!(e.set_visual("a", false, "border-radius", "-4px").is_err());
    assert!(e.edit("#a{broken").is_err());
    assert!(e.set_visual("a", false, "background", "#fff").is_err());
    assert_eq!(e.source(), changed);
    e.discard_draft();
    assert!(e.undo());
    assert_eq!(e.source(), swatch);
    assert!(e.undo());
    assert_eq!(e.source(), src);
    assert!(e.redo() && e.redo());
    assert_eq!(e.source(), changed);
    e.set("a", false, "background", "#111").unwrap();
    e.set("a", false, "border-radius", "3px").unwrap();
    let plain = e.style("a", false);
    assert_eq!(plain.gradient, None);
    assert_eq!(plain.corner_radii, None);
    assert_eq!(plain.border_radius, 3.);
}

#[test]
fn explicit_compound_visual_edits_replace_the_entire_pressed_value() {
    let src = "#a, #b { background:linear-gradient(0deg,#fff,#222); border-radius:2px 4px; }";
    let mut e = Editor::new(src).unwrap();
    let base = e.style("a", false);
    e.set_visual("a", true, "background", "linear-gradient(90deg,#000,#ddd)")
        .unwrap();
    e.set_visual("a", true, "border-radius", "0 2px 8px 4px")
        .unwrap();
    e.set_visual("a", true, "offset-x", "3px").unwrap();
    let pressed = e.style("a", true);
    assert_eq!(pressed.gradient.unwrap().angle, 90.);
    assert_eq!(pressed.gradient.unwrap().end, [221, 221, 221, 255]);
    assert_eq!(pressed.corner_radii, Some([0., 2., 8., 4.]));
    assert_eq!(pressed.offset_x, 3.);
    assert_eq!(e.style("b", true), base);
    assert_eq!(e.style("a", false), base);
}

#[test]
fn radius_shorthand_fits_adjacent_pairs_without_distorting_corners() {
    for (value, corners) in [
        ("2px", [2.; 4]),
        ("2px 4px", [2., 4., 2., 4.]),
        ("2px 4px 6px", [2., 4., 6., 4.]),
        ("2px 4px 6px 0", [2., 4., 6., 0.]),
    ] {
        let source = format!("* {{ border-radius: {value}; }}");
        let style = resolve(&source, "panel", false).unwrap();
        assert_eq!(style.border_radius, 2.);
        assert_eq!(style.radii(100., 100.), corners);
    }
    let style = resolve("*{border-radius:2px 4px 6px 10px;}", "panel", false).unwrap();
    assert_eq!(style.radii(8., 100.), [1., 2., 3., 5.]);
    assert_eq!(style.radii(100., 6.), [1., 2., 3., 5.]);
    assert_eq!(style.radii(0., 6.), [0.; 4]);
}

#[test]
fn paint_round_trips_as_one_visual_edit_and_preserves_other_targets() {
    let src = "/* 🍁 */\r\n#a, #b { background: #fff; border-radius: 4px; }\r\n";
    let mut e = Editor::new(src).unwrap();
    let base = e.style("b", false);
    let changes = [
        ("background", "linear-gradient(135deg, #abc, #10203040)"),
        ("border-radius", "7px 0 3px 1px"),
        ("border", ".5px solid #abc8"),
        ("box-shadow", "-2px 6px 16px #0004"),
        ("opacity", ".75"),
    ];
    e.set_many("a", false, &changes).unwrap();
    let styled = e.style("a", false);
    let saved = e.source().to_owned();
    assert!(saved.starts_with(src));
    assert!(saved.ends_with("}\r\n"));
    assert_eq!(e.style("b", false), base);
    assert_eq!(styled.background, [170, 187, 204, 255]);
    assert_eq!(
        styled.gradient,
        Some(LinearGradient {
            angle: 135.,
            start: styled.background,
            end: [16, 32, 48, 64],
        })
    );
    assert_eq!(styled.corner_radii, Some([7., 0., 3., 1.]));
    assert_eq!(
        styled.border,
        Some(Border {
            width: 0.5,
            color: [170, 187, 204, 136]
        })
    );
    assert_eq!(
        styled.shadow,
        Some(Shadow {
            x: -2.,
            y: 6.,
            blur: 16.,
            color: [0, 0, 0, 68]
        })
    );
    assert_eq!(styled.opacity, 0.75);
    let sheet = Sheet::parse(&saved).unwrap();
    assert_eq!(sheet.resolve("a", false), styled);
    for (name, value) in changes {
        let (layer, span) = sheet.origin("a", false, name).unwrap();
        assert_eq!(layer, Layer::User);
        assert_eq!(&saved[span], value);
    }
    assert!(e.undo());
    assert_eq!(e.source(), src);
    assert!(!e.undo());
    assert!(e.redo());
    assert_eq!(e.source(), saved);
    let reset = [
        ("background", "#fff"),
        ("border-radius", "4px"),
        ("border", "none"),
        ("box-shadow", "none"),
        ("opacity", "1"),
    ];
    e.set_many("a", false, &reset).unwrap();
    assert_eq!(e.style("a", false), base);
    assert_eq!(e.source().matches("#a {").count(), 1);
    assert!(e.undo());
    assert_eq!(e.source(), saved);
}

#[test]
fn fill_and_effects_obey_layer_and_pressed_precedence_independently() {
    let global = "* { background: linear-gradient(-90deg,#123,#fff); border: 1px #fff;
        box-shadow: 0 1px #000; &:pressed { border: none; } }";
    let plugin = "#tile:pressed { background:#fff; box-shadow:none; }";
    let sheet = Sheet::from_layers([
        (Layer::User, "* { border:2px solid #999; }"),
        (Layer::Global, global),
        (Layer::Plugin, plugin),
    ])
    .unwrap();
    let normal = sheet.resolve("tile", false);
    assert_eq!(normal.gradient.unwrap().angle, -90.);
    assert_eq!(normal.shadow.unwrap().blur, 0.);
    let pressed = sheet.resolve("tile", true);
    assert_eq!(pressed.background, [255; 4]);
    assert_eq!(pressed.gradient, None);
    assert_eq!(pressed.shadow, None);
    assert_eq!(pressed.border.unwrap().width, 2.);
    assert_eq!(sheet.resolve("another", true), normal);
}

#[test]
fn visual_controls_accept_typed_math_and_preserve_commented_source() {
    let source = "#a { border-radius: 2px 8px /* trailing */; border: 1px /* hairline */ #fff; }";
    let mut e = Editor::new(source).unwrap();
    e.set_many(
        "a",
        false,
        &[
            ("border-radius", "calc(2px * 2) 0"),
            ("border", "max(1px, 2px) solid #abc"),
            ("box-shadow", "calc(1px - 2px) 0 clamp(2px,18px,16px) #444"),
            (
                "background",
                "linear-gradient(calc(2 * 45deg), /* start */ #fff, #aaa)",
            ),
        ],
    )
    .unwrap();
    let styled = e.style("a", false);
    assert_eq!(styled.radii(10., 10.), [4., 0., 4., 0.]);
    assert_eq!(styled.border.unwrap().width, 2.);
    assert_eq!(styled.shadow.unwrap().x, -1.);
    assert_eq!(styled.shadow.unwrap().blur, 16.);
    assert_eq!(styled.gradient.unwrap().angle, 90.);
    assert!(e.source().contains(" 0 /* trailing */"));
    assert!(e.source().contains("1px /* hairline */ #fff"));
    let old = e.source().to_owned();
    e.set("a", false, "background", "#000").unwrap();
    assert!(e.source().starts_with(&old));
    assert!(e.undo());
    assert_eq!(e.source(), old);
}

#[test]
fn invalid_paint_never_commits_through_either_editor_path() {
    let src = "#a { opacity:.9; border: 2px #000; }";
    let mut e = Editor::new(src).unwrap();
    let expected = e.style("a", false);
    for (name, value) in [
        ("background", "linear-gradient(0, #000, #fff)"),
        ("background", "linear-gradient(0px, #000, #fff)"),
        ("background", "linear-gradient(360deg,#fff)"),
        ("background", "linear-gradient(-91deg, #fff, #000, #fff)"),
        ("background", "linear-gradient(45deg, url(x), #112)"),
        ("background", "linear-gradient(45deg, #🍁, #112)"),
        (
            "background",
            "linear-gradient(calc(1deg + 2px), #fff, #fff)",
        ),
        (
            "background",
            "linear-gradient(calc(1deg * 2deg), #fff, #fff)",
        ),
        ("border-radius", "0 1px -2px 0"),
        ("border-radius", "0 0 0 0 0"),
        ("border-radius", "1px2px"),
        ("border", "1pxsolid #fff"),
        ("border", "1px solid#fff"),
        ("border", "-1px #fff"),
        ("border", "50% #fff"),
        ("border", "1px dashed #fff"),
        ("box-shadow", "0 0 -1px #123"),
        ("box-shadow", "0 0 16.00001px #123"),
        ("box-shadow", "0 0 0deg #123"),
        ("box-shadow", "0 0 4px 1px #000"),
        ("box-shadow", "1px 2px ☁"),
        ("opacity", "calc(2deg / 4)"),
    ] {
        assert!(
            e.set_many("a", false, &[("x", "20px"), (name, value)])
                .is_err(),
            "{value}"
        );
        let draft = format!("#a {{ {name}: {value}; }}");
        let err = e.edit(&draft).unwrap_err();
        assert!(draft.get(err.span).is_some());
        assert_eq!(e.draft(), draft);
        assert_eq!(e.source(), src);
        assert_eq!(e.style("a", false), expected);
        e.discard_draft();
    }
    for (name, injection) in [
        ("box-shadow", "none; x: 4px"),
        (
            "background",
            "linear-gradient(1deg,#fff,#000); } #b { x:1px",
        ),
        ("border", "1px solid #fff /*"),
    ] {
        assert!(e.set("a", false, name, injection).is_err());
        assert_eq!(e.source(), src);
    }
    assert!(!e.undo());
}

#[test]
fn local_background_images_roundtrip_and_keep_independent_pressed_values() {
    use kestrel_styles::{BackgroundSize, Editor, Sheet};
    let defaults = Sheet::default().resolve("fps", false);
    assert!(!defaults.background_image);
    assert_eq!(defaults.background_size, BackgroundSize::Cover);

    let original = "* { --image: asset(self); --fit: contain; background: #1234; }
        #fps {
            background-image: var(--image); background-size: var(--fit);
            &:pressed { background-image: none; background-size: tile; }
        }
        #keys { background-size: stretch; }";
    let sheet = Sheet::parse(original).unwrap();
    let normal = sheet.resolve("fps", false);
    let pressed = sheet.resolve("fps", true);
    assert!(normal.background_image);
    assert_eq!(normal.background_size, BackgroundSize::Contain);
    assert!(!pressed.background_image);
    assert_eq!(pressed.background_size, BackgroundSize::Tile);
    assert_eq!(normal.background, pressed.background);
    assert_eq!(
        sheet.resolve("keys", false).background_size,
        BackgroundSize::Stretch
    );

    let snapshot = sheet.snapshot(&["fps"]).unwrap();
    let merged = Sheet::parse(&format!(
        "#fps:pressed {{ background-image: asset(self); background-size: stretch; }}\n{snapshot}"
    ))
    .unwrap();
    assert_eq!(merged.resolve("fps", false), normal);
    assert_eq!(merged.resolve("fps", true), pressed);

    let mut editor = Editor::new(original).unwrap();
    editor
        .set_visual("fps", true, "background-image", "asset(self)")
        .unwrap();
    editor
        .set_visual("fps", true, "background-size", "cover")
        .unwrap();
    assert!(editor.style("fps", true).background_image);
    assert_eq!(
        editor.style("fps", true).background_size,
        BackgroundSize::Cover
    );
    assert_eq!(editor.style("fps", false), normal);
    assert_eq!(editor.style("keys", false), sheet.resolve("keys", false));
    assert!(editor.undo() && editor.undo());
    assert_eq!(editor.source(), original);
}

#[test]
fn background_image_grammar_does_not_accept_paths_or_urls() {
    use kestrel_styles::{Editor, Sheet};
    let mut editor = Editor::new("#fps { background-image: none; }").unwrap();
    let original = editor.source().to_owned();
    for value in [
        "url(https://example.invalid/image.png)",
        "asset(../image.png)",
        "asset(other)",
        "asset(self) asset(self)",
        "none; x: 200px",
    ] {
        assert!(
            editor
                .set_visual("fps", false, "background-image", value)
                .is_err()
        );
        assert_eq!(editor.source(), original);
    }
    for invalid in [
        "#fps { background-size: cover stretch; }",
        "#fps { background-size: 12px; }",
        "* { --bad: url(image.png); }",
        "#fps { background-image: var(--missing, asset(other)); }",
    ] {
        assert!(Sheet::parse(invalid).is_err(), "{invalid}");
    }
}
