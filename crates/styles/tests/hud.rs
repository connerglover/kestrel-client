use kestrel_styles::{
    Editor, Layer, MAX_DECLARATIONS, MAX_RULES, MAX_SOURCE_BYTES, Sheet, Style, resolve,
};

#[test]
fn typed_values_and_selector_lists() {
    let src = " #fps, #keystrokes { x: -2.25px; y: 0; padding: 1px; font-size: 14px;
    border-radius: 2px; opacity: .85; scale: 2; color: #bad; background: #10223340; } ";
    for id in ["fps", "keystrokes"] {
        assert_eq!(
            resolve(src, id, false).unwrap(),
            Style {
                x: -2.25,
                y: 0.,
                font_size: 14.,
                padding: 1.,
                border_radius: 2.,
                opacity: 0.85,
                scale: 2.,
                color: [187, 170, 221, 255],
                background: [16, 34, 51, 64],
                ..Style::default()
            }
        );
    }
    assert_eq!(resolve(src, "elsewhere", false).unwrap(), Style::default());
}

#[test]
fn scope_precedes_specificity_which_precedes_order() {
    let user = "* { color:#f000; } #key { opacity: .25; &:pressed { opacity:1; } opacity:.5; }";
    let sheet = Sheet::from_layers([
        (Layer::User, user),
        (Layer::Plugin, "#key:pressed { color:#abc; x:1px; }"),
        (Layer::Framework, "*{ x:9px; opacity:.75; }"),
        (Layer::Global, "#key { y:1px; } :pressed { y:2px; }"),
    ])
    .unwrap();
    let pressed = sheet.resolve("key", true);
    assert_eq!(pressed.color, [255, 0, 0, 0]);
    assert_eq!((pressed.x, pressed.y, pressed.opacity), (1., 1., 1.));
    let released = sheet.resolve("key", false);
    assert_eq!((released.x, released.y, released.opacity), (9., 1., 0.5));
    assert_eq!(sheet.resolve("other", true).y, 2.);
    let (layer, range) = sheet.origin("key", false, "opacity").unwrap();
    assert_eq!(layer, Layer::User);
    assert_eq!(&user[range], ".5");
    assert!(Sheet::from_layers([(Layer::User, user), (Layer::User, user)]).is_err());
}

#[test]
fn unknown_and_unsafe_values_fail_atomically_even_if_overridden() {
    for invalid in [
        "opacity: 1.001",
        "opacity: -1",
        "opacity: 1px",
        "font-size: 257px",
        "font-size: 0",
        "color: #aaaab",
        "color: #+f00bb",
        "color: #🍁",
        "background: url(a)",
        "padding: -1px",
        "x: 5",
        "x: 1000001px",
        "x: 1e4px",
        "y: NaNpx",
        "scale: 0",
        "scale: inf",
        "position: fixed",
        "grant: allow",
        "opacity:1 !important",
        "x: 1.2.3px",
    ] {
        let source = format!("#unused:pressed {{ {invalid}; opacity:1; }}");
        assert!(resolve(&source, "fps", false).is_err(), "{invalid}");
    }
}

#[test]
fn rejects_incomplete_rules_unbounded_syntax_and_bad_identifiers() {
    for source in [
        "/*",
        "@import \"other\";",
        "#fps { x: 1px;",
        "#fps { x: 1px }",
        "#fps { color: ; }",
        "## { }",
        "#9{ }",
        "#fps:hover{ }",
        "#id { &:pressed { &:pressed { } } }",
        "#fps{ y:2/* gap */px; }",
        "*{} }",
        "#a,{}",
    ] {
        assert!(Sheet::parse(source).is_err(), "{source}");
    }
}

#[test]
fn utf8_spans_report_the_value_and_survive_bad_input() {
    let src = "/* café */\r\n#fps { /* 🍂 */ color: #zzz; }";
    let d = Sheet::parse(src).unwrap_err();
    assert_eq!(&src[d.span.clone()], "#zzz");
    assert_eq!(d.line, 2);
    assert_eq!(d.column, "#fps { /* 🍂 */ color: ".chars().count() + 1);
    assert!(d.to_string().contains("User 2:"));
    let d = Sheet::parse("#fps { 🧡 }").unwrap_err();
    assert_eq!(&"#fps { 🧡 }"[d.span], "🧡");
}

#[test]
fn comments_and_crlf_survive_minimal_edits_undo_and_redo() {
    let source = "/* 🍊 */\r\n#fps { x: 5px; x: /*x*/ 12px /* suffix */; }\r\n";
    let mut editor = Editor::new(source).unwrap();
    editor.set("fps", false, "x", "-17px").unwrap();
    assert_eq!(editor.source(), source.replace("12px", "-17px"));
    assert_eq!(editor.style("fps", false).x, -17.);
    assert!(editor.undo());
    assert_eq!(editor.source(), source);
    assert!(editor.redo());
    assert_eq!(editor.source(), source.replace("12px", "-17px"));
    assert!(editor.undo());
    editor.edit("#fps { x: 0px; }").unwrap();
    assert!(!editor.redo());
}

#[test]
fn shared_and_nested_sources_gain_scoped_state_overrides() {
    let src = "#a, #b { background:#abc; &:pressed { background:#456; } }\r\n";
    let mut e = Editor::new(src).unwrap();
    e.set("a", true, "background", "#ffff00").unwrap();
    assert_eq!(
        e.source(),
        format!("{src}#a:pressed {{ background: #ffff00; }}\r\n")
    );
    assert_eq!(e.style("a", true).background, [255, 255, 0, 255]);
    assert_eq!(e.style("b", true).background, [68, 85, 102, 255]);
    assert_eq!(e.style("a", false), e.style("b", false));
    e.set("a", true, "background", "#ff0000").unwrap();
    assert_eq!(e.source().matches("#a:pressed").count(), 1);
    assert_eq!(e.style("a", true).background, [255, 0, 0, 255]);
}

#[test]
fn invalid_draft_retains_good_source_and_disables_visual_changes() {
    let mut e = Editor::new("*{x:0;}").unwrap();
    e.set("fps", false, "x", "4px").unwrap();
    let good = e.source().to_owned();
    let draft = "#fps { x: -1e99px; }";
    let d = e.edit(draft).unwrap_err();
    assert_eq!(e.diagnostic(), Some(&d));
    assert_eq!(e.draft(), draft);
    assert_eq!(e.source(), good);
    assert_eq!(e.style("fps", false).x, 4.);
    assert!(!e.undo());
    assert!(e.set("fps", false, "x", "2px").is_err());
    e.discard_draft();
    assert_eq!(e.draft(), good);
    e.edit("#fps{x: 8px;}").unwrap();
    assert!(e.undo());
    assert_eq!(e.draft(), good);
}

#[test]
fn visual_edits_do_not_accept_selector_or_declaration_injection() {
    let mut e = Editor::new("").unwrap();
    for (id, name, value) in [
        ("a,#b", "x", "1px"),
        ("a", "x", "1px; y:9px"),
        ("a", "x:0;y", "1px"),
        ("a", "color", "#123; } #b{ color:#321"),
    ] {
        assert!(e.set(id, false, name, value).is_err());
        assert_eq!(e.source(), "");
    }
}

#[test]
fn caps_cover_inclusive_boundary_and_selector_fanout() {
    let bytes = " ".repeat(MAX_SOURCE_BYTES);
    assert!(Sheet::parse(&bytes).is_ok());
    assert!(Sheet::parse(&(bytes + " ")).is_err());
    let rules = "#a{}".repeat(MAX_RULES);
    assert!(Sheet::parse(&rules).is_ok());
    assert!(Sheet::parse(&(rules + "*{}")).is_err());
    let list = "#a,".repeat(MAX_RULES - 1) + "#b";
    let declarations = "x:1px;".repeat(MAX_DECLARATIONS / MAX_RULES);
    assert_eq!(
        resolve(&format!("{list}{{{declarations}}}"), "b", false)
            .unwrap()
            .x,
        1.
    );
    assert!(Sheet::parse(&format!("{list}{{{declarations}y:1px;}}")).is_err());
}

#[test]
fn arbitrary_utf8_never_produces_invalid_diagnostic_spans() {
    for sample in [
        "#fps { color:#fff0; }",
        "/* sample */ #key:pressed { scale:.9; }",
    ] {
        for pos in 0..=sample.len() {
            for inserted in ["\0", "é", "🙂", "\n", "/", ";", " ", "}", "&:pressed{"] {
                let mut s = sample.to_owned();
                s.insert_str(pos, inserted);
                if let Err(d) = Sheet::parse(&s) {
                    assert!(s.get(d.span).is_some());
                }
            }
        }
    }
}

#[test]
fn math_has_precedence_dimension_checks_and_bounded_recursion() {
    let source = "#fps { x:calc(2px + 3px * 4); y:max(-1px, min(1px, 2px)); scale:clamp(.5, 6 / (2 + 1), 1.5); padding: calc(2 /* units */ * 4px); }";
    let v = resolve(source, "fps", false).unwrap();
    assert_eq!((v.x, v.y, v.scale, v.padding), (14., 1., 1.5, 8.));
    for bad in [
        "calc(2px + 2)",
        "calc(2px * 1px)",
        "calc(1px/0)",
        "calc(1px/1px)",
        "min(1px, 2)",
        "clamp(5px,2px,1px)",
        "calc(2px + )",
        "calc(1px /*)",
    ] {
        assert!(Sheet::parse(&format!("#fps{{x:{bad};}}")).is_err(), "{bad}");
    }
    let nested = |n| format!("#fps{{x:{}1px{};}}", "calc(".repeat(n), ")".repeat(n));
    assert!(Sheet::parse(&nested(16)).is_ok());
    assert!(Sheet::parse(&nested(17)).is_err());
}

#[test]
fn one_drag_is_one_reversible_transaction() {
    let source = "#fps { x:2px; y:14px; padding:calc(5px*2); }";
    let mut editor = Editor::new(source).unwrap();
    editor
        .set_many(
            "fps",
            false,
            &[
                ("y", "-4px"),
                ("x", "254px"),
                ("background", "#ffee66"),
                ("padding", "1px"),
            ],
        )
        .unwrap();
    let v = editor.style("fps", false);
    assert_eq!((v.x, v.y, v.padding), (254., -4., 1.));
    assert!(editor.source().contains("padding:calc(5px*2)"));
    let good = editor.source().to_string();
    assert!(
        editor
            .set_many("fps", false, &[("x", "2px"), ("y", "9cm")])
            .is_err()
    );
    assert_eq!(editor.source(), good);
    assert!(editor.undo());
    assert_eq!(editor.source(), source);
    assert!(!editor.undo());
    assert!(editor.redo());
    assert_eq!(editor.source(), good);
}

#[test]
fn font_choice_follows_the_cascade_and_never_opens_paths() {
    use kestrel_styles::FontFamily::*;
    let mut ed = Editor::new(
        "* { --face: interface; font-family: var(--face); } #fps { font-family:resource; }",
    )
    .unwrap();
    assert_eq!(ed.style("keys", false).font_family, Interface);
    assert_eq!(ed.style("fps", false).font_family, Resource);
    ed.set("fps", false, "font-family", "interface").unwrap();
    assert_eq!(ed.style("fps", false).font_family, Interface);
    for name in ["../font", "url(test)", "unknown", "interface2"] {
        assert!(ed.edit(&format!("#fps {{ font-family:{name}; }}")).is_err());
        assert_eq!(ed.style("fps", false).font_family, Interface);
    }
}
