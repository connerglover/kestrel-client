//! In-process presentation contract for trusted hosts. No authentication,
//! network transport, world access or plugin interfaces live here.
use crate::{
    Cells, Palette, Region,
    cache::Cache,
    gpu::{self, Camera, Renderer},
    material::Materials,
    stream::SubmitError,
};
use std::sync::Arc;
use wgpu::{CommandEncoder, Device, Queue, TextureFormat, TextureView};

/// Capture this when scheduling work. Old handles never identify a new session.
#[derive(Clone, Debug)]
pub struct Epoch(Arc<()>);

#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    WrongSession,
    InvalidDaylight,
    OutOfOrder,
    Worker(SubmitError),
    Graphics(gpu::Error),
}

#[derive(Clone, Copy, Debug)]
pub struct Budget {
    pub regions: usize,
    pub bytes: u64,
}

impl Default for Budget {
    fn default() -> Self {
        Self {
            regions: 4,
            bytes: 4 << 20,
        }
    }
}

pub struct Frame<'a> {
    pub epoch: &'a Epoch,
    pub number: u64,
    /// A full, single-sample, single-level color view on the host's device.
    pub target: &'a TextureView,
    pub camera: Camera,
    pub budget: Budget,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Metrics {
    pub geometry: gpu::Stats,
    pub uploaded: u64,
    pub completed: usize,
    pub pending: usize,
    /// If nonzero the largest deferred mesh did not fit the remaining byte budget.
    /// A host with a smaller fixed budget must raise it or unload the oversized region.
    pub deferred_bytes: u64,
}

pub struct Scene {
    falling: Vec<gpu::FallingBlock>,
    actors: Vec<gpu::Actor>,
    moving_dirty: bool,
    moving_sequence: Option<u64>,
    materials: Option<Arc<Materials>>,
    texture_tick: u64,
    daylight: Option<gpu::Daylight>,
    cache: Cache,
    renderer: Renderer,
    epoch: Epoch,
    sequence: Option<u64>,
    frame: Option<u64>,
}

impl Scene {
    pub fn new(device: &Device, format: TextureFormat, capacity: usize, palette: Palette) -> Self {
        Self {
            falling: Vec::new(),
            actors: Vec::new(),
            moving_dirty: false,
            moving_sequence: None,
            materials: None,
            texture_tick: 0,
            daylight: None,
            cache: Cache::new(capacity, palette),
            renderer: Renderer::new(device, format),
            epoch: Epoch(Arc::new(())),
            sequence: None,
            frame: None,
        }
    }
    pub fn epoch(&self) -> Epoch {
        self.epoch.clone()
    }

    pub fn is_current(&self, epoch: &Epoch) -> bool {
        Arc::ptr_eq(&self.epoch.0, &epoch.0)
    }

    /// Call on detach, account or world change, before accepting new data.
    /// Start a new Scene if the host's palette has also changed.
    pub fn reset(&mut self) -> Epoch {
        self.falling.clear();
        self.actors.clear();
        self.moving_sequence = None;
        self.moving_dirty = false;
        self.renderer.clear_shader();
        self.epoch = Epoch(Arc::new(()));
        self.frame = None;
        self.sequence = None;
        self.cache.reset();
        self.renderer.clear();
        self.renderer.clear_materials();
        self.materials = None;
        self.texture_tick = 0;
        self.daylight = None;
        self.epoch()
    }

    /// Retain across device recovery. A new epoch starts with the original
    /// lighting plan until the host has a fresh reading.
    pub fn set_daylight(
        &mut self,
        epoch: &Epoch,
        value: Option<gpu::Daylight>,
    ) -> Result<(), Error> {
        if !self.is_current(epoch) {
            return Err(Error::WrongSession);
        }
        if let Some(sky) = value
            && [sky.strength, sky.color[0], sky.color[1], sky.color[2]]
                .iter()
                .any(|v| !(0.0..=1.0).contains(v))
        {
            return Err(Error::InvalidDaylight);
        }
        self.daylight = value;
        Ok(())
    }

    /// A prepared pack belongs to the selected scene. Never apply a delayed
    /// result to a new world. None restores the original direct path.
    pub fn set_shader(
        &mut self,
        epoch: &Epoch,
        shader: Option<crate::shader::Prepared>,
    ) -> Result<(), Error> {
        if !self.is_current(epoch) {
            return Err(Error::WrongSession);
        }
        match shader {
            Some(prepared) => self
                .renderer
                .try_shader(prepared, |_| Ok::<_, String>(()))
                .map_err(|_| Error::Graphics(gpu::Error::Target))?,
            None => self.renderer.clear_shader(),
        }
        Ok(())
    }

    /// Atomically replace the two moving batches. No frame may reuse another
    /// session's transforms. Unchanged positions do not cause a GPU write.
    pub fn moving_instances(
        &mut self,
        epoch: &Epoch,
        sequence: u64,
        next: &[gpu::FallingBlock],
        actors: &[gpu::Actor],
    ) -> Result<(), Error> {
        self.check(epoch, self.moving_sequence, sequence)?;
        if next.len().saturating_add(actors.len()) > gpu::MAX_MOVING {
            return Err(Error::Graphics(gpu::Error::Budget));
        }
        if actors != self.actors {
            self.actors.clear();
            self.actors.extend_from_slice(actors);
            self.moving_dirty = true;
        }
        if next != self.falling {
            self.falling.clear();
            self.falling.extend_from_slice(next);
            self.moving_dirty = true;
        }
        self.moving_sequence = Some(sequence);
        Ok(())
    }

    /// Activate the trusted host's table outside the per-frame mesh budget.
    /// Changes to coverage rules invalidate visibility and queue a bounded rebuild.
    pub fn set_materials(
        &mut self,
        epoch: &Epoch,
        queue: &Queue,
        materials: Arc<Materials>,
    ) -> Result<(), Error> {
        if !self.is_current(epoch) {
            return Err(Error::WrongSession);
        }
        if self
            .materials
            .as_ref()
            .is_none_or(|old| !Arc::ptr_eq(old, &materials))
        {
            self.cache.set_coverage(materials.coverage);
            self.renderer.set_materials(queue, &materials);
            self.texture_tick = 0;
            self.materials = Some(materials);
            self.moving_dirty = true;
        }
        Ok(())
    }
    /// Elapsed simulation ticks since this pack was activated. Paused game
    /// time may be submitted again without advancing or uploading anything.
    pub fn texture_tick(
        &mut self,
        epoch: &Epoch,
        queue: &Queue,
        tick: u64,
    ) -> Result<usize, Error> {
        if !self.is_current(epoch) {
            return Err(Error::WrongSession);
        }
        if tick < self.texture_tick {
            return Err(Error::OutOfOrder);
        }
        if tick == self.texture_tick {
            return Ok(0);
        }
        self.texture_tick = tick;
        Ok(self.renderer.texture_tick(queue, tick))
    }

    /// Device loss invalidates GPU data but need not discard CPU snapshots.
    pub fn rebind(&mut self, device: &Device, queue: &Queue, format: TextureFormat) {
        self.moving_dirty = true;
        self.renderer = Renderer::new(device, format);
        if let Some(materials) = &self.materials {
            self.renderer.set_materials(queue, materials);
            self.renderer.texture_tick(queue, self.texture_tick);
        }
        self.cache.rebuild();
    }

    fn check(&self, epoch: &Epoch, previous: Option<u64>, number: u64) -> Result<(), Error> {
        if !self.is_current(epoch) {
            return Err(Error::WrongSession);
        }
        if previous.is_some_and(|last| number <= last) {
            return Err(Error::OutOfOrder);
        }
        Ok(())
    }

    /// Apply a strictly ordered stream of snapshots, with None for removal.
    /// Sequence is global within this epoch. Failed submissions can be retried.
    pub fn update(
        &mut self,
        epoch: &Epoch,
        sequence: u64,
        region: Region,
        cells: Option<Arc<Cells>>,
    ) -> Result<(), Error> {
        self.update_lit(epoch, sequence, region, cells, None)
    }

    /// Supply the matching solved light snapshot for this region. Resubmit
    /// all sections whose sampled lighting changed, including border samples.
    pub fn update_lit(
        &mut self,
        epoch: &Epoch,
        sequence: u64,
        region: Region,
        cells: Option<Arc<Cells>>,
        lighting: Option<Arc<crate::lighting::Section>>,
    ) -> Result<(), Error> {
        self.check(epoch, self.sequence, sequence)?;
        let result = if let Some(cells) = cells {
            self.cache
                .insert_lit(region, cells, lighting)
                .map_err(Error::Worker)
        } else {
            self.cache.remove(region);
            Ok(())
        };
        for r in self.cache.invalidated(region) {
            self.renderer.remove(r);
        }
        result?;
        self.sequence = Some(sequence);
        Ok(())
    }

    /// Regions awaiting meshing or upload, independent of moving instances.
    pub fn pending_regions(&self) -> usize {
        self.cache.pending()
    }

    /// Encode once per host submission. Append the separate HUD pass before
    /// submitting. Frame numbers increase independently of snapshot sequences.
    pub fn render(
        &mut self,
        queue: &Queue,
        encoder: &mut CommandEncoder,
        frame: Frame<'_>,
    ) -> Result<Metrics, Error> {
        self.render_filtered(queue, encoder, frame, |_| true)
    }

    /// Hide superseded terrain while its replacement or removal awaits submission.
    /// Filtering affects both opaque and blended draws, without evicting batches
    /// or blocking mesh uploads. For unpublished updates use render_streaming.
    pub fn render_filtered(
        &mut self,
        queue: &Queue,
        encoder: &mut CommandEncoder,
        frame: Frame<'_>,
        current: impl Fn(Region) -> bool,
    ) -> Result<Metrics, Error> {
        self.render_streaming(queue, encoder, frame, current, std::iter::empty())
    }

    /// Do not show actors through missing walls. Include changed sections
    /// still awaiting publication by the host as well as pending meshes.
    pub fn render_streaming(
        &mut self,
        queue: &Queue,
        encoder: &mut CommandEncoder,
        frame: Frame<'_>,
        current: impl Fn(Region) -> bool,
        mut unpublished: impl Iterator<Item = Region>,
    ) -> Result<Metrics, Error> {
        let Frame {
            epoch,
            number,
            target,
            camera,
            budget,
        } = frame;
        self.check(epoch, self.frame, number)?;
        let size = [target.texture().width(), target.texture().height()];
        let frustum = self
            .renderer
            .validate(target, size, camera)
            .map_err(Error::Graphics)?;
        let mut stats = Metrics::default();
        if self.moving_dirty {
            let bytes = (std::mem::size_of_val(self.falling.as_slice())
                + std::mem::size_of_val(self.actors.as_slice())) as u64;
            if bytes <= budget.bytes {
                self.renderer
                    .upload_moving(queue, &self.falling, &self.actors);
                stats.uploaded += bytes;
                self.moving_dirty = false;
            } else {
                // Never show stale object positions while a batch is deferred.
                self.renderer.upload_moving(queue, &[], &[]);
                stats.deferred_bytes = bytes;
            }
        }
        while stats.completed < budget.regions {
            let Some(ready) = self.cache.try_recv_if(|item| {
                let bytes = item.mesh.upload_bytes();
                if bytes > budget.bytes - stats.uploaded {
                    stats.deferred_bytes = stats.deferred_bytes.max(bytes);
                    return false;
                }
                true
            }) else {
                break;
            };
            match self.renderer.upload(&ready) {
                Ok(bytes) => stats.uploaded += bytes,
                Err(error) => {
                    self.cache.retry(ready.region);
                    return Err(Error::Graphics(error));
                }
            }
            stats.completed += 1;
        }
        stats.pending = self.pending_regions() + usize::from(self.moving_dirty);
        let moving = (self.actors.is_empty() && self.falling.is_empty())
            || !(self.cache.pending_in(|region| frustum.visible(region))
                || unpublished.any(|region| frustum.visible(region)));
        stats.geometry = self.renderer.encode(
            queue,
            encoder,
            target,
            frustum,
            None,
            gpu::Visibility {
                current,
                moving,
                daylight: self.daylight,
            },
        );
        self.frame = Some(number);
        Ok(stats)
    }
}
