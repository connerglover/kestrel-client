//! Shared-device renderer for trusted, in-process callers. The caller owns
//! surface acquisition, queue submission, presentation and input routing.
//! This API cannot create a game session or grant access to a remote service.

use crate::{
    Studio,
    paint::{Canvas, DrawStats, Painter},
};
use kestrel_scene::{
    Cells, Palette, Region,
    pacing::{FramePacing, PacingSummary},
    session::{Epoch, Error, Frame, Metrics, Scene},
};
use std::{sync::Arc, time::Duration};
use wgpu::{CommandEncoder, Device, Queue, TextureFormat};

#[derive(Debug)]
pub struct Report {
    pub scene: Metrics,
    pub hud: DrawStats,
}

pub struct Presenter {
    scene: Scene,
    hud: Studio,
    painter: Painter,
    canvas: Canvas,
    pacing: FramePacing,
    awaiting: Option<u64>,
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
            hud,
            painter: Painter::for_overlay(device, queue, format),
            canvas: Canvas::new(),
            pacing: FramePacing::default(),
            awaiting: None,
        }
    }

    pub fn epoch(&self) -> Epoch {
        self.scene.epoch()
    }

    /// Switch scenes within the same profile. Drop stale guest outputs even
    /// when an old callback was already executing on another thread.
    pub fn reset(&mut self) -> Epoch {
        self.hud.set_hud_font(None);
        self.hud.focus(false);
        self.hud.signals.reset();
        self.pacing.reset();
        self.awaiting = None;
        self.scene.reset()
    }

    /// Recreate device-bound resources, preserving current CPU snapshots.
    pub fn rebind(&mut self, device: &Device, queue: &Queue, format: TextureFormat) {
        self.scene.rebind(device, queue, format);
        self.painter = Painter::for_overlay(device, queue, format);
        self.pacing.reset();
        self.hud.signals.reset();
        self.awaiting = None;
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

    /// Pass None while unfocused or typing. Only resolved movement bits are
    /// consumed. The host submits this encoder before encoding another frame.
    pub fn encode(
        &mut self,
        queue: &Queue,
        encoder: &mut CommandEncoder,
        frame: Frame<'_>,
        actions: Option<u8>,
    ) -> Result<Report, Error> {
        let number = frame.number;
        let texture = frame.target.texture();
        let target = frame.target;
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
        self.hud.draw_overlay(&mut self.canvas);
        let hud = self.painter.overlay(queue, encoder, target, &self.canvas);
        self.awaiting = Some(number);
        Ok(Report { scene, hud })
    }

    /// Call exactly once on successful return from the corresponding present
    /// call, with monotonic time since one fixed origin. Late calls are ignored.
    pub fn presented(&mut self, epoch: &Epoch, number: u64, at: Duration) -> bool {
        if self.awaiting != Some(number) || !self.scene.is_current(epoch) || !self.pacing.record(at)
        {
            return false;
        }
        self.awaiting = None;
        self.hud.presented();
        true
    }

    /// On-demand local summary of application presentation intervals only.
    pub fn pacing(&self) -> Option<PacingSummary> {
        self.pacing.summary()
    }
}
