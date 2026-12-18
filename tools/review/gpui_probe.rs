//! Headless boundary check. No platform initialization, window or game connection.
use gpui::{
    Action, BoxShadow, Div, Rgba, Styled, div, linear_color_stop, linear_gradient, point, px, rgba,
};
use kestrel_styles::{Editor, Style};

gpui::actions!(launcher, [Search, Customize, Play]);

fn color(value: [u8; 4]) -> Rgba {
    rgba(u32::from_be_bytes(value))
}

// A headless translation of box decoration only. Layout, host image
// resources and font selection belong to the calling view.
fn decorate(style: Style, width: f32, height: f32) -> Div {
    let [tl, tr, br, bl] = style.radii(width, height);
    let mut pane = div()
        .text_color(color(style.color))
        .text_size(px(style.font_size))
        .p(px(style.padding))
        .opacity(style.opacity)
        .rounded_tl(px(tl))
        .rounded_tr(px(tr))
        .rounded_br(px(br))
        .rounded_bl(px(bl));
    pane = match style.gradient {
        None => pane.bg(color(style.background)),
        Some(g) => pane.bg(linear_gradient(
            g.angle,
            linear_color_stop(color(g.start), 0.),
            linear_color_stop(color(g.end), 1.),
        )),
    };
    if let Some(b) = style.border {
        pane = pane.border(px(b.width)).border_color(color(b.color));
    }
    if let Some(s) = style.shadow {
        pane = pane.shadow(vec![BoxShadow {
            color: color(s.color).into(),
            offset: point(px(s.x), px(s.y)),
            blur_radius: px(s.blur),
            spread_radius: px(0.),
        }]);
    }
    pane
}

// The offline browser test checks these same fixtures against resolved CSS.
const DARK: &str = include_str!("slate-dark.kss");
const LIGHT: &str = include_str!("slate-light.kss");
const CONTROLS: &str = "
    #frame { background: var(--canvas); color: var(--chrome); }
    #paper { background: var(--paper); color: var(--chrome); border-radius: 12px; }
    #play { background: var(--accent); color: var(--on-accent);
            font-size: 18px; border-radius: 9px; box-shadow: 0px 2px 5px #0002; }
    #history, #history-off, #history-ring {
        background: #0000; color: var(--quiet); padding: 0px; border-radius: 9px;
    }
    #history-off { opacity: 0.34; }
    #history-ring { border: 2px solid var(--chrome); }
    #pin { background: var(--glass); color: var(--quiet); }
    #selected { background: var(--active); color: var(--chrome); }
    #search { background: var(--glass); color: var(--soft); border: 1px solid var(--rim); }
";

fn assert_paint(editor: &Editor, id: &str, fill: u32, ink: u32) {
    let mut pane = decorate(editor.style(id, false), 166., 54.);
    let actual = pane.style();
    assert_eq!(actual.background, Some(rgba(fill).into()), "{id}");
    assert_eq!(
        actual.text.as_ref().unwrap().color,
        Some(rgba(ink).into()),
        "{id}"
    );
}

#[test]
fn shared_slate_styles_and_undo() {
    let mut editor = Editor::new(&format!("{DARK}{CONTROLS}")).unwrap();
    let assert_dark = |editor: &Editor| {
        assert_paint(editor, "frame", 0x191919ff, 0xf5f5f5ff);
        assert_paint(editor, "paper", 0x232323ff, 0xf5f5f5ff);
        assert_paint(editor, "play", 0x83dbaaff, 0x101419ff);
    };
    assert_dark(&editor);
    editor.edit(&format!("{LIGHT}{CONTROLS}")).unwrap();
    assert_paint(&editor, "frame", 0xeaeaeaff, 0x202020ff);
    assert_paint(&editor, "paper", 0xffffffff, 0x202020ff);
    assert_paint(&editor, "play", 0x08603cff, 0xffffffff);
    assert!(editor.undo());
    assert_dark(&editor);
}

#[test]
fn slate_history_button_disabled_and_focus_paints() {
    // These are host-selected IDs. KSS 1 has no focus or disabled selector.
    // Keep the 2px inset outline separate from the control's own border.
    for (palette, quiet, chrome) in [
        (DARK, 0xdededeff, 0xf5f5f5ff),
        (LIGHT, 0x333333ff, 0x202020ff),
    ] {
        let editor = Editor::new(&format!("{palette}{CONTROLS}")).unwrap();
        for (id, opacity) in [("history", 1.), ("history-off", 0.34)] {
            assert_paint(&editor, id, 0, quiet);
            let mut button = decorate(editor.style(id, false), 31., 32.);
            assert_eq!(button.style().opacity, Some(opacity));
            assert!(button.style().border_color.is_none());
        }
        let mut ring = decorate(editor.style("history-ring", false), 31., 32.);
        let style = ring.style();
        assert_eq!(style.background, Some(rgba(0).into()));
        assert_eq!(style.border_color, Some(rgba(chrome).into()));
        assert_eq!(style.border_widths.left, Some(px(2.).into()));
        assert_eq!(style.corner_radii.top_left, Some(px(9.).into()));
    }
}

#[test]
fn slate_sidebar_and_search_keep_neutral_translucency() {
    for (palette, glass, active, rim, chrome, quiet, soft) in [
        (
            DARK, 0xffffff0c, 0xffffff20, 0xffffff1c, 0xf5f5f5ff, 0xdededeff, 0xbdbdbdff,
        ),
        (
            LIGHT, 0x0000000c, 0xffffffdc, 0x00000017, 0x202020ff, 0x333333ff, 0x565656ff,
        ),
    ] {
        let editor = Editor::new(&format!("{palette}{CONTROLS}")).unwrap();
        assert_paint(&editor, "pin", glass, quiet);
        assert_paint(&editor, "selected", active, chrome);
        assert_paint(&editor, "search", glass, soft);
        let mut search = decorate(editor.style("search", false), 320., 33.);
        assert_eq!(search.style().border_color, Some(rgba(rim).into()));
        assert_eq!(search.style().border_widths.left, Some(px(1.).into()));
    }
}

#[test]
fn launcher_actions_keep_distinct_ids() {
    assert_eq!(Search.name(), "launcher::Search");
    assert_eq!(Customize.name(), "launcher::Customize");
    assert_eq!(Play.name(), "launcher::Play");
}

#[test]
fn settings_search_shortcut_is_scoped_to_the_launcher() {
    use gpui::{KeyBinding, KeyContext, Keymap, Keystroke};

    let mut map = Keymap::default();
    map.add_bindings([KeyBinding::new(
        "ctrl-k",
        Search,
        Some("Launcher && !Capture && !TextInput"),
    )]);
    let chord = Keystroke::parse("ctrl-k").unwrap();
    for (stack, active) in [
        ("Launcher", true),
        ("Launcher/Settings/Slider", true),
        ("Launcher/Settings/Switch", true),
        ("Launcher Capture", false),
        ("Launcher/Settings/Capture", false),
        ("Launcher/Settings/Capture/Button", false),
        ("Launcher/Settings/TextInput", false),
        ("Launcher/Settings/TextInput/Selection", false),
        ("Game", false),
        ("HUD", false),
    ] {
        let contexts: Vec<_> = stack
            .split('/')
            .map(|s| KeyContext::parse(s).unwrap())
            .collect();
        let (matches, pending) = map.bindings_for_input(std::slice::from_ref(&chord), &contexts);
        assert!(!pending);
        assert_eq!(matches.len(), usize::from(active), "{stack}");
        if active {
            assert_eq!(matches[0].action().name(), Search.name());
        }
    }
}

#[test]
fn synthetic_pressed_decoration_preserves_alpha_geometry_and_effects() {
    let editor = Editor::new(
        "
        #sample { background: #83dbaa; border: 1px solid #ffffff1c; }
        #sample:pressed {
            background: linear-gradient(37deg,#191919,#232323e8);
            border-radius: 16px 8px 6px 4px;
            box-shadow: -2px 4px 6px #0008;
            padding: 6px;
            opacity: 0.8;
        }
    ",
    )
    .unwrap();
    let mut base = decorate(editor.style("sample", false), 120., 40.);
    assert_eq!(base.style().background, Some(rgba(0x83dbaaff).into()));
    assert!(base.style().box_shadow.is_none());
    let mut pressed = decorate(editor.style("sample", true), 120., 40.);
    let actual = pressed.style();
    let fill = linear_gradient(
        37.,
        linear_color_stop(rgba(0x191919ff), 0.),
        linear_color_stop(rgba(0x232323e8), 1.),
    );
    assert_eq!(actual.background, Some(fill.into()));
    assert_eq!(actual.opacity, Some(0.8));
    assert_eq!(actual.padding.left, Some(px(6.).into()));
    assert_eq!(actual.corner_radii.top_left, Some(px(16.).into()));
    assert_eq!(actual.corner_radii.top_right, Some(px(8.).into()));
    assert_eq!(actual.corner_radii.bottom_right, Some(px(6.).into()));
    assert_eq!(actual.corner_radii.bottom_left, Some(px(4.).into()));
    assert_eq!(actual.border_color, Some(rgba(0xffffff1c).into()));
    assert_eq!(actual.border_widths.left, Some(px(1.).into()));
    let shadow = &actual.box_shadow.as_ref().unwrap()[0];
    assert_eq!(shadow.offset, point(px(-2.), px(4.)));
    assert_eq!(shadow.blur_radius, px(6.));
    assert_eq!(shadow.color, rgba(0x00000088).into());
    let mut compact = decorate(editor.style("sample", true), 120., 10.);
    assert_eq!(compact.style().corner_radii.top_left, Some(px(8.).into()));
}
