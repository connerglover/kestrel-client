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

#[test]
fn shared_slate_styles_and_undo() {
    let mut editor = Editor::new(
        "#play { background: #83dbaa; color: #09291c; font-size: 18px; border-radius: 9px; }
         #paper { background: #232323e8; color: #f5f5f5; border-radius: 12px; }",
    )
    .unwrap();
    let paper = editor.style("paper", false);
    let _pane = decorate(paper, 800., 480.);
    assert_eq!(color(paper.background), rgba(0x232323e8));
    let dark = editor.style("play", false);
    let _dark_button = decorate(dark, 166., 54.);
    assert_eq!(color(dark.background), rgba(0x83dbaaff));
    editor
        .set_many(
            "play",
            false,
            &[("background", "#08603c"), ("color", "#fff")],
        )
        .unwrap();
    let light = editor.style("play", false);
    let _light_button = decorate(light, 166., 54.);
    assert_eq!(color(light.background), rgba(0x08603cff));
    assert_eq!(color(light.color), rgba(0xffffffff));
    assert!(editor.undo());
    assert_eq!(editor.style("play", false), dark);
}

#[test]
fn launcher_actions_keep_distinct_ids() {
    assert_eq!(Search.name(), "launcher::Search");
    assert_eq!(Customize.name(), "launcher::Customize");
    assert_eq!(Play.name(), "launcher::Play");
}

#[test]
fn pressed_state_preserves_alpha_geometry_and_effects() {
    let editor = Editor::new(
        "
        #play { background: #83dbaa; border: 1px solid #ffffff1c; }
        #play:pressed {
            background: linear-gradient(37deg,#191919,#232323e8);
            border-radius: 16px 8px 6px 4px;
            box-shadow: -2px 4px 6px #0008;
            padding: 6px;
            opacity: 0.8;
        }
    ",
    )
    .unwrap();
    let mut base = decorate(editor.style("play", false), 120., 40.);
    assert_eq!(base.style().background, Some(rgba(0x83dbaaff).into()));
    assert!(base.style().box_shadow.is_none());
    let mut pressed = decorate(editor.style("play", true), 120., 40.);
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
    let mut compact = decorate(editor.style("play", true), 120., 10.);
    assert_eq!(compact.style().corner_radii.top_left, Some(px(8.).into()));
}
