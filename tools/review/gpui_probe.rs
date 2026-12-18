//! Headless boundary check. No platform initialization, window or game connection.
use gpui::{Action, Rgba, Styled, div, px, rgba};
use kestrel_styles::{Editor, Style};

gpui::actions!(launcher, [Search, Customize, Play]);

fn color(value: [u8; 4]) -> Rgba {
    rgba(u32::from_be_bytes(value))
}

// Exercise the same resolved KSS style the wgpu compositor can read.
// This probe covers solid fills and uniform radii only.
fn solid(style: Style) -> impl Styled {
    assert!(style.gradient.is_none() && style.corner_radii.is_none());
    div()
        .bg(color(style.background))
        .text_color(color(style.color))
        .text_size(px(style.font_size))
        .rounded(px(style.border_radius))
}

#[test]
fn shared_slate_styles_and_undo() {
    let mut editor = Editor::new(
        "#play { background: #83dbaa; color: #09291c; font-size: 18px; border-radius: 9px; }
         #paper { background: #232323e8; color: #f5f5f5; border-radius: 12px; }",
    )
    .unwrap();
    let paper = editor.style("paper", false);
    let _pane = solid(paper);
    assert_eq!(color(paper.background), rgba(0x232323e8));
    let dark = editor.style("play", false);
    let _dark_button = solid(dark);
    assert_eq!(color(dark.background), rgba(0x83dbaaff));
    editor
        .set_many(
            "play",
            false,
            &[("background", "#08603c"), ("color", "#fff")],
        )
        .unwrap();
    let light = editor.style("play", false);
    let _light_button = solid(light);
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
