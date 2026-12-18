//! Match the play viewport's backend order and limits without a window or surface.
use crate::Error;
use wgpu::Backends;

pub(super) fn create() -> Result<(wgpu::Device, wgpu::Queue), Error> {
    let enabled = wgpu::Instance::enabled_backend_features();
    for backend in [Backends::VULKAN, Backends::DX12, Backends::METAL] {
        if !enabled.contains(backend) {
            continue;
        }
        let mut desc = wgpu::InstanceDescriptor::new_without_display_handle();
        desc.backends = backend;
        let instance = wgpu::Instance::new(desc);
        let Ok(adapter) =
            pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::HighPerformance,
                ..Default::default()
            }))
        else {
            continue;
        };
        let request = wgpu::DeviceDescriptor {
            label: Some("Kestrel playback device"),
            required_limits: wgpu::Limits::downlevel_defaults().using_resolution(adapter.limits()),
            ..Default::default()
        };
        if let Ok(pair) = pollster::block_on(adapter.request_device(&request)) {
            return Ok(pair);
        }
    }
    Err(Error::Device)
}
