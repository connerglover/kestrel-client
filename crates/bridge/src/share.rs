//! Pictures that both the game's OpenGL and Kestrel's Vulkan device can use
//! without passing through the processor.
use crate::{
    card::Which,
    gl::{Gl, Kind, Picture},
};
use ash::{khr, vk};
use kestrel_render::{Clock, Part, clock::Times};
use std::{cell::RefCell, collections::VecDeque, ffi::c_void, time::Duration};
use wgpu::hal::{self, vulkan::Api};

pub const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

#[link(name = "kernel32")]
unsafe extern "system" {
    fn CloseHandle(handle: *mut c_void) -> i32;
}

struct Side {
    gl: Picture,
    view: wgpu::TextureView,
}
struct Pair {
    size: [u32; 2],
    game: Side,
    done: Side,
    /// How far away the game's own things are, then the hand and how far away
    /// that is. Made when first needed.
    layers: Option<[Side; 3]>,
    /// What the hand is made of, and its color without light.
    parts: Option<[Side; 2]>,
    /// For Minecraft's own picture: its blocks and how deep they are, how deep
    /// everything is by the time water comes, and that water.
    flat: Option<[Side; 4]>,
}
/// What the game drew itself, before Kestrel adds the world. Each has a color
/// and a distance.
pub struct Things {
    pub world: [wgpu::TextureView; 2],
    pub hand: [wgpu::TextureView; 2],
    /// What the hand is made of and its color without light, if the game said.
    pub parts: Option<[wgpu::TextureView; 2]>,
    /// Depth as seen from the sun, if the game drew that.
    pub casts: Option<wgpu::TextureView>,
}
pub struct Share {
    gl: Gl,
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    ready: (vk::Semaphore, u32),
    done: (vk::Semaphore, u32),
    pair: Option<Pair>,
    /// Whether the game said what this frame's hand is made of.
    handed: bool,
    /// The game's things seen from the sun, and how wide that picture is.
    casts: Option<(u32, Side)>,
    /// Whether `casts` belongs to this frame.
    cast: bool,
    pub card: Option<Which>,
    /// Where the time goes.
    pub clock: Clock,
    /// Whether the card has memory of its own.
    pub strong: bool,
    /// Work the card may not have finished, oldest first.
    sent: RefCell<VecDeque<wgpu::SubmissionIndex>>,
}
/// Most work to have waiting. A frame has one to three parts.
const WAITING: usize = 6;

fn text(e: impl std::fmt::Display) -> String {
    format!("Could not share the game's picture. {e}")
}
const LOST: &str = "Kestrel needs a Vulkan graphics driver.";

/// The same card the game draws with, opened for sharing.
fn device(cards: &[[u8; 16]]) -> Result<(wgpu::Device, wgpu::Queue), String> {
    let mut wanted = wgpu::InstanceDescriptor::new_without_display_handle();
    wanted.backends = wgpu::Backends::VULKAN;
    // Kestrel makes every list of draws itself, so nothing in them needs checking.
    wanted
        .flags
        .remove(wgpu::InstanceFlags::VALIDATION_INDIRECT_CALL);
    let instance = wgpu::Instance::new(wanted);
    let adapters = pollster::block_on(instance.enumerate_adapters(wgpu::Backends::VULKAN));
    let found = adapters.into_iter().find(|a| {
        // SAFETY: only reads which card this is.
        unsafe {
            a.as_hal::<Api>().is_some_and(|a| {
                let mut id = vk::PhysicalDeviceIDProperties::default();
                let mut all = vk::PhysicalDeviceProperties2::default().push_next(&mut id);
                let raw = a.shared_instance().raw_instance();
                raw.get_physical_device_properties2(a.raw_physical_device(), &mut all);
                cards.contains(&id.device_uuid)
            })
        }
    });
    let adapter = found.ok_or("Kestrel could not find the graphics card the game uses.")?;
    let features = wgpu::Features::VULKAN_EXTERNAL_MEMORY_WIN32;
    if !adapter.features().contains(features) {
        return Err("This graphics driver can't share pictures between programs.".into());
    }
    let mut wants = kestrel_render::wants(&adapter, true);
    wants.required_features |= features | (crate::plain::LISTS & adapter.features());
    let (features, limits) = (wants.required_features, wants.required_limits.clone());
    let hints = wgpu::MemoryHints::default();
    let signals = khr::external_semaphore_win32::NAME;
    // SAFETY: the extra extension is checked first, and nothing is removed.
    unsafe {
        let open = {
            let raw = adapter.as_hal::<Api>().ok_or(LOST)?;
            if !raw
                .physical_device_capabilities()
                .supports_extension(signals)
            {
                return Err("This graphics driver can't share signals.".into());
            }
            raw.open_with_callback(
                features,
                &limits,
                &hints,
                Some(Box::new(|args| args.extensions.push(signals))),
            )
            .map_err(text)?
        };
        adapter
            .create_device_from_hal::<Api>(open, &wants)
            .map_err(text)
    }
}

/// Which card this is, for asking Windows about it.
fn which(device: &wgpu::Device) -> Option<Which> {
    // SAFETY: only reads what the card is, into complete descriptions.
    unsafe {
        let hal = device.as_hal::<Api>()?;
        let raw = hal.shared_instance().raw_instance();
        let card = hal.raw_physical_device();
        let mut id = vk::PhysicalDeviceIDProperties::default();
        let mut all = vk::PhysicalDeviceProperties2::default().push_next(&mut id);
        raw.get_physical_device_properties2(card, &mut all);
        let name = all.properties.device_name_as_c_str().ok()?;
        let name = name.to_string_lossy().into_owned();
        if id.device_luid_valid == 0 {
            return None;
        }
        let part = |i: usize| u32::from_le_bytes(std::array::from_fn(|n| id.device_luid[i + n]));
        let memory = raw.get_physical_device_memory_properties(card);
        let own = |h: &&vk::MemoryHeap| h.flags.contains(vk::MemoryHeapFlags::DEVICE_LOCAL);
        let whole = memory.memory_heaps_as_slice().iter().filter(own);
        let whole = whole.map(|h| h.size).max().unwrap_or(0);
        Some(Which {
            name,
            luid: [part(0), part(4)],
            whole: whole as f32 / (1u32 << 30) as f32,
        })
    }
}

impl Share {
    /// Needs the game's OpenGL context on this thread.
    pub fn open() -> Result<Self, String> {
        let gl = Gl::load()?;
        gl.forget_errors();
        let (device, queue) = device(&gl.cards())?;
        let [ready, done] = [
            Self::semaphore(&gl, &device)?,
            Self::semaphore(&gl, &device)?,
        ];
        let strong = device.adapter_info().device_type == wgpu::DeviceType::DiscreteGpu;
        Ok(Self {
            card: which(&device),
            clock: Clock::new(&device, &queue),
            strong,
            gl,
            device,
            queue,
            ready,
            done,
            pair: None,
            casts: None,
            cast: false,
            handed: false,
            sent: RefCell::default(),
        })
    }

    /// From here on the time belongs to this part. Answers what it was before.
    pub fn mark(&self, part: Part) -> Part {
        self.gl.mark(Some(part));
        self.clock.turn(part)
    }
    /// See `Gl::draws_into`.
    pub fn draws_into(&self, frame: Option<u32>) {
        self.gl.draws_into(frame);
    }
    /// A frame is over. Answers its number and what the processor spent on it.
    /// `next` says whether to measure the card in the one that starts.
    pub fn frame(&self, next: bool) -> (u64, Times) {
        let next = next && self.clock.knows_card() && self.gl.knows_times();
        let (over, times) = self.clock.frame(next);
        self.gl.frame(self.clock.samples().then_some(over + 1));
        (over, times)
    }
    /// What the card spent on earlier frames: the game's part, then Kestrel's.
    pub fn answers(&self) -> [Vec<(u64, Times)>; 2] {
        [self.gl.answers(), self.clock.answers()]
    }

    fn semaphore(gl: &Gl, device: &wgpu::Device) -> Result<(vk::Semaphore, u32), String> {
        let kind = vk::ExternalSemaphoreHandleTypeFlags::OPAQUE_WIN32;
        // SAFETY: made and exported on the same device, and never destroyed.
        unsafe {
            let hal = device.as_hal::<Api>().ok_or(LOST)?;
            let raw = hal.raw_device();
            let mut export = vk::ExportSemaphoreCreateInfo::default().handle_types(kind);
            let info = vk::SemaphoreCreateInfo::default().push_next(&mut export);
            let semaphore = raw.create_semaphore(&info, None).map_err(text)?;
            let calls = khr::external_semaphore_win32::Device::new(
                hal.shared_instance().raw_instance(),
                raw,
            );
            let info = vk::SemaphoreGetWin32HandleInfoKHR::default()
                .semaphore(semaphore)
                .handle_type(kind);
            let handle = calls.get_semaphore_win32_handle(&info).map_err(text)? as *mut c_void;
            let name = gl.semaphore(handle);
            CloseHandle(handle);
            Ok((semaphore, name?))
        }
    }

    fn side(&self, size: [u32; 2], what: Kind, first: wgpu::TextureUses) -> Result<Side, String> {
        let (format, raw_format) = match what {
            Kind::Color => (FORMAT, vk::Format::R8G8B8A8_UNORM),
            Kind::Distance => (wgpu::TextureFormat::R32Float, vk::Format::R32_SFLOAT),
            Kind::Numbers => (
                wgpu::TextureFormat::Rgba32Float,
                vk::Format::R32G32B32A32_SFLOAT,
            ),
        };
        let kind = vk::ExternalMemoryHandleTypeFlags::OPAQUE_WIN32;
        let extent = wgpu::Extent3d {
            width: size[0],
            height: size[1],
            depth_or_array_layers: 1,
        };
        // SAFETY: the image, its memory and both descriptions agree. The library
        // owns the image and memory from `texture_from_raw` on.
        unsafe {
            let (texture, memory, bytes, handle) = {
                let hal = self.device.as_hal::<Api>().ok_or(LOST)?;
                let raw = hal.raw_device();
                let mut external = vk::ExternalMemoryImageCreateInfo::default().handle_types(kind);
                let info = vk::ImageCreateInfo::default()
                    .image_type(vk::ImageType::TYPE_2D)
                    .format(raw_format)
                    .extent(vk::Extent3D {
                        width: size[0],
                        height: size[1],
                        depth: 1,
                    })
                    .mip_levels(1)
                    .array_layers(1)
                    .samples(vk::SampleCountFlags::TYPE_1)
                    .usage(
                        vk::ImageUsageFlags::SAMPLED
                            | vk::ImageUsageFlags::COLOR_ATTACHMENT
                            | vk::ImageUsageFlags::TRANSFER_SRC
                            | vk::ImageUsageFlags::TRANSFER_DST,
                    )
                    .push_next(&mut external);
                let image = raw.create_image(&info, None).map_err(text)?;
                let needs = raw.get_image_memory_requirements(image);
                let instance = hal.shared_instance().raw_instance();
                let kinds =
                    instance.get_physical_device_memory_properties(hal.raw_physical_device());
                let fits = |i: &usize| {
                    needs.memory_type_bits & (1 << i) != 0
                        && kinds.memory_types[*i]
                            .property_flags
                            .contains(vk::MemoryPropertyFlags::DEVICE_LOCAL)
                };
                let index = (0..kinds.memory_type_count as usize).find(fits);
                let mut export = vk::ExportMemoryAllocateInfo::default().handle_types(kind);
                let mut own = vk::MemoryDedicatedAllocateInfo::default().image(image);
                let info = vk::MemoryAllocateInfo::default()
                    .allocation_size(needs.size)
                    .memory_type_index(index.unwrap_or(0) as u32)
                    .push_next(&mut export)
                    .push_next(&mut own);
                let memory = raw.allocate_memory(&info, None).map_err(text)?;
                raw.bind_image_memory(image, memory, 0).map_err(text)?;
                let calls = khr::external_memory_win32::Device::new(instance, raw);
                let info = vk::MemoryGetWin32HandleInfoKHR::default()
                    .memory(memory)
                    .handle_type(kind);
                let handle = calls.get_memory_win32_handle(&info).map_err(text)?;
                (image, memory, needs.size, handle as *mut c_void)
            };
            let picture = self.gl.picture(handle, bytes, size, what);
            CloseHandle(handle);
            let picture = picture?;
            let uses = wgpu::TextureUses::RESOURCE | wgpu::TextureUses::COLOR_TARGET;
            let texture = self.device.as_hal::<Api>().ok_or(LOST)?.texture_from_raw(
                texture,
                &hal::TextureDescriptor {
                    label: Some("shared"),
                    size: extent,
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format,
                    usage: uses | wgpu::TextureUses::COPY_SRC | wgpu::TextureUses::COPY_DST,
                    memory_flags: hal::MemoryFlags::empty(),
                    view_formats: Vec::new(),
                },
                None,
                hal::vulkan::TextureMemory::Dedicated(memory),
            );
            let texture = self.device.create_texture_from_hal::<Api>(
                texture,
                &wgpu::TextureDescriptor {
                    label: Some("shared"),
                    size: extent,
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format,
                    usage: wgpu::TextureUsages::TEXTURE_BINDING
                        | wgpu::TextureUsages::RENDER_ATTACHMENT
                        | wgpu::TextureUsages::COPY_SRC
                        | wgpu::TextureUsages::COPY_DST,
                    view_formats: &[],
                },
                first,
            );
            Ok(Side {
                gl: picture,
                view: texture.create_view(&Default::default()),
            })
        }
    }

    fn fit(&mut self, size: [u32; 2]) -> Result<(), String> {
        if self.pair.as_ref().is_none_or(|p| p.size != size) {
            if let Some(old) = self.pair.take() {
                // Neither device may still be using the old ones.
                self.gl.finish();
                self.device
                    .poll(wgpu::PollType::wait_indefinitely())
                    .map_err(text)?;
                self.gl.delete(&old.game.gl);
                self.gl.delete(&old.done.gl);
                for old in old.layers.into_iter().flatten() {
                    self.gl.delete(&old.gl);
                }
                for old in old.parts.into_iter().flatten() {
                    self.gl.delete(&old.gl);
                }
                for old in old.flat.into_iter().flatten() {
                    self.gl.delete(&old.gl);
                }
            }
            self.gl.forget_errors();
            self.pair = Some(Pair {
                size,
                game: self.side(size, Kind::Color, wgpu::TextureUses::RESOURCE)?,
                done: self.side(size, Kind::Color, wgpu::TextureUses::UNINITIALIZED)?,
                layers: None,
                parts: None,
                flat: None,
            });
        }
        Ok(())
    }

    /// Keep what the game drew of its world. `depth` holds the two numbers of
    /// the game's projection that shape its depth.
    pub fn keep(&mut self, size: [u32; 2], depth: [f32; 2]) -> Result<(), String> {
        self.cast = false;
        self.handed = false;
        self.fit(size)?;
        if self.pair.as_ref().is_some_and(|p| p.layers.is_none()) {
            self.gl.forget_errors();
            let first = wgpu::TextureUses::RESOURCE;
            let layers = [
                self.side(size, Kind::Distance, first)?,
                self.side(size, Kind::Color, first)?,
                self.side(size, Kind::Distance, first)?,
            ];
            if let Some(pair) = &mut self.pair {
                pair.layers = Some(layers);
            }
        }
        if let Some(pair) = &self.pair
            && let Some([distance, ..]) = &pair.layers
        {
            self.gl.measure(&distance.gl, depth)?;
            self.gl.keep(&pair.game.gl);
        }
        Ok(())
    }

    /// The game draws what its hand is made of until `leave_hand`. `sheet` is the
    /// size of the block pictures.
    pub fn enter_hand(&mut self, sheet: [u32; 2]) -> Result<(), String> {
        let Some(size) = self.pair.as_ref().map(|p| p.size) else {
            return Err("The hand came before the world.".into());
        };
        if self.pair.as_ref().is_some_and(|p| p.parts.is_none()) {
            self.gl.forget_errors();
            let first = wgpu::TextureUses::RESOURCE;
            let parts = [
                self.side(size, Kind::Numbers, first)?,
                self.side(size, Kind::Color, first)?,
            ];
            if let Some(pair) = &mut self.pair {
                pair.parts = Some(parts);
            }
        }
        if let Some([parts, bare]) = self.pair.as_ref().and_then(|p| p.parts.as_ref()) {
            self.gl.enter_hand([&parts.gl, &bare.gl], sheet)?;
            self.handed = true;
        }
        Ok(())
    }
    pub fn shimmer(&self, on: bool) {
        self.gl.shimmer(on);
    }
    pub fn leave_hand(&self) {
        self.gl.leave_hand();
    }

    /// The game draws as the sun sees it until `leave_sun`.
    pub fn enter_sun(&mut self, size: u32) -> Result<(), String> {
        if self.casts.as_ref().is_none_or(|c| c.0 != size) {
            if let Some((_, old)) = self.casts.take() {
                self.gl.finish();
                self.device
                    .poll(wgpu::PollType::wait_indefinitely())
                    .map_err(text)?;
                self.gl.delete(&old.gl);
            }
            self.gl.forget_errors();
            let side = self.side([size; 2], Kind::Distance, wgpu::TextureUses::RESOURCE)?;
            self.casts = Some((size, side));
        }
        self.gl.enter_sun(size as i32)
    }
    pub fn leave_sun(&mut self) -> Result<(), String> {
        self.gl.leave_sun(self.casts.as_ref().map(|c| &c.1.gl))?;
        self.cast = true;
        Ok(())
    }

    /// Draw the world around what the game drew itself. Everything since `keep`
    /// is the hand, with its own numbers for `depth`.
    pub fn around(
        &mut self,
        depth: [f32; 2],
        draw: impl FnOnce(Things, &wgpu::TextureView),
    ) -> Result<(), String> {
        let Some(pair) = &self.pair else {
            return Ok(());
        };
        let Some([distance, hand, hand_distance]) = &pair.layers else {
            return Ok(());
        };
        self.gl.measure(&hand_distance.gl, depth)?;
        self.gl.keep(&hand.gl);
        let casts = self.casts.as_ref().filter(|_| self.cast).map(|c| &c.1);
        let mut all = vec![&pair.game.gl, &distance.gl, &hand.gl, &hand_distance.gl];
        all.extend(casts.map(|c| &c.gl));
        let parts = pair.parts.as_ref().filter(|_| self.handed);
        all.extend(parts.iter().flat_map(|p| p.iter().map(|s| &s.gl)));
        let part = self.clock.part();
        self.gl.hand_over(&all, self.ready.1);
        self.turn(|| {
            let things = Things {
                world: [pair.game.view.clone(), distance.view.clone()],
                hand: [hand.view.clone(), hand_distance.view.clone()],
                parts: parts.map(|p| p.each_ref().map(|s| s.view.clone())),
                casts: casts.map(|c| c.view.clone()),
            };
            draw(things, &pair.done.view);
        })?;
        self.clock.turn(part);
        self.gl.take_back(&pair.done.gl, self.done.1, part);
        Ok(())
    }

    /// Draw the blocks of Minecraft's own picture, with the depth of each pixel.
    pub fn blocks(
        &mut self,
        size: [u32; 2],
        draw: impl FnOnce([&wgpu::TextureView; 2]),
    ) -> Result<(), String> {
        self.fit(size)?;
        if self.pair.as_ref().is_some_and(|p| p.flat.is_none()) {
            self.gl.forget_errors();
            let (own, game) = (
                wgpu::TextureUses::UNINITIALIZED,
                wgpu::TextureUses::RESOURCE,
            );
            let flat = [
                self.side(size, Kind::Color, own)?,
                self.side(size, Kind::Distance, own)?,
                self.side(size, Kind::Distance, game)?,
                self.side(size, Kind::Color, own)?,
            ];
            if let Some(pair) = &mut self.pair {
                pair.flat = Some(flat);
            }
        }
        let Some([color, depth, ..]) = self.pair.as_ref().and_then(|p| p.flat.as_ref()) else {
            return Ok(());
        };
        let part = self.clock.part();
        self.gl.hand_over(&[], self.ready.1);
        self.turn(|| draw([&color.view, &depth.view]))?;
        self.clock.turn(part);
        self.gl.lay(&color.gl, Some(&depth.gl), self.done.1, part)
    }
    /// Draw what is clear in it over everything the game has drawn by now. `draw`
    /// gets how deep that is and the picture to fill.
    pub fn water(
        &mut self,
        draw: impl FnOnce(&wgpu::TextureView, &wgpu::TextureView),
    ) -> Result<(), String> {
        let Some([_, _, there, water]) = self.pair.as_ref().and_then(|p| p.flat.as_ref()) else {
            return Err("The water came before the blocks.".into());
        };
        self.gl.measure(&there.gl, [0.; 2])?;
        let part = self.clock.part();
        self.gl.hand_over(&[&there.gl], self.ready.1);
        self.turn(|| draw(&there.view, &water.view))?;
        self.clock.turn(part);
        self.gl.lay(&water.gl, None, self.done.1, part)
    }

    /// Run Kestrel's drawing between the game's and the game's next.
    fn turn(&self, draw: impl FnOnce()) -> Result<(), String> {
        // SAFETY: every signal has exactly one wait, in this order.
        unsafe {
            let queue = self.queue.as_hal::<Api>().ok_or(LOST)?;
            queue.add_wait_semaphore(self.ready.0, None, vk::PipelineStageFlags::ALL_COMMANDS);
        }
        draw();
        // SAFETY: as above. The empty submission carries the signal.
        unsafe {
            let queue = self.queue.as_hal::<Api>().ok_or(LOST)?;
            queue.add_signal_semaphore(self.done.0, None);
        }
        let mut sent = self.sent.borrow_mut();
        sent.push_back(self.queue.submit([]));
        // Nothing else slows the game down when its window isn't on the screen.
        if sent.len() > WAITING {
            let wait = wgpu::PollType::Wait {
                submission_index: sent.pop_front(),
                timeout: Some(Duration::from_secs(1)),
            };
            let part = self.clock.turn(Part::Card);
            let waited = self.device.poll(wait);
            self.clock.turn(part);
            match waited {
                Ok(_) | Err(wgpu::PollError::Timeout) => {}
                Err(e) => return Err(text(e)),
            }
        }
        Ok(())
    }

    /// Draw over the game's current picture. `draw` gets a copy of it and the
    /// picture to fill, which replaces the game's.
    pub fn over(
        &mut self,
        size: [u32; 2],
        draw: impl FnOnce(&wgpu::TextureView, &wgpu::TextureView),
    ) -> Result<(), String> {
        self.fit(size)?;
        let Some(pair) = &self.pair else {
            return Ok(());
        };
        self.gl.keep(&pair.game.gl);
        self.gl.hand_over(&[&pair.game.gl], self.ready.1);
        let part = self.clock.part();
        self.turn(|| {
            self.clock.alone(Some(part));
            draw(&pair.game.view, &pair.done.view);
            self.clock.alone(None);
        })?;
        self.gl.take_back(&pair.done.gl, self.done.1, part);
        Ok(())
    }
}
