//! One host registration per opening. Appearance has no input API.
use super::{ArtworkPass, Epoch, PanelLayout, Presenter};
use crate::sprite::{contains, valid};
use kestrel_styles::Style;
use std::sync::Arc;

#[derive(Clone, Copy, Debug)]
pub struct Slot {
    /// Opaque host ID. Neither order nor image pixels define actions.
    pub id: u32,
    /// Panel-local left, top, width, height.
    pub bounds: [u32; 4],
}

pub enum PanelOrigin {
    Fixed([f32; 2]),
    BesideCursor { at_open: [f32; 2], gap: f32 },
}

pub struct SlotPanel {
    layout: PanelLayout,
    slots: Box<[Slot]>,
    origin: [f32; 2],
    scale: f32,
}

impl SlotPanel {
    /// Resolve once in framebuffer pixels. Discard this registration on close.
    /// Resizing fits the original placement without sampling the cursor again.
    pub fn open(
        layout: PanelLayout,
        slots: &[Slot],
        origin: PanelOrigin,
        scale: f32,
        viewport: [u32; 2],
    ) -> Option<Self> {
        if !(1..=512).contains(&slots.len())
            || !scale.is_normal()
            || scale <= 0.
            || !layout.size.iter().all(|n| (1..=16384).contains(n))
        {
            return None;
        }
        for (i, slot) in slots.iter().enumerate() {
            let [x, y, w, h] = slot.bounds;
            let right = x.checked_add(w)?;
            let bottom = y.checked_add(h)?;
            if w == 0
                || h == 0
                || right > layout.size[0]
                || bottom > layout.size[1]
                || slots[..i].iter().any(|other| {
                    let [a, b, c, d] = other.bounds;
                    slot.id == other.id || (x < a + c && y < b + d && right > a && bottom > b)
                })
            {
                return None;
            }
        }
        let [vw, vh] = viewport.map(|v| v as f32);
        let width = layout.size[0] as f32 * scale;
        let origin = match origin {
            PanelOrigin::Fixed(point) => point,
            PanelOrigin::BesideCursor {
                at_open: [x, y],
                gap,
            } => {
                if !contains([0., 0., vw, vh], [x, y]) || !gap.is_finite() || gap < 0. {
                    return None;
                }
                let right = x + gap;
                let left = x - gap - width;
                [
                    if right + width <= vw || (left < 0. && x <= vw / 2.) {
                        right
                    } else {
                        left
                    },
                    y,
                ]
            }
        };
        if !origin.iter().all(|v| v.is_finite()) {
            return None;
        }
        let panel = Self {
            layout,
            slots: slots.into(),
            origin,
            scale,
        };
        panel.fit([vw, vh])?;
        Some(panel)
    }

    fn fit(&self, [vw, vh]: [f32; 2]) -> Option<[f32; 4]> {
        let [w, h] = self.layout.size.map(|n| n as f32);
        let scale = self.scale.min(vw / w).min(vh / h);
        let [w, h] = [w * scale, h * scale];
        let rect = [
            self.origin[0].clamp(0., (vw - w).max(0.)),
            self.origin[1].clamp(0., (vh - h).max(0.)),
            w,
            h,
        ];
        if !valid(rect)
            || self.slots.iter().any(|slot| {
                let [_, _, width, height] = self.project(rect, slot);
                width < 1. || height < 1.
            })
        {
            return None;
        }
        Some(rect)
    }

    fn project(&self, [x, y, w, h]: [f32; 4], slot: &Slot) -> [f32; 4] {
        // Project both edges from one origin so adjoining slots share a boundary.
        let [a, b, c, d] = slot.bounds;
        let sx = |v: u32| x + (v as f32 / self.layout.size[0] as f32) * w;
        let sy = |v: u32| y + (v as f32 / self.layout.size[1] as f32) * h;
        [sx(a), sy(b), sx(a + c) - sx(a), sy(b + d) - sy(b)]
    }
}

/// A receipt borrows its registration, so it cannot be rebound to other slots.
pub struct DrawnSlots<'a> {
    panel: &'a SlotPanel,
    rect: [f32; 4],
    epoch: Epoch,
    number: u64,
    viewport: [f32; 2],
    pack: bool,
}
impl DrawnSlots<'_> {
    pub fn panel_rect(&self) -> [f32; 4] {
        self.rect
    }
    pub fn using_pack(&self) -> bool {
        self.pack
    }
    /// For aligning trusted content and highlights with this draw.
    pub fn slots(&self) -> impl Iterator<Item = (u32, [f32; 4])> + '_ {
        self.panel
            .slots
            .iter()
            .map(|s| (s.id, self.panel.project(self.rect, s)))
    }
}
impl ArtworkPass<'_> {
    /// Use the complete registered sheet or paint every slot using the theme.
    /// Reject the whole draw on capacity failure to avoid invisible hits.
    pub fn draw_slots<'a>(
        &mut self,
        panel: &'a SlotPanel,
        registered: Option<PanelLayout>,
        background: Style,
        slot: Style,
    ) -> Option<DrawnSlots<'a>> {
        let rect = panel.fit(self.viewport)?;
        let pack = registered.is_some_and(|layout| {
            let Some(sheet) = self.sheet else {
                return false;
            };
            sheet
                .panel(layout, panel.layout, rect)
                .is_some_and(|mapped| self.canvas.sprite(Arc::clone(sheet), mapped))
        });
        let drawn = DrawnSlots {
            panel,
            rect,
            epoch: self.epoch.clone(),
            number: self.number,
            viewport: self.viewport,
            pack,
        };
        if !pack {
            let cost = |s: Style| 1 + usize::from(s.shadow.is_some());
            if !self
                .canvas
                .can_fit(cost(background) + panel.slots.len() * cost(slot))
            {
                return None;
            }
            self.canvas.styled_box(rect, background);
            for (_, bounds) in drawn.slots() {
                self.canvas.styled_box(bounds, slot);
            }
        }
        Some(drawn)
    }
}
impl Presenter {
    /// The host supplies the unobscured clip and current framebuffer size,
    /// receives only a registered ID, and alone owns action dispatch.
    pub fn slot_at(
        &self,
        drawn: &DrawnSlots<'_>,
        viewport: [u32; 2],
        point: [f32; 2],
        clip: [f32; 4],
    ) -> Option<u32> {
        if self.displayed != Some(drawn.number)
            || !self.scene.is_current(&drawn.epoch)
            || !self.hud.focused
            || self.hud.edit
            || drawn.viewport != viewport.map(|n| n as f32)
            || !valid(clip)
            || !contains(clip, point)
            || !contains(drawn.rect, point)
            || !contains([0., 0., drawn.viewport[0], drawn.viewport[1]], point)
        {
            return None;
        }
        drawn
            .slots()
            .find_map(|(id, bounds)| contains(bounds, point).then_some(id))
    }
}
