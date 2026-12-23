//! What the renderer asks of a graphics card.
use wgpu as g;

/// Hardware ray tracing, which is optional.
pub const RAYS: g::Features = g::Features::EXPERIMENTAL_RAY_QUERY;

/// How to open this card. Without `full` it is treated like an old one, for
/// tests. Hosts may add to the features.
pub fn wants(adapter: &g::Adapter, full: bool) -> g::DeviceDescriptor<'static> {
    let has = adapter.limits();
    let mut limits = g::Limits::downlevel_defaults().using_resolution(has.clone());
    // Every block picture is a layer of its own.
    limits.max_texture_array_layers = has.max_texture_array_layers;
    let mut features = g::Features::empty();
    if full {
        features |= crate::clock::features(adapter.features());
    }
    let mut experimental = g::ExperimentalFeatures::disabled();
    if full && adapter.features().contains(RAYS) && has.max_storage_buffer_binding_size >= 512 << 20
    {
        features |= RAYS;
        limits = limits.using_acceleration_structure_values(has.clone());
        // Rays read two more pictures than an old card has room for.
        limits.max_sampled_textures_per_shader_stage =
            has.max_sampled_textures_per_shader_stage.min(24);
        limits.max_storage_buffer_binding_size = has.max_storage_buffer_binding_size.min(2 << 30);
        limits.max_buffer_size = has.max_buffer_size.min(2 << 30);
        // SAFETY: only `rays.rs` uses these, with buffers that outlive each build.
        experimental = unsafe { g::ExperimentalFeatures::enabled() };
    }
    g::DeviceDescriptor {
        label: Some("kestrel"),
        required_features: features,
        required_limits: limits,
        experimental_features: experimental,
        ..Default::default()
    }
}
