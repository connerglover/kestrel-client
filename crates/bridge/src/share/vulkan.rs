//! With Vulkan, whose memory and semaphores OpenGL can import.
use super::{Gl, Kind, Picture, Which, text};
use ash::{khr, vk};
use wgpu::hal::{self, vulkan::Api};

pub const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
pub const NAME: &str = "Vulkan";
const LOST: &str = "Kestrel needs a Vulkan graphics driver.";

#[cfg(windows)]
mod handles {
    use super::{khr, vk};
    use crate::gl::Handle;
    use std::ffi::c_void;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn CloseHandle(handle: *mut c_void) -> i32;
    }
    pub const SHARES: &std::ffi::CStr = khr::external_memory_win32::NAME;
    pub const SIGNALS: &std::ffi::CStr = khr::external_semaphore_win32::NAME;
    pub const SIGNAL: vk::ExternalSemaphoreHandleTypeFlags =
        vk::ExternalSemaphoreHandleTypeFlags::OPAQUE_WIN32;
    pub const MEMORY: vk::ExternalMemoryHandleTypeFlags =
        vk::ExternalMemoryHandleTypeFlags::OPAQUE_WIN32;

    /// # Safety
    /// The semaphore was made for `SIGNAL` on this device.
    pub unsafe fn signal(
        instance: &ash::Instance,
        device: &ash::Device,
        semaphore: vk::Semaphore,
    ) -> Result<Handle, vk::Result> {
        let info = vk::SemaphoreGetWin32HandleInfoKHR::default()
            .semaphore(semaphore)
            .handle_type(SIGNAL);
        let calls = khr::external_semaphore_win32::Device::new(instance, device);
        // SAFETY: as the caller promises.
        unsafe { calls.get_semaphore_win32_handle(&info) }.map(|h| h as Handle)
    }
    /// # Safety
    /// The memory was made for `MEMORY` on this device.
    pub unsafe fn memory(
        instance: &ash::Instance,
        device: &ash::Device,
        memory: vk::DeviceMemory,
    ) -> Result<Handle, vk::Result> {
        let info = vk::MemoryGetWin32HandleInfoKHR::default()
            .memory(memory)
            .handle_type(MEMORY);
        let calls = khr::external_memory_win32::Device::new(instance, device);
        // SAFETY: as the caller promises.
        unsafe { calls.get_memory_win32_handle(&info) }.map(|h| h as Handle)
    }
    /// # Safety
    /// The handle came from here, and OpenGL has imported it.
    pub unsafe fn close(handle: Handle) {
        // SAFETY: importing leaves the handle with us.
        unsafe { CloseHandle(handle) };
    }
}
#[cfg(not(windows))]
mod handles {
    use super::{khr, vk};
    use crate::gl::Handle;

    pub const SHARES: &std::ffi::CStr = khr::external_memory_fd::NAME;
    pub const SIGNALS: &std::ffi::CStr = khr::external_semaphore_fd::NAME;
    pub const SIGNAL: vk::ExternalSemaphoreHandleTypeFlags =
        vk::ExternalSemaphoreHandleTypeFlags::OPAQUE_FD;
    pub const MEMORY: vk::ExternalMemoryHandleTypeFlags =
        vk::ExternalMemoryHandleTypeFlags::OPAQUE_FD;

    /// # Safety
    /// The semaphore was made for `SIGNAL` on this device.
    pub unsafe fn signal(
        instance: &ash::Instance,
        device: &ash::Device,
        semaphore: vk::Semaphore,
    ) -> Result<Handle, vk::Result> {
        let info = vk::SemaphoreGetFdInfoKHR::default()
            .semaphore(semaphore)
            .handle_type(SIGNAL);
        let calls = khr::external_semaphore_fd::Device::new(instance, device);
        // SAFETY: as the caller promises.
        unsafe { calls.get_semaphore_fd(&info) }
    }
    /// # Safety
    /// The memory was made for `MEMORY` on this device.
    pub unsafe fn memory(
        instance: &ash::Instance,
        device: &ash::Device,
        memory: vk::DeviceMemory,
    ) -> Result<Handle, vk::Result> {
        let info = vk::MemoryGetFdInfoKHR::default()
            .memory(memory)
            .handle_type(MEMORY);
        let calls = khr::external_memory_fd::Device::new(instance, device);
        // SAFETY: as the caller promises.
        unsafe { calls.get_memory_fd(&info) }
    }
    /// Importing a file gives it to OpenGL, so nothing is left to close.
    ///
    /// # Safety
    /// None here.
    pub unsafe fn close(_: Handle) {}
}

/// The same card the game draws with, opened for sharing.
pub fn open(gl: &Gl) -> Result<(wgpu::Device, wgpu::Queue), String> {
    let (cards, signals) = (gl.cards(), gl.signals());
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
    let mut wants = kestrel_render::wants(&adapter, true);
    wants.required_features |= crate::plain::LISTS & adapter.features();
    let (features, limits) = (wants.required_features, wants.required_limits.clone());
    let hints = wgpu::MemoryHints::default();
    // SAFETY: the extra extension is checked first, and nothing is removed.
    unsafe {
        let open = {
            let raw = adapter.as_hal::<Api>().ok_or(LOST)?;
            let has = raw.physical_device_capabilities();
            // The library turns this one on itself wherever it is there.
            if !has.supports_extension(handles::SHARES) {
                return Err("This graphics driver can't share pictures between programs.".into());
            }
            if signals && !has.supports_extension(handles::SIGNALS) {
                return Err("This graphics driver can't share signals.".into());
            }
            raw.open_with_callback(
                features,
                &limits,
                &hints,
                Some(Box::new(move |args| {
                    if signals {
                        args.extensions.push(handles::SIGNALS);
                    }
                })),
            )
            .map_err(text)?
        };
        adapter
            .create_device_from_hal::<Api>(open, &wants)
            .map_err(text)
    }
}

/// Which card this is, for asking the system about it.
pub fn which(device: &wgpu::Device) -> Option<Which> {
    // SAFETY: only reads what the card is, into complete descriptions.
    unsafe {
        let hal = device.as_hal::<Api>()?;
        let raw = hal.shared_instance().raw_instance();
        let card = hal.raw_physical_device();
        let known = raw.enumerate_device_extension_properties(card).ok()?;
        let bus = ash::ext::pci_bus_info::NAME;
        let on_bus = { known.iter() }.any(|e| e.extension_name_as_c_str() == Ok(bus));
        let mut id = vk::PhysicalDeviceIDProperties::default();
        let mut place = vk::PhysicalDevicePCIBusInfoPropertiesEXT::default();
        let mut all = vk::PhysicalDeviceProperties2::default().push_next(&mut id);
        if on_bus {
            all = all.push_next(&mut place);
        }
        raw.get_physical_device_properties2(card, &mut all);
        let name = all.properties.device_name_as_c_str().ok()?;
        let name = name.to_string_lossy().into_owned();
        if cfg!(windows) && id.device_luid_valid == 0 {
            return None;
        }
        let pci = if on_bus {
            let (domain, bus) = (place.pci_domain, place.pci_bus);
            let (device, function) = (place.pci_device, place.pci_function);
            format!("{domain:04x}:{bus:02x}:{device:02x}.{function}")
        } else {
            String::new()
        };
        let part = |i: usize| u32::from_le_bytes(std::array::from_fn(|n| id.device_luid[i + n]));
        let memory = raw.get_physical_device_memory_properties(card);
        let own = |h: &&vk::MemoryHeap| h.flags.contains(vk::MemoryHeapFlags::DEVICE_LOCAL);
        let whole = memory.memory_heaps_as_slice().iter().filter(own);
        let whole = whole.map(|h| h.size).max().unwrap_or(0);
        Some(Which {
            name,
            luid: [part(0), part(4)],
            pci,
            whole: whole as f32 / (1u32 << 30) as f32,
        })
    }
}

/// The game is ready, and Kestrel is done, each for Vulkan and OpenGL.
pub struct Signals([(vk::Semaphore, u32); 2]);
impl Signals {
    pub fn open(gl: &Gl, device: &wgpu::Device) -> Result<Option<Self>, String> {
        if !gl.signals() {
            return Ok(None);
        }
        Ok(Some(Self([Self::one(gl, device)?, Self::one(gl, device)?])))
    }
    /// What OpenGL calls them.
    pub fn names(&self) -> [u32; 2] {
        self.0.map(|s| s.1)
    }
    /// What comes now waits until the game is ready.
    pub fn before(&self, queue: &wgpu::Queue) -> Result<(), String> {
        // SAFETY: every signal has exactly one wait, in this order.
        unsafe {
            let queue = queue.as_hal::<Api>().ok_or(LOST)?;
            queue.add_wait_semaphore(self.0[0].0, None, vk::PipelineStageFlags::ALL_COMMANDS);
        }
        Ok(())
    }
    /// The next submission says that Kestrel is done.
    pub fn after(&self, queue: &wgpu::Queue) -> Result<(), String> {
        // SAFETY: as above. The empty submission carries the signal.
        unsafe {
            let queue = queue.as_hal::<Api>().ok_or(LOST)?;
            queue.add_signal_semaphore(self.0[1].0, None);
        }
        Ok(())
    }

    fn one(gl: &Gl, device: &wgpu::Device) -> Result<(vk::Semaphore, u32), String> {
        let kind = handles::SIGNAL;
        // SAFETY: made and exported on the same device, and never destroyed.
        unsafe {
            let hal = device.as_hal::<Api>().ok_or(LOST)?;
            let raw = hal.raw_device();
            let mut export = vk::ExportSemaphoreCreateInfo::default().handle_types(kind);
            let info = vk::SemaphoreCreateInfo::default().push_next(&mut export);
            let semaphore = raw.create_semaphore(&info, None).map_err(text)?;
            let instance = hal.shared_instance().raw_instance();
            let handle = handles::signal(instance, raw, semaphore).map_err(text)?;
            let name = gl.semaphore(handle);
            handles::close(handle);
            Ok((semaphore, name?))
        }
    }
}

pub fn picture(
    gl: &Gl,
    device: &wgpu::Device,
    size: [u32; 2],
    what: Kind,
    first: wgpu::TextureUses,
) -> Result<(Picture, wgpu::Texture), String> {
    let (format, raw_format) = match what {
        Kind::Color => (FORMAT, vk::Format::R8G8B8A8_UNORM),
        Kind::Distance => (wgpu::TextureFormat::R32Float, vk::Format::R32_SFLOAT),
        Kind::Numbers => (
            wgpu::TextureFormat::Rgba32Float,
            vk::Format::R32G32B32A32_SFLOAT,
        ),
    };
    let kind = handles::MEMORY;
    let extent = wgpu::Extent3d {
        width: size[0],
        height: size[1],
        depth_or_array_layers: 1,
    };
    // SAFETY: the image, its memory and both descriptions agree. The library
    // owns the image and memory from `texture_from_raw` on.
    unsafe {
        let (texture, memory, bytes, handle) = {
            let hal = device.as_hal::<Api>().ok_or(LOST)?;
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
            let kinds = instance.get_physical_device_memory_properties(hal.raw_physical_device());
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
            let handle = handles::memory(instance, raw, memory).map_err(text)?;
            (image, memory, needs.size, handle)
        };
        let picture = gl.picture(handle, bytes, size, what);
        handles::close(handle);
        let picture = picture?;
        let uses = wgpu::TextureUses::RESOURCE | wgpu::TextureUses::COLOR_TARGET;
        let texture = device.as_hal::<Api>().ok_or(LOST)?.texture_from_raw(
            texture,
            &hal::TextureDescriptor {
                label: Some("shared"),
                size: extent,
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: uses | wgpu::TextureUses::COPY_SRC | wgpu::TextureUses::COPY_DST,
                texture_binding_view_dimension: None,
                memory_flags: hal::MemoryFlags::empty(),
                view_formats: Vec::new(),
            },
            None,
            hal::vulkan::TextureMemory::Dedicated(memory),
        );
        let texture = device.create_texture_from_hal::<Api>(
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
                texture_binding_view_dimension: None,
                view_formats: &[],
            },
            first,
            // OpenGL draws in it, so the library mustn't empty it.
            true,
        );
        Ok((picture, texture))
    }
}
