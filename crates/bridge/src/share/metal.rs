//! With Metal, through surfaces that belong to the system (IOSurface).
use super::{Gl, Kind, Picture, Which, text};
use objc2_core_foundation::{CFDictionary, CFNumber, CFString};
use objc2_io_surface::{
    IOSurfaceRef, kIOSurfaceBytesPerElement, kIOSurfaceHeight, kIOSurfacePixelFormat,
    kIOSurfaceWidth,
};
use objc2_metal::{
    MTLCommandBuffer, MTLCommandQueue, MTLDevice, MTLPixelFormat, MTLStorageMode,
    MTLTextureDescriptor, MTLTextureType, MTLTextureUsage,
};
use wgpu::hal::{self, metal::Api};

/// The only order that Apple's OpenGL shares.
pub const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Bgra8Unorm;
pub const NAME: &str = "Metal";
const LOST: &str = "Kestrel needs a Mac with Metal.";

/// A Mac's surfaces work on every card it has, so this takes the strongest.
pub fn open(_: &Gl) -> Result<(wgpu::Device, wgpu::Queue), String> {
    let mut wanted = wgpu::InstanceDescriptor::new_without_display_handle();
    wanted.backends = wgpu::Backends::METAL;
    // Kestrel makes every list of draws itself, so nothing in them needs checking.
    wanted
        .flags
        .remove(wgpu::InstanceFlags::VALIDATION_INDIRECT_CALL);
    let instance = wgpu::Instance::new(wanted);
    let options = wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        ..Default::default()
    };
    let adapter = pollster::block_on(instance.request_adapter(&options)).map_err(|_| LOST)?;
    let mut wants = kestrel_render::wants(&adapter, true);
    wants.required_features |= crate::plain::LISTS & adapter.features();
    pollster::block_on(adapter.request_device(&wants)).map_err(text)
}

/// Which card this is. A Mac doesn't say how busy it is.
pub fn which(device: &wgpu::Device) -> Option<Which> {
    Some(Which {
        name: device.adapter_info().name,
        ..Default::default()
    })
}

/// Both sides take turns: OpenGL sends its work before Metal's, and `settle` sees to
/// it that Metal's comes before what OpenGL does next.
pub struct Signals;
impl Signals {
    pub fn open(_: &Gl, _: &wgpu::Device) -> Result<Option<Self>, String> {
        Ok(Some(Self))
    }
    pub fn names(&self) -> [u32; 2] {
        [0; 2]
    }
    pub fn before(&self, _: &wgpu::Queue) -> Result<(), String> {
        Ok(())
    }
    pub fn after(&self, _: &wgpu::Queue) -> Result<(), String> {
        Ok(())
    }
}
/// Wait until the system has put everything submitted so far in line. That doesn't
/// wait for the card.
pub fn settle(queue: &wgpu::Queue) -> Result<(), String> {
    // SAFETY: an empty list of work, which changes nothing.
    let queue = unsafe { queue.as_hal::<Api>() }.ok_or(LOST)?;
    let last = queue.as_raw().commandBuffer().ok_or(LOST)?;
    last.commit();
    last.waitUntilScheduled();
    Ok(())
}

pub fn picture(
    gl: &Gl,
    device: &wgpu::Device,
    size: [u32; 2],
    what: Kind,
    first: wgpu::TextureUses,
) -> Result<(Picture, wgpu::Texture), String> {
    // The letters are how the system names each kind.
    let (format, raw_format, letters, bytes) = match what {
        Kind::Color => (FORMAT, MTLPixelFormat::BGRA8Unorm, b"BGRA", 4),
        Kind::Distance => (
            wgpu::TextureFormat::R32Float,
            MTLPixelFormat::R32Float,
            b"L00f",
            4,
        ),
        Kind::Numbers => (
            wgpu::TextureFormat::Rgba32Float,
            MTLPixelFormat::RGBA32Float,
            b"RGfA",
            16,
        ),
    };
    let numbers = [
        size[0] as i32,
        size[1] as i32,
        bytes,
        i32::from_be_bytes(*letters),
    ]
    .map(CFNumber::new_i32);
    // SAFETY: names that the system keeps.
    let names: [&CFString; 4] = unsafe {
        [
            kIOSurfaceWidth,
            kIOSurfaceHeight,
            kIOSurfaceBytesPerElement,
            kIOSurfacePixelFormat,
        ]
    };
    let about = CFDictionary::from_slices(&names, &numbers.each_ref().map(|n| &**n));
    // SAFETY: every name has the kind of value it needs.
    let surface = unsafe { IOSurfaceRef::new(about.as_opaque()) };
    let surface = surface.ok_or_else(|| text("The system has no room for it."))?;
    let described = wgpu::TextureDescriptor {
        label: Some("shared"),
        size: wgpu::Extent3d {
            width: size[0],
            height: size[1],
            depth_or_array_layers: 1,
        },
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
    };
    // SAFETY: both descriptions agree with the surface, which the texture keeps.
    let texture = unsafe {
        let hal = device.as_hal::<Api>().ok_or(LOST)?;
        let raw = hal.raw_device();
        let about = MTLTextureDescriptor::new();
        about.setTextureType(MTLTextureType::Type2D);
        about.setPixelFormat(raw_format);
        about.setWidth(size[0] as usize);
        about.setHeight(size[1] as usize);
        about.setUsage(MTLTextureUsage::ShaderRead | MTLTextureUsage::RenderTarget);
        about.setStorageMode(if raw.hasUnifiedMemory() {
            MTLStorageMode::Shared
        } else {
            MTLStorageMode::Managed
        });
        let made = raw.newTextureWithDescriptor_iosurface_plane(&about, &surface, 0);
        let made = made.ok_or_else(|| text("Metal refused it."))?;
        let extent = hal::CopyExtent {
            width: size[0],
            height: size[1],
            depth: 1,
        };
        let made = hal::metal::Device::texture_from_raw(
            made,
            format,
            MTLTextureType::Type2D,
            1,
            1,
            extent,
            None,
        );
        device.create_texture_from_hal::<Api>(made, &described, first, true)
    };
    Ok((gl.picture(surface, 0, size, what)?, texture))
}
