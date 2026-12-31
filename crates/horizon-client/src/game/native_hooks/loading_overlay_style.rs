use super::*;
use horizon_client::hud::HudAtlas;
use horizon_client::level_loading;
use mod_api::{LoadingOverlayPhase, LoadingOverlayStyle};

impl Game<'_> {
    /// A branded loading overlay is about to paint its background, bar and logo.
    pub(in crate::game) fn native_loading_overlay_style(
        phase: LoadingOverlayPhase,
        progress: f32,
        style: &mut LoadingOverlayStyle,
    ) {
        Self::fire_loading_overlay_style(phase, progress, style);
    }

    pub(in crate::game) fn native_loading_overlay_brand(
        dark: bool,
        w: f32,
        h: f32,
        phase: LoadingOverlayPhase,
        progress: f32,
    ) -> (LoadingOverlayStyle, crate::game::LoadingOverlayLogo) {
        let mut style = level_loading::stock_style();
        #[cfg(feature = "horizon-extras")]
        let logo = crate::game::loading_mark::brand(&mut style, dark, w, h);
        #[cfg(not(feature = "horizon-extras"))]
        let logo = {
            let _ = dark;
            kestrel(&mut style, w, h)
        };
        Self::native_loading_overlay_style(phase, progress, &mut style);
        (style, logo)
    }

    pub(in crate::game) fn draw_native_loading_overlay(
        batch: &mut HudBatch,
        atlas: &HudAtlas,
        line: &str,
        progress: f32,
        dark: bool,
        phase: LoadingOverlayPhase,
    ) {
        let (style, logo) =
            Self::native_loading_overlay_brand(dark, batch.width, batch.height, phase, progress);
        level_loading::draw_loading_overlay_with_style(batch, atlas, line, progress, &style, &logo);
    }
}

/// Sparrow's colors and its bird, as in `themes/kestrel/game.kui`.
#[cfg(not(feature = "horizon-extras"))]
fn kestrel(style: &mut LoadingOverlayStyle, w: f32, h: f32) -> crate::game::LoadingOverlayLogo {
    style.background = 0xFF0F_141B;
    style.bar_background = Some(0xFF10_161E);
    style.bar_fill = 0xFFF2_E6CF;
    style.bar_border = 0xFF3A_4857;
    let (_, _, _, high) = level_loading::logo_layout(w, h);
    let one = (high / 11).max(1);
    let (left, top) = (w as i32 / 2 - one * 8, h as i32 / 2 - one * 11 / 2);
    let rows = [
        (0, 0, 3),
        (13, 0, 3),
        (0, 1, 5),
        (11, 1, 5),
        (1, 2, 6),
        (9, 2, 6),
        (2, 3, 5),
        (9, 3, 5),
        (2, 4, 12),
        (3, 5, 10),
        (5, 6, 6),
        (6, 7, 4),
        (7, 8, 2),
        (7, 9, 2),
        (7, 10, 2),
    ];
    rows.map(|(x, y, wide)| ([left + x * one, top + y * one, wide * one, one], 0xFFF2_E6CF))
}
