//! Kestrel inside a game that draws with wgpu itself. Both use one device, so nothing has to
//! be shared: the game lends its commands and its picture for a while, see [`Lent`]. Takes the
//! place of `share.rs`, with the same calls.
use crate::{
    card::{Which, which},
    world::Things,
};
use kestrel_render::{Clock, Part, clock::Times};
use wgpu as g;

pub const FORMAT: g::TextureFormat = g::TextureFormat::Rgba8Unorm;
pub const NAME: &str = "wgpu";
const NUMBERS: g::TextureFormat = g::TextureFormat::R32Float;

/// What the game hands over while Kestrel draws, and gets back with [`Share::back`].
pub struct Lent {
    /// The game's commands so far. Kestrel's go into it, or it is sent and a new one begins.
    pub encoder: g::CommandEncoder,
    /// What has to be sent before it.
    pub before: Vec<g::CommandBuffer>,
    /// The game's picture. It can be copied from.
    pub picture: g::Texture,
}
struct Pair {
    size: [u32; 2],
    /// The game's picture, in the format it has there.
    game: g::TextureView,
    done: g::TextureView,
    /// The HUD alone, which stays as it is until something on it changes.
    layer: Option<g::TextureView>,
    /// The blocks of the plain picture, how deep they are, and its water.
    flat: Option<[g::TextureView; 3]>,
}
/// Lays one of Kestrel's pictures over the game's.
struct Lay {
    format: g::TextureFormat,
    shape: g::BindGroupLayout,
    /// In place of what is there, and over it.
    pipes: [g::RenderPipeline; 2],
}
pub struct Share {
    pub device: g::Device,
    pub queue: g::Queue,
    pub card: Option<Which>,
    pub clock: Clock,
    /// How long the card took for a whole frame lately, in milliseconds.
    pub whole: f32,
    pub strong: bool,
    pair: Option<Pair>,
    lay: Option<Lay>,
    lent: Option<Lent>,
    /// What the game drew besides the world, and how deep everything is before water.
    pub things: Option<Things>,
    pub there: Option<g::TextureView>,
}

const SHADER: &str = "
@group(0) @binding(0) var picture: texture_2d<f32>;
@vertex fn corner(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f {
  return vec4f(f32(i & 1u) * 4. - 1., f32(i >> 1u) * 4. - 1., 0., 1.);
}
@fragment fn show(@builtin(position) at: vec4f) -> @location(0) vec4f {
  return textureLoad(picture, vec2i(at.xy), 0);
}";

impl Lay {
    fn new(device: &g::Device, format: g::TextureFormat) -> Self {
        let module = device.create_shader_module(g::ShaderModuleDescriptor {
            label: Some("lay"),
            source: g::ShaderSource::Wgsl(SHADER.into()),
        });
        let shape = device.create_bind_group_layout(&g::BindGroupLayoutDescriptor {
            label: Some("lay"),
            entries: &[g::BindGroupLayoutEntry {
                binding: 0,
                visibility: g::ShaderStages::FRAGMENT,
                ty: g::BindingType::Texture {
                    sample_type: g::TextureSampleType::Float { filterable: false },
                    view_dimension: g::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            }],
        });
        let layout = device.create_pipeline_layout(&g::PipelineLayoutDescriptor {
            label: Some("lay"),
            bind_group_layouts: &[Some(&shape)],
            immediate_size: 0,
        });
        let pipes = [None, Some(g::BlendState::PREMULTIPLIED_ALPHA_BLENDING)].map(|blend| {
            device.create_render_pipeline(&g::RenderPipelineDescriptor {
                label: Some("lay"),
                layout: Some(&layout),
                vertex: g::VertexState {
                    module: &module,
                    entry_point: Some("corner"),
                    compilation_options: Default::default(),
                    buffers: &[],
                },
                primitive: Default::default(),
                depth_stencil: None,
                multisample: Default::default(),
                fragment: Some(g::FragmentState {
                    module: &module,
                    entry_point: Some("show"),
                    compilation_options: Default::default(),
                    targets: &[Some(g::ColorTargetState {
                        format,
                        blend,
                        write_mask: g::ColorWrites::ALL,
                    })],
                }),
                multiview_mask: None,
                cache: None,
            })
        });
        Self {
            format,
            shape,
            pipes,
        }
    }
}

impl Share {
    /// On the game's own device.
    pub fn open(device: g::Device, queue: g::Queue) -> Self {
        let info = device.adapter_info();
        Self {
            card: which(&device).or(Some(Which {
                name: info.name,
                ..Which::default()
            })),
            clock: Clock::new(&device, &queue),
            whole: 0.,
            strong: info.device_type == g::DeviceType::DiscreteGpu,
            device,
            queue,
            pair: None,
            lay: None,
            lent: None,
            things: None,
            there: None,
        }
    }
    pub fn lend(&mut self, lent: Lent) {
        self.lent = Some(lent);
    }
    pub fn back(&mut self) -> Option<Lent> {
        self.lent.take()
    }
    /// The blocks of the plain picture and how deep they are.
    pub fn ground(&self) -> Option<[&g::TextureView; 2]> {
        let [color, depth, _] = self.pair.as_ref()?.flat.as_ref()?;
        Some([color, depth])
    }

    pub fn mark(&self, part: Part) -> Part {
        self.clock.turn(part)
    }
    pub fn draws_into(&self, _: Option<u32>) {}
    pub fn frame(&self, next: bool) -> (u64, Times) {
        self.clock.frame(next && self.clock.knows_card())
    }
    pub fn answers(&self) -> [Vec<(u64, Times)>; 2] {
        let own = self.clock.answers();
        // The game says how long the card took for all of a frame, and the rest of it is its own.
        let game = own.iter().map(|(frame, own)| {
            let mut times = Times::default();
            times[Part::Game as usize] = (self.whole - own.iter().sum::<f32>()).max(0.);
            (*frame, times)
        });
        [game.collect(), own]
    }

    fn picture(&self, size: [u32; 2], format: g::TextureFormat) -> g::TextureView {
        let texture = self.device.create_texture(&g::TextureDescriptor {
            label: Some("kestrel"),
            size: g::Extent3d {
                width: size[0],
                height: size[1],
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: g::TextureDimension::D2,
            format,
            usage: g::TextureUsages::TEXTURE_BINDING
                | g::TextureUsages::RENDER_ATTACHMENT
                | g::TextureUsages::COPY_SRC
                | g::TextureUsages::COPY_DST,
            texture_binding_view_dimension: None,
            view_formats: &[],
        });
        texture.create_view(&Default::default())
    }
    fn fit(&mut self, size: [u32; 2]) -> &mut Pair {
        let format = { self.lent.as_ref() }.map_or(FORMAT, |l| l.picture.format());
        let fits = |p: &Pair| p.size == size && p.game.texture().format() == format;
        if !self.pair.as_ref().is_some_and(fits) {
            // Another format alone leaves the rest as it is.
            let old = self.pair.take().filter(|p| p.size == size);
            let game = self.picture(size, format);
            self.pair = Some(match old {
                Some(old) => Pair { game, ..old },
                None => Pair {
                    size,
                    game,
                    done: self.picture(size, FORMAT),
                    layer: None,
                    flat: None,
                },
            });
        }
        self.pair.as_mut().expect("It was just made.")
    }
    /// Put `from` into the game's picture, or over what is in it.
    fn lay(&mut self, from: &g::TextureView, over: bool) {
        let Some(lent) = &mut self.lent else { return };
        let format = lent.picture.format();
        if self.lay.as_ref().is_none_or(|l| l.format != format) {
            self.lay = Some(Lay::new(&self.device, format));
        }
        let Some(lay) = &self.lay else { return };
        let group = self.device.create_bind_group(&g::BindGroupDescriptor {
            label: Some("lay"),
            layout: &lay.shape,
            entries: &[g::BindGroupEntry {
                binding: 0,
                resource: g::BindingResource::TextureView(from),
            }],
        });
        let view = lent.picture.create_view(&Default::default());
        let mut pass = lent.encoder.begin_render_pass(&g::RenderPassDescriptor {
            label: Some("Kestrel over the game"),
            color_attachments: &[Some(g::RenderPassColorAttachment {
                view: &view,
                depth_slice: None,
                resolve_target: None,
                ops: g::Operations {
                    load: g::LoadOp::Load,
                    store: g::StoreOp::Store,
                },
            })],
            ..Default::default()
        });
        pass.set_pipeline(&lay.pipes[usize::from(over)]);
        pass.set_bind_group(0, &group, &[]);
        pass.draw(0..3, 0..1);
    }

    /// Have everything the game recorded so far done before what Kestrel sends next.
    fn send(&mut self) {
        if let Some(lent) = &mut self.lent {
            let new = self.device.create_command_encoder(&Default::default());
            let old = std::mem::replace(&mut lent.encoder, new);
            let before = lent.before.drain(..);
            self.queue.submit(before.chain([old.finish()]));
        }
    }

    // The game's device draws these itself, so there is nothing to keep.
    pub fn keep(&mut self, size: [u32; 2], _: [f32; 2]) -> Result<(), String> {
        self.fit(size);
        Ok(())
    }
    pub fn enter_hand(&mut self, _: [u32; 2]) -> Result<(), String> {
        Ok(())
    }
    pub fn shimmer(&self, _: bool) {}
    pub fn leave_hand(&self) {}
    pub fn enter_sun(&mut self, _: u32) -> Result<(), String> {
        Ok(())
    }
    pub fn leave_sun(&mut self) -> Result<(), String> {
        Ok(())
    }

    /// Draw the world around `things`. What the game drew of them is sent first.
    pub fn around(
        &mut self,
        _: [f32; 2],
        draw: impl FnOnce(Things, &g::TextureView),
    ) -> Result<(), String> {
        let (Some(pair), Some(things)) = (&self.pair, self.things.take()) else {
            return Ok(());
        };
        let done = pair.done.clone();
        self.send();
        draw(things, &done);
        self.lay(&done, false);
        Ok(())
    }
    /// Draw the blocks of the plain picture, with the depth of each pixel. The game takes them
    /// from [`Self::ground`].
    pub fn blocks(
        &mut self,
        size: [u32; 2],
        draw: impl FnOnce([&g::TextureView; 2]),
    ) -> Result<(), String> {
        self.fit(size);
        if self.pair.as_ref().is_some_and(|p| p.flat.is_none()) {
            let flat = [FORMAT, NUMBERS, FORMAT].map(|f| self.picture(size, f));
            if let Some(pair) = &mut self.pair {
                pair.flat = Some(flat);
            }
        }
        if let Some(to) = self.ground() {
            draw(to);
        }
        Ok(())
    }
    pub fn water(
        &mut self,
        draw: impl FnOnce(&g::TextureView, &g::TextureView),
    ) -> Result<(), String> {
        let water = self.pair.as_ref().and_then(|p| p.flat.as_ref());
        let (Some(water), Some(there)) = (water.map(|f| f[2].clone()), self.there.take()) else {
            return Err("The water came before the blocks.".into());
        };
        self.send();
        draw(&there, &water);
        self.lay(&water, true);
        Ok(())
    }

    pub fn has_layer(&self, size: [u32; 2]) -> bool {
        let pair = self.pair.as_ref().filter(|p| p.size == size);
        pair.is_some_and(|p| p.layer.is_some())
    }
    /// Lay a picture that is clear where nothing is over what the game has drawn. Without
    /// `draw` that is the last one again.
    pub fn layer(
        &mut self,
        size: [u32; 2],
        draw: Option<impl FnOnce(&g::TextureView)>,
    ) -> Result<(), String> {
        self.fit(size);
        if draw.is_some() && !self.has_layer(size) {
            let made = self.picture(size, FORMAT);
            if let Some(pair) = &mut self.pair {
                pair.layer = Some(made);
            }
        }
        let Some(layer) = self.pair.as_ref().and_then(|p| p.layer.clone()) else {
            return Ok(());
        };
        if let Some(draw) = draw {
            // It doesn't need the game's picture, so it can be sent before that.
            draw(&layer);
        }
        self.lay(&layer, true);
        Ok(())
    }
    /// Draw over the game's current picture. `draw` gets a copy of it and the picture to
    /// fill, which replaces the game's.
    pub fn over(
        &mut self,
        size: [u32; 2],
        draw: impl FnOnce(&g::TextureView, &g::TextureView),
    ) -> Result<(), String> {
        self.fit(size);
        let Some(pair) = &self.pair else {
            return Ok(());
        };
        let (game, done) = (pair.game.clone(), pair.done.clone());
        if let Some(lent) = &mut self.lent {
            let (from, to) = (&lent.picture, game.texture());
            let copy = [from, to].map(g::Texture::as_image_copy);
            let [from, to] = copy;
            lent.encoder
                .copy_texture_to_texture(from, to, game.texture().size());
        }
        self.send();
        draw(&game, &done);
        self.lay(&done, false);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_shader_can_be_read() {
        wgpu::naga::front::wgsl::parse_str(super::SHADER).unwrap();
    }
}
