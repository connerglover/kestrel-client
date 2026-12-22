//! Shared-device renderer for trusted, in-process callers. The caller owns
//! surface acquisition, queue submission, presentation and input routing.
//! This API cannot create a game session or grant access to a remote service.

use crate::{
    Studio,
    paint::{Canvas, DrawStats, Painter},
    sprite::{PanelLayout, Placement, SpriteAtlas},
};
use kestrel_scene::{
    Cells, Palette, Region,
    pacing::{FramePacing, PacingSummary},
    session::{Epoch, Error, Frame, Metrics, Scene},
};
use std::{sync::Arc, time::Duration};
use wgpu::{CommandEncoder, Device, Queue, TextureFormat};

mod slots;
pub use slots::{DrawnSlots, PanelOrigin, Slot, SlotPanel};

#[derive(Debug)]
pub struct Report {
    pub scene: Metrics,
    pub hud: DrawStats,
}

/// The host declares exact sprite boundaries. A panel can only be used with
/// its registered layout revision and aspect ratio.
pub enum Artwork {
    Theme,
    Crop([u32; 4]),
    Panel {
        registered: PanelLayout,
        current: PanelLayout,
    },
}

/// A drawing receipt, meaningful only on its originating presenter's frame.
pub struct DrawnArtwork {
    placement: Placement,
    number: u64,
    epoch: Epoch,
    viewport: [f32; 2],
}

/// Restricted to the host's pre-HUD draw callback. No input or action access.
pub struct ArtworkPass<'a> {
    canvas: &'a mut Canvas,
    sheet: Option<&'a Arc<SpriteAtlas>>,
    number: u64,
    epoch: &'a Epoch,
    viewport: [f32; 2],
}
impl ArtworkPass<'_> {
    /// Returns a receipt only when the resource actually made the draw list.
    /// Keep it for this frame only. Theme fallback keeps the caller's geometry.
    pub fn draw(
        &mut self,
        art: Artwork,
        rect: [f32; 4],
        theme: kestrel_styles::Style,
    ) -> Option<DrawnArtwork> {
        if !crate::sprite::valid(rect) {
            return None;
        }
        if let Some(sheet) = self.sheet {
            let mapped = match art {
                Artwork::Theme => None,
                Artwork::Crop(src) => sheet.crop(src, rect),
                Artwork::Panel {
                    registered,
                    current,
                } => sheet.panel(registered, current, rect),
            };
            if let Some(mapped) = mapped
                && self.canvas.sprite(Arc::clone(sheet), mapped)
            {
                return Some(DrawnArtwork {
                    placement: mapped,
                    number: self.number,
                    epoch: self.epoch.clone(),
                    viewport: self.viewport,
                });
            }
        }
        self.canvas.styled_box(rect, theme);
        None
    }
}

pub struct Presenter {
    scene: Scene,
    shader_owner: Option<u64>,
    hud: Studio,
    painter: Painter,
    canvas: Canvas,
    sprite: Option<Arc<SpriteAtlas>>,
    pacing: FramePacing,
    awaiting: Option<u64>,
    displayed: Option<u64>,
}

impl Presenter {
    /// The host supplies a supported, renderable color format and paired queue.
    /// Construct at profile activation. Drop before changing accounts or plugins.
    pub fn new(
        device: &Device,
        queue: &Queue,
        format: TextureFormat,
        mut hud: Studio,
        capacity: usize,
        palette: Palette,
    ) -> Self {
        hud.mode(false);
        Self {
            scene: Scene::new(device, format, capacity, palette),
            shader_owner: None,
            hud,
            painter: Painter::for_overlay(device, queue, format),
            canvas: Canvas::new(),
            sprite: None,
            pacing: FramePacing::default(),
            awaiting: None,
            displayed: None,
        }
    }

    pub fn epoch(&self) -> Epoch {
        self.scene.epoch()
    }

    /// Apply only to world color. The HUD pass always follows this chain.
    pub fn set_shader(
        &mut self,
        epoch: &Epoch,
        shader: Option<kestrel_scene::shader::Prepared>,
    ) -> Result<(), Error> {
        let owner = shader.as_ref().map(|_| self.hud.store.selected().id);
        self.scene.set_shader(epoch, shader)?;
        self.shader_owner = owner;
        Ok(())
    }

    /// Trusted opt-in between frames, after a profile choice, resize or device
    /// replacement. Never discover local files or activate an imported pack
    /// automatically. A failed replacement retains the current profile's plan.
    pub fn activate_profile_shader(
        &mut self,
        epoch: &Epoch,
        local: Option<&[u8]>,
        size: [u32; 2],
        budget: u64,
    ) -> Result<(), String> {
        if !self.scene.is_current(epoch) {
            return Err("The scene changed before shader activation.".into());
        }
        self.hud.check_session().map_err(|e| e.to_string())?;
        let profile = self.hud.store.selected();
        let prepared = crate::profile_shader::resolve(&profile.references, local, size, budget)?;
        self.set_shader(epoch, prepared)
            .map_err(|_| "The device rejected the selected shader plan.".into())
    }

    /// Switch scenes within the same profile. Drop stale guest outputs even
    /// when an old callback was already executing on another thread.
    pub fn reset(&mut self) -> Epoch {
        self.shader_owner = None;
        self.sprite = None;
        self.painter.clear_sprites();
        self.canvas.reset(1, 1);
        self.hud.set_hud_font(None);
        self.hud.focus(false);
        self.hud.signals.reset();
        self.pacing.reset();
        self.awaiting = None;
        self.displayed = None;
        self.scene.reset()
    }

    /// Recreate device-bound resources, preserving current CPU snapshots.
    pub fn rebind(&mut self, device: &Device, queue: &Queue, format: TextureFormat) {
        self.shader_owner = None;
        self.scene.rebind(device, queue, format);
        self.painter = Painter::for_overlay(device, queue, format);
        self.pacing.reset();
        self.hud.signals.reset();
        self.awaiting = None;
        self.displayed = None;
    }

    /// Route only trusted editor events here. Gameplay input stays in the host.
    pub fn editor(&mut self) -> &mut Studio {
        &mut self.hud
    }

    /// Install a prepared set as one host operation. Call between frames.
    pub fn activate_resources(
        &mut self,
        epoch: &Epoch,
        queue: &Queue,
        resources: crate::resources::PreparedResources,
    ) -> Result<(), Error> {
        self.scene
            .set_materials(epoch, queue, resources.materials)?;
        self.hud.set_hud_font(resources.font);
        self.canvas.reset(1, 1);
        self.painter.clear_sprites();
        self.sprite = resources.sprite;
        self.awaiting = None;
        self.displayed = None;
        Ok(())
    }

    /// Supply elapsed simulation ticks, independently of redraws.
    pub fn texture_tick(
        &mut self,
        epoch: &Epoch,
        queue: &Queue,
        tick: u64,
    ) -> Result<usize, Error> {
        self.scene.texture_tick(epoch, queue, tick)
    }

    pub fn set_materials(
        &mut self,
        epoch: &Epoch,
        queue: &Queue,
        materials: Arc<kestrel_scene::material::Materials>,
    ) -> Result<(), Error> {
        self.scene.set_materials(epoch, queue, materials)
    }

    pub fn update(
        &mut self,
        epoch: &Epoch,
        sequence: u64,
        region: Region,
        cells: Option<Arc<Cells>>,
    ) -> Result<(), Error> {
        self.scene.update(epoch, sequence, region, cells)
    }

    /// Submit immutable geometry and the corresponding light field together.
    pub fn update_lit(
        &mut self,
        epoch: &Epoch,
        sequence: u64,
        region: Region,
        cells: Arc<Cells>,
        lighting: Arc<kestrel_scene::lighting::Section>,
    ) -> Result<(), Error> {
        self.scene
            .update_lit(epoch, sequence, region, Some(cells), Some(lighting))
    }

    /// Pass None while unfocused or typing. Only resolved movement bits are
    /// consumed. The host submits this encoder before encoding another frame.
    pub fn encode(
        &mut self,
        queue: &Queue,
        encoder: &mut CommandEncoder,
        frame: Frame<'_>,
        actions: Option<u8>,
    ) -> Result<Report, Error> {
        self.encode_with_artwork(queue, encoder, frame, actions, |_| {})
    }

    /// Draw trusted panel and sprite backgrounds below the editable HUD.
    /// Pass None to suppress movement feedback in pointer-only menus. Notify
    /// editor().focus(false) on window blur independently of the action mask.
    pub fn encode_with_artwork(
        &mut self,
        queue: &Queue,
        encoder: &mut CommandEncoder,
        frame: Frame<'_>,
        actions: Option<u8>,
        draw: impl FnOnce(&mut ArtworkPass<'_>),
    ) -> Result<Report, Error> {
        let number = frame.number;
        let epoch = frame.epoch;
        let texture = frame.target.texture();
        let target = frame.target;
        // A profile can also change through the HUD editor between two
        // submissions. Never let the old look bleed into the next profile.
        if self
            .shader_owner
            .is_some_and(|owner| owner != self.hud.store.selected().id || self.hud.locked())
        {
            self.set_shader(epoch, None)?;
        }
        let scene = self.scene.render(queue, encoder, frame)?;
        let focused = actions.is_some() && !self.hud.edit && self.hud.focused;
        let input = &mut self.hud.signals.input;
        input.focused = focused;
        input.actions = if focused {
            actions.unwrap_or_default() & 0x1f
        } else {
            0
        };
        self.canvas.reset(texture.width(), texture.height());
        draw(&mut ArtworkPass {
            canvas: &mut self.canvas,
            sheet: self.sprite.as_ref(),
            number,
            epoch,
            viewport: [texture.width() as f32, texture.height() as f32],
        });
        self.hud.draw_overlay(&mut self.canvas);
        let hud = self.painter.overlay(queue, encoder, target, &self.canvas);
        self.awaiting = Some(number);
        Ok(Report { scene, hud })
    }

    /// Call exactly once on successful return from the corresponding present
    /// call, with monotonic time since one fixed origin. Late calls are ignored.
    /// A repeated timestamp skips only the timing sample, never the new hit map.
    pub fn presented(&mut self, epoch: &Epoch, number: u64, at: Duration) -> bool {
        if self.awaiting != Some(number) || !self.scene.is_current(epoch) {
            return false;
        }
        self.awaiting = None;
        self.displayed = Some(number);
        let _ = self.pacing.record(at);
        self.hud.presented();
        true
    }

    /// Resolve only a visible, registered whole panel on the last presented frame.
    /// The host supplies the unobscured clip and owns all slot lookup and actions.
    /// Exclude any area consumed by a text field, modal or higher input layer.
    pub fn panel_pointer(
        &self,
        art: &DrawnArtwork,
        current: PanelLayout,
        point: [f32; 2],
        clip: [f32; 4],
    ) -> Option<[f32; 2]> {
        if self.displayed != Some(art.number)
            || !self.scene.is_current(&art.epoch)
            || self.sprite.as_ref()?.id() != art.placement.atlas_id()
            || art.placement.layout() != Some(current)
            || !point
                .into_iter()
                .zip(art.viewport)
                .all(|(p, n)| p >= 0. && p < n)
        {
            return None;
        }
        art.placement
            .logical_pointer(point, clip, self.hud.focused && !self.hud.edit)
    }

    /// On-demand local summary of application presentation intervals only.
    pub fn pacing(&self) -> Option<PacingSummary> {
        self.pacing.summary()
    }
}
