//! For a world that Kestrel draws: what Horizon still draws of it goes into pictures of their
//! own, mobs and particles into one and the hand into another.
pub(super) struct Layers {
    size: [u32; 2],
    format: wgpu::TextureFormat,
    /// Color and depth, for the world and for the hand.
    pub views: [[wgpu::TextureView; 2]; 2],
}

/// The layers in `slot`, made again when the picture's size or format is another one.
pub(super) fn fit(
    slot: &mut Option<Layers>,
    device: &wgpu::Device,
    size: [u32; 2],
    format: wgpu::TextureFormat,
) {
    if slot
        .as_ref()
        .is_some_and(|l| l.size == size && l.format == format)
    {
        return;
    }
    let view = |format| {
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("Kestrel's layer"),
            size: wgpu::Extent3d {
                width: size[0],
                height: size[1],
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        texture.create_view(&Default::default())
    };
    let views =
        [(); 2].map(|()| [format, wgpu::TextureFormat::Depth32Float].map(&view));
    *slot = Some(Layers {
        size,
        format,
        views,
    });
}
