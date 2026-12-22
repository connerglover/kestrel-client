//! Trusted window and device resources for one native play viewport.
use crate::surface::Target;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use wgpu::{Backends, SurfaceCapabilities, TextureFormat};
use winit::{event_loop::ActiveEventLoop, window::Window};

/// Keep window handles, adapter details and driver messages out of diagnostics.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DisplayError {
    Adapter,
    Device,
    DeviceLost,
    Surface,
    Incompatible,
    Size,
    Configure,
}

pub(crate) struct Display {
    surface: Option<wgpu::Surface<'static>>,
    instance: wgpu::Instance,
    adapter: wgpu::Adapter,
    pub(crate) device: wgpu::Device,
    pub(crate) queue: wgpu::Queue,
    pub(crate) format: TextureFormat,
    lost: Arc<AtomicBool>,
    configured: bool,
}

impl Display {
    pub(crate) fn new(window: Arc<Window>, events: &ActiveEventLoop) -> Result<Self, DisplayError> {
        let mut error = DisplayError::Adapter;
        for backend in [Backends::VULKAN, Backends::DX12, Backends::METAL] {
            if wgpu::Instance::enabled_backend_features().contains(backend) {
                match Self::open(&window, events, backend) {
                    Ok(display) => return Ok(display),
                    Err(e) => error = e,
                }
            }
        }
        Err(error)
    }

    fn open(
        window: &Arc<Window>,
        events: &ActiveEventLoop,
        backend: Backends,
    ) -> Result<Self, DisplayError> {
        let mut desc = wgpu::InstanceDescriptor::new_with_display_handle(Box::new(
            events.owned_display_handle(),
        ));
        desc.backends = backend;
        let instance = wgpu::Instance::new(desc);
        let surface = instance
            .create_surface(Arc::clone(window))
            .map_err(|_| DisplayError::Surface)?;
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            compatible_surface: Some(&surface),
            power_preference: wgpu::PowerPreference::HighPerformance,
            ..Default::default()
        }))
        .map_err(|_| DisplayError::Adapter)?;
        let format = select_format(&surface.get_capabilities(&adapter), None)?;
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("Kestrel play device"),
            required_limits: wgpu::Limits::downlevel_defaults().using_resolution(adapter.limits()),
            ..Default::default()
        }))
        .map_err(|_| DisplayError::Device)?;
        let lost = watch_device(&device);
        let mut display = Self {
            surface: Some(surface),
            instance,
            adapter,
            device,
            queue,
            format,
            lost,
            configured: false,
        };
        display.configure(window.inner_size().into())?;
        Ok(display)
    }

    pub(crate) fn lost(&self) -> bool {
        self.lost.load(Ordering::Acquire)
    }

    pub(crate) fn target(&self, size: [u32; 2]) -> Result<Target<'_, '_>, DisplayError> {
        if self.lost() {
            return Err(DisplayError::DeviceLost);
        }
        if !self.configured && !size.contains(&0) {
            return Err(DisplayError::Configure);
        }
        // Viewport::present checks for a stale extent before acquiring a frame.
        Ok(Target {
            surface: self.surface.as_ref().ok_or(DisplayError::Surface)?,
            device: &self.device,
            queue: &self.queue,
            size,
        })
    }

    pub(crate) fn configure(&mut self, size: [u32; 2]) -> Result<(), DisplayError> {
        self.configured = false;
        if self.lost() {
            return Err(DisplayError::DeviceLost);
        }
        let surface = self.surface.as_ref().ok_or(DisplayError::Surface)?;
        select_format(&surface.get_capabilities(&self.adapter), Some(self.format))?;
        if !drawable(size, self.device.limits().max_texture_dimension_2d)? {
            return Ok(());
        }
        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format: self.format,
            color_space: wgpu::SurfaceColorSpace::Auto,
            width: size[0],
            height: size[1],
            present_mode: wgpu::PresentMode::Fifo,
            desired_maximum_frame_latency: 1,
            alpha_mode: wgpu::CompositeAlphaMode::Auto,
            view_formats: Vec::new(),
        };
        // wgpu caches the requested configuration even when the backend rejects it.
        checked_configuration(&self.device, || surface.configure(&self.device, &config))?;
        if self.lost() {
            return Err(DisplayError::DeviceLost);
        }
        self.configured = true;
        Ok(())
    }

    /// Keep the viewport's pipelines only if the new surface can use the same
    /// device and format. On failure the host may rebuild the whole display.
    pub(crate) fn recreate(&mut self, window: Arc<Window>) -> Result<(), DisplayError> {
        // A second swapchain for the same HWND must not overlap its predecessor.
        self.configured = false;
        self.surface = None;
        let size = window.inner_size();
        self.surface = Some(
            self.instance
                .create_surface(window)
                .map_err(|_| DisplayError::Surface)?,
        );
        self.configure(size.into())
    }
}

fn watch_device(device: &wgpu::Device) -> Arc<AtomicBool> {
    let lost = Arc::new(AtomicBool::new(false));
    let signal = Arc::clone(&lost);
    device.set_device_lost_callback(move |_, _| signal.store(true, Ordering::Release));
    lost
}

fn checked_configuration(
    device: &wgpu::Device,
    configure: impl FnOnce(),
) -> Result<(), DisplayError> {
    let memory = device.push_error_scope(wgpu::ErrorFilter::OutOfMemory);
    let internal = device.push_error_scope(wgpu::ErrorFilter::Internal);
    let validation = device.push_error_scope(wgpu::ErrorFilter::Validation);
    configure();
    // Unwind all three scopes in LIFO order, including on failure.
    let mut failed = false;
    for scope in [validation, internal, memory] {
        failed |= pollster::block_on(scope.pop()).is_some();
    }
    if failed {
        Err(DisplayError::Configure)
    } else {
        Ok(())
    }
}

fn select_format(
    caps: &SurfaceCapabilities,
    required: Option<TextureFormat>,
) -> Result<TextureFormat, DisplayError> {
    use TextureFormat::{Bgra8Unorm, Bgra8UnormSrgb, Rgba8Unorm, Rgba8UnormSrgb};
    if !caps.present_modes.contains(&wgpu::PresentMode::Fifo) {
        return Err(DisplayError::Incompatible);
    }
    caps.formats
        .iter()
        .copied()
        .filter(|&format| {
            matches!(
                format,
                Rgba8Unorm | Rgba8UnormSrgb | Bgra8Unorm | Bgra8UnormSrgb
            ) && required.is_none_or(|old| old == format)
        })
        // sRGB targets blend in linear light without the scene's extra
        // display copy. Preserve the surface's order within each class.
        .min_by_key(|format| !format.is_srgb())
        .ok_or(DisplayError::Incompatible)
}

fn drawable([width, height]: [u32; 2], max_dimension: u32) -> Result<bool, DisplayError> {
    if width == 0 || height == 0 {
        return Ok(false);
    }
    // Match the scene's depth and color attachment budget before allocating.
    if width.max(height) > max_dimension || u64::from(width) * u64::from(height) > 32 * 1024 * 1024
    {
        return Err(DisplayError::Size);
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "requires a GPU"]
    fn gpu_validation_failure_and_explicit_device_destroy() {
        let gpu = kestrel_studio::capture::Offscreen::new().unwrap();
        let device = gpu.device();
        let lost = watch_device(device);
        let result = checked_configuration(device, || {
            // Inject a validation error without creating a native window.
            let _ = device.create_buffer(&wgpu::BufferDescriptor {
                label: None,
                size: 4,
                usage: wgpu::BufferUsages::empty(),
                mapped_at_creation: false,
            });
        });
        assert_eq!(result, Err(DisplayError::Configure));
        assert_eq!(checked_configuration(device, || {}), Ok(()));
        assert!(!lost.load(Ordering::Acquire));
        device.destroy();
        device
            .poll(wgpu::PollType::Wait {
                submission_index: None,
                timeout: Some(std::time::Duration::from_secs(5)),
            })
            .unwrap();
        assert!(lost.load(Ordering::Acquire));
    }

    #[test]
    fn prefers_advertised_srgb_and_keeps_the_first_compatible_fallback() {
        use TextureFormat::{Bgra8Unorm, Bgra8UnormSrgb, Rgba8Unorm, Rgba8UnormSrgb, Rgba16Float};
        let mut caps = SurfaceCapabilities {
            formats: vec![
                Rgba16Float,
                Rgba8Unorm,
                Bgra8Unorm,
                Bgra8UnormSrgb,
                Rgba8UnormSrgb,
            ],
            present_modes: vec![wgpu::PresentMode::Fifo],
            ..Default::default()
        };
        assert_eq!(select_format(&caps, None), Ok(Bgra8UnormSrgb));
        caps.formats.swap(3, 4);
        assert_eq!(select_format(&caps, None), Ok(Rgba8UnormSrgb));
        caps.formats.truncate(3);
        assert_eq!(select_format(&caps, None), Ok(Rgba8Unorm));
        caps.formats.swap(1, 2);
        assert_eq!(select_format(&caps, None), Ok(Bgra8Unorm));
        caps.formats.truncate(1);
        assert_eq!(select_format(&caps, None), Err(DisplayError::Incompatible));
    }

    #[test]
    fn preserves_pipeline_format_when_preference_changes() {
        use TextureFormat::{Bgra8Unorm, Rgba8UnormSrgb, Rgba16Float};
        let mut caps = SurfaceCapabilities {
            formats: vec![Rgba16Float, Bgra8Unorm, Rgba8UnormSrgb],
            present_modes: vec![wgpu::PresentMode::Fifo],
            ..Default::default()
        };
        assert_eq!(select_format(&caps, None), Ok(Rgba8UnormSrgb));
        assert_eq!(select_format(&caps, Some(Bgra8Unorm)), Ok(Bgra8Unorm));
        assert_eq!(
            select_format(&caps, Some(Rgba8UnormSrgb)),
            Ok(Rgba8UnormSrgb)
        );
        caps.formats.pop();
        assert_eq!(
            select_format(&caps, Some(Rgba8UnormSrgb)),
            Err(DisplayError::Incompatible)
        );
        caps.present_modes.clear();
        assert_eq!(select_format(&caps, None), Err(DisplayError::Incompatible));
    }

    #[test]
    fn defers_minimized_and_checks_device_and_scene_limits() {
        assert_eq!(drawable([0, 1000], 8192), Ok(false));
        assert_eq!(drawable([1000, 0], 8192), Ok(false));
        assert_eq!(drawable([8192, 4096], 8192), Ok(true));
        assert_eq!(drawable([1, 8193], 8192), Err(DisplayError::Size));
        assert_eq!(drawable([8192, 4097], 8192), Err(DisplayError::Size));
        assert_eq!(drawable([u32::MAX; 2], u32::MAX), Err(DisplayError::Size));
    }
}
