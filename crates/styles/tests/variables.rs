use kestrel_styles::{Editor, Layer, Sheet};

#[test]
fn shared_values_update_together_and_local_edits_preserve_exact_bytes() {
    let source = concat!(
        "/* 🍊 */\r\n* { --ink: #456; --unit: 4px; }\r\n",
        "#fps { color: /* ; var(fake) */ var(--ink); padding: calc(var(--unit) * 2); }\r\n",
        "#key { border: var(--unit) solid var(--ink); }\r\n"
    );
    let mut editor = Editor::new(source).unwrap();
    assert_eq!(editor.style("fps", false).padding, 8.);
    let updated = source.replace("#456", "#abc").replace("4px", "6px");
    editor.edit(&updated).unwrap();
    let fps = editor.style("fps", false);
    let border = editor.style("key", false).border.unwrap();
    assert_eq!(fps.color, [170, 187, 204, 255]);
    assert_eq!(border.color, fps.color);
    assert_eq!((fps.padding, border.width), (12., 6.));
    editor.set_visual("fps", false, "color", "#fff").unwrap();
    let scoped = format!("{updated}#fps {{ color: #fff; }}\r\n");
    assert_eq!(editor.source(), scoped);
    assert_eq!(editor.style("key", false).border, Some(border));
    assert!(editor.undo());
    assert_eq!(editor.source(), updated);
    assert!(editor.undo());
    assert_eq!(editor.source(), source);
    assert!(editor.redo() && editor.redo());
    assert_eq!(editor.source(), scoped);
}

#[test]
fn universal_consumers_resolve_after_each_node_and_state_cascades() {
    let global = "* { x: var(--x); y: var(--y, 1px); --x: var(--base); --base: 2px; }
        :pressed { --base: 3px; }
        #key { --base: 4px; --base: 5px; &:pressed { --base: 6px; } }";
    let sheet = Sheet::from_layers([
        (Layer::User, "* { --y: 9px; }"),
        (Layer::Plugin, "#key:pressed { --y: 7px; }"),
        (Layer::Global, global),
    ])
    .unwrap();
    for (id, pressed, x) in [
        ("else", false, 2.),
        ("else", true, 3.),
        ("key", false, 5.),
        ("key", true, 6.),
    ] {
        let style = sheet.resolve(id, pressed);
        assert_eq!((style.x, style.y), (x, 9.));
        let (layer, span) = sheet.origin(id, pressed, "x").unwrap();
        assert_eq!(layer, Layer::Global);
        assert_eq!(&global[span], "var(--x)");
        let (layer, span) = sheet.origin(id, pressed, "--base").unwrap();
        assert_eq!(layer, Layer::Global);
        assert_eq!(&global[span], format!("{x}px"));
        assert_eq!(sheet.origin(id, pressed, "--y").unwrap().0, Layer::User);
        assert!(sheet.origin(id, pressed, "--missing").is_none());
    }
}

#[test]
fn nested_fallback_comma_groups_and_compound_values_are_typed() {
    let sheet = Sheet::parse("* {
        --accent: #abc; --pair: 1px 2px;
        background: var(--Accent, linear-gradient(45deg,var(--accent, var(--unused)),var(--alt, #234)));
        border-radius: var(--pair) var(--large, 4px 8px);
        box-shadow: var(--pair) var(--accent);
        padding: var(--missing, var(--also-missing, max(4px, 8px)));
    }").unwrap();
    let style = sheet.resolve("fps", true);
    let gradient = style.gradient.unwrap();
    assert_eq!(gradient.start, [170, 187, 204, 255]);
    assert_eq!(gradient.end, [34, 51, 68, 255]);
    assert_eq!(style.shadow.unwrap().color, gradient.start);
    assert_eq!(style.corner_radii, Some([1., 2., 4., 8.]));
    assert_eq!(style.padding, 8.);
}

#[test]
fn invalid_drafts_keep_last_preview_and_source_even_on_dormant_edges() {
    let source = "* { --ink: #abc; color: var(--ink); }";
    let mut editor = Editor::new(source).unwrap();
    let style = editor.style("fps", false);
    for invalid in [
        "--bad: var(--bad, 4px);",
        "--ok: 4px; --a: var(--ok, var(--b)); --b: var(--a);",
        "--ink: 4px; color: var(--ink, #fff);",
        "--ink: #fff; x: var(--ink); x: 2px;",
        "--9: #fff;",
        "--a: ;",
        "--a: 1px,;",
        "--a: calc(3px + );",
        "color: var(--ink, ,);",
        "--a: url(remote);",
        "color: var(ink);",
        "color: var(--ink,);",
        "color: var(--ink, url(foo));",
        "color: var(--ink;",
        "x: var(--lost);",
        "--width: 5; x: var(--width)px;",
        "--width: 5px; border-radius: var(--width)2px;",
        "padding: calc(1px / var(--zero, 0));",
        "opacity: var(--accent, 1.01);",
        "padding: var(--🔥);",
    ] {
        let draft = format!("{source}\r\n#other:pressed {{ /* 🪶 */ {invalid} }}");
        let err = editor.edit(&draft).expect_err(invalid);
        assert!(draft.get(err.span).is_some());
        assert_eq!(editor.source(), source);
        assert_eq!(editor.draft(), draft);
        assert_eq!(editor.style("fps", false), style);
        assert!(editor.set("fps", false, "color", "#000").is_err());
        assert!(!editor.undo());
    }
    editor.discard_draft();
    assert_eq!(editor.source(), source);
}

#[test]
fn diagnostic_chains_and_offsets_use_the_authored_layer() {
    let source = "/* 🦅 */\r\n#fps { --a: var(--b); --b: var(--a); }";
    let d = Sheet::from_layers([(Layer::Plugin, source)]).unwrap_err();
    assert!(d.message.contains("--a -> --b -> --a"));
    assert_eq!(d.layer, Layer::Plugin);
    assert_eq!(&source[d.span], "var(--b)");
    let bad = "#fps { /* 🍁 */ padding: var(--lost); }";
    let d = Sheet::parse(bad).unwrap_err();
    assert!(d.message.contains("--lost"));
    assert_eq!(d.column, "#fps { /* 🍁 */ padding: ".chars().count() + 1);
    assert_eq!(&bad[d.span], "var(--lost)");
}

#[test]
fn cap_nested_and_cached_references_and_exponential_fanout() {
    let nested = |n| format!("*{{x:{}1px{};}}", "var(--x,".repeat(n), ")".repeat(n));
    assert!(Sheet::parse(&nested(16)).is_ok());
    assert!(Sheet::parse(&nested(17)).is_err());
    let mut chain = String::from("* { --x0: 4px;");
    for i in 1..=16 {
        chain.push_str(&format!("--x{i}:var(--x{});", i - 1));
    }
    assert!(Sheet::parse(&format!("{chain}x: var(--x15);}}")).is_ok());
    assert!(Sheet::parse(&format!("{chain}x: var(--x16);}}")).is_err());

    // 1 + 2 + ... + 32,768 tokens, plus one last literal.
    let mut fanout = String::from("* { --x0: 0;");
    for i in 1..=15 {
        fanout.push_str(&format!("--x{i}:var(--x{0}) var(--x{0});", i - 1));
    }
    fanout.push_str("--last: 0;");
    assert!(Sheet::parse(&format!("{fanout}}}")).is_ok());
    let d = Sheet::parse(&format!("{fanout}--extra:0;}}")).unwrap_err();
    assert!(d.message.contains("expansion limit"));
}

#[test]
fn values_are_atomically_checked_across_targets_and_pressed_states() {
    let src = "* { --size: 2px; padding: var(--size); } #a, #b { x: calc(2*var(--size)-1px); }";
    let mut editor = Editor::new(src).unwrap();
    assert_eq!(editor.style("a", true).x, 3.);
    editor
        .edit(&format!("{src} #a:pressed {{ --size: 3px; }}"))
        .unwrap();
    let saved = editor.source().to_owned();
    assert_eq!(editor.style("a", true).x, 5.);
    assert_eq!(editor.style("a", false).x, 3.);
    assert_eq!(editor.style("b", true).x, 3.);
    for invalid in ["#a:pressed { --size: -1px; }", "#b { --size: #abc; }"] {
        assert!(editor.edit(&format!("{src} {invalid}")).is_err());
        assert_eq!(editor.source(), saved);
        assert_eq!(editor.style("a", true).x, 5.);
    }
}
