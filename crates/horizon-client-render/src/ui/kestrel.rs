//! Sparrow's look for the parts that all of the game's own screens share: buttons, sliders,
//! fields, boxes to tick, tabs, scroll bars, tooltips and what lies behind. The colors are
//! those of `themes/kestrel/game.kui`.
use crate::hud::{HudAtlas, HudBatch, rgba};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

const NIGHT: u32 = 0x0f141b;
const BASE: u32 = 0x1a222c;
const FAINT: u32 = 0x27323f;
const HOVERED: u32 = 0x334152;
const SUNK: u32 = 0x10161e;
const LIT: u32 = 0x3a4857;
const LED: u32 = 0x141b24;
const ACCENT: u32 = 0xf2e6cf;
const LIGHTER: u32 = 0xfffaf0;
const WORN: u32 = 0xb9ad95;
const GOOD: u32 = 0x5f9e3f;

static ON: AtomicBool = AtomicBool::new(false);
/// The game's own look comes back when the player wants the familiar menus.
pub fn set(on: bool) {
    ON.store(on, Relaxed);
}
pub fn on() -> bool {
    ON.load(Relaxed)
}
/// The color of words on a button, a slider or a tab.
pub fn ink(usual: u32) -> u32 {
    if on() { of(ACCENT, 255) } else { usual }
}
fn of(color: u32, alpha: u8) -> u32 {
    let [_, r, g, b] = color.to_be_bytes();
    rgba(r, g, b, alpha)
}

/// Draw this sprite in Sparrow's look. False when the game's own picture stays.
pub(super) fn draw(
    batch: &mut HudBatch,
    atlas: &HudAtlas,
    sprite: &str,
    [x, y, w, h]: [f32; 4],
    color: u32,
) -> bool {
    if !on() {
        return false;
    }
    let Some(name) = sprite.strip_prefix("gui/sprites/") else {
        return false;
    };
    // It fades with what it belongs to.
    let alpha = color.to_be_bytes().into_iter().zip(rgba(0, 0, 0, 255).to_be_bytes());
    let alpha = alpha.map(|(c, m)| c & m).max().unwrap_or(255);
    let mut fill = |[x, y, w, h]: [f32; 4], color: u32| {
        batch.fill(atlas, x, y, w.max(0.), h.max(0.), of(color, alpha));
    };
    let hot = name.ends_with("_highlighted");
    match name.trim_end_matches("_highlighted") {
        "widget/button" => {
            fill([x, y, w, h], if hot { HOVERED } else { FAINT });
            fill([x, y, w, 1.], LIT);
            fill([x, y + h - 2., w, 2.], LED);
        }
        "widget/button_disabled" => fill([x, y, w, h], BASE),
        "widget/slider" | "widget/text_field" => {
            fill([x, y, w, h], if hot { ACCENT } else { LIT });
            fill([x + 1., y + 1., w - 2., h - 2.], SUNK);
        }
        "widget/slider_handle" => {
            fill([x, y, w, h], if hot { LIGHTER } else { ACCENT });
            fill([x, y + h - 2., w, 2.], WORN);
        }
        "widget/checkbox" | "widget/checkbox_selected" => {
            fill([x, y, w, h], if hot { ACCENT } else { LIT });
            let on = name.contains("selected");
            fill([x + 1., y + 1., w - 2., h - 2.], if on { GOOD } else { SUNK });
            // A tick made of pixels, two wide on a box of 17.
            let one = (w / 8.5).floor().max(1.);
            let (left, top) = (x + ((w - one * 6.) / 2.).floor(), y + ((h - one * 5.) / 2.).floor());
            for (i, row) in [2., 3., 4., 3., 2., 1.].iter().enumerate().filter(|_| on) {
                fill([left + i as f32 * one, top + (row - 1.) * one, one, one * 2.], LIGHTER);
            }
        }
        "widget/tab" => fill([x, y + 2., w, h - 2.], if hot { HOVERED } else { FAINT }),
        "widget/tab_selected" => {
            fill([x, y, w, h], BASE);
            fill([x, y, w, 2.], ACCENT);
        }
        "dialog/warning_button" => {
            fill([x, y, w, h], if hot { HOVERED } else { FAINT });
            fill([x, y + h - 2., w, 2.], LED);
            let left = x + (w / 2.).floor() - 1.;
            fill([left, y + 5., 2., h - 13.], ACCENT);
            fill([left, y + h - 7., 2., 2.], ACCENT);
        }
        "gamemode_switcher/slot" => {
            fill([x, y, w, h], LIT);
            fill([x + 1., y + 1., w - 2., h - 2.], SUNK);
        }
        "gamemode_switcher/selection" => {
            fill([x, y, w, 2.], ACCENT);
            fill([x, y + h - 2., w, 2.], ACCENT);
            fill([x, y, 2., h], ACCENT);
            fill([x + w - 2., y, 2., h], ACCENT);
        }
        "widget/scroller_background" => fill([x, y, w, h], SUNK),
        "widget/scroller" => fill([x + 1., y, w - 2., h], ACCENT),
        "popup/background" | "toast/advancement" | "toast/recipe" | "toast/system"
        | "toast/tutorial" => {
            fill([x, y, w, h], LIT);
            fill([x + 1., y + 1., w - 2., h - 2.], BASE);
        }
        // The picture reaches nine further out than its frame.
        "tooltip/background" => {
            fill([x + 8., y + 8., w - 16., h - 16.], LIT);
            fill([x + 9., y + 9., w - 18., h - 18.], NIGHT);
        }
        "tooltip/frame" => {}
        _ => return false,
    }
    true
}
/// A small window that isn't one of the sprites.
pub fn panel(batch: &mut HudBatch, atlas: &HudAtlas, [x, y, w, h]: [f32; 4]) -> bool {
    if on() {
        batch.fill(atlas, x, y, w, h, of(LIT, 255));
        batch.fill(atlas, x + 1., y + 1., w - 2., h - 2., of(BASE, 255));
    }
    on()
}
/// What lies behind a screen, or behind a list on it.
pub(super) fn back(
    batch: &mut HudBatch,
    atlas: &HudAtlas,
    [x, y, w, h]: [f32; 4],
    list: bool,
    in_world: bool,
) -> bool {
    if on() {
        let color = if list { SUNK } else { NIGHT };
        let alpha = match (in_world, list) {
            (true, false) => 200,
            (true, true) => 120,
            _ => 255,
        };
        batch.fill(atlas, x, y, w, h, of(color, alpha));
    }
    on()
}
/// The line where a list begins or ends.
pub(super) fn rule(batch: &mut HudBatch, atlas: &HudAtlas, y: f32) -> bool {
    if on() {
        let w = batch.width;
        batch.fill(atlas, 0., y, w, 1., of(LIT, 255));
    }
    on()
}
