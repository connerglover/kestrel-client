//! Draws Minecraft's own picture of its blocks, without any light of Kestrel's.
//!
//! The game's meshes are used as they are, in a few large buffers, so a whole
//! layer is one run of draws without anything to change in between.
use crate::{
    block::Block,
    far::{self, Far},
    hide::Sections,
    share::FORMAT,
    world::{corners, count, seen},
};
use kestrel_render::{Clock, Drawn, Part as Work, camera::times};
use std::ops::Range;
use wgpu as g;

/// One corner of the game's block meshes: position, color, place on the sheet
/// and light.
// shortcut: 28 bytes as the game has them, pack them if memory traffic shows up.
pub const CORNER: u64 = 28;
pub const QUAD: u64 = CORNER * 4;
/// Quads in one buffer. A section of the world never has more.
pub const PAGE: u32 = 1 << 18;
const FRAME: u64 = 192;
/// How the card reads one draw: corners, copies, first corner, base and place.
pub const DRAW: u64 = 20;
/// Lets a list of draws say which place each one is at.
pub const LISTS: g::Features = g::Features::INDIRECT_FIRST_INSTANCE;

fn take(free: &mut Vec<Range<u32>>, size: u32) -> Option<u32> {
    let i = free.iter().position(|r| r.end - r.start >= size)?;
    let start = free[i].start;
    free[i].start += size;
    if free[i].is_empty() {
        free.remove(i);
    }
    Some(start)
}
fn give(free: &mut Vec<Range<u32>>, back: Range<u32>) {
    let i = free.partition_point(|r| r.start < back.start);
    free.insert(i, back);
    if i + 1 < free.len() && free[i].end == free[i + 1].start {
        free[i].end = free.remove(i + 1).end;
    }
    if i > 0 && free[i - 1].end == free[i].start {
        free[i - 1].end = free.remove(i).end;
    }
}
#[derive(Clone, Copy)]
pub struct Slot {
    pub page: usize,
    pub start: u32,
    pub quads: u32,
}

/// Where each mesh is in a few large buffers, and what the picture needs of them.
#[derive(Default)]
pub struct Meshes {
    /// The free parts of each buffer, in order.
    free: Vec<Vec<Range<u32>>>,
    sections: Sections<[Option<Slot>; 4]>,
    /// Sections in the picture, nearest first.
    order: Vec<[i32; 3]>,
    /// `order` or a mesh in it changed since the lists were made.
    stale: bool,
    /// For each layer, which draws come from which page.
    pub runs: [Vec<(usize, Range<u32>)>; 4],
    pub draws: Vec<[u32; 5]>,
}
impl Meshes {
    /// How many buffers there are.
    pub fn pages(&self) -> usize {
        self.free.len()
    }
    /// How many sections are in the picture.
    pub fn shown(&self) -> u32 {
        self.order.len() as u32
    }
    fn drop(&mut self, slot: Option<Slot>) {
        if let Some(s) = slot {
            give(&mut self.free[s.page], s.start..s.start + s.quads);
            self.stale = true;
        }
    }
    /// Forget every mesh.
    pub fn clear(&mut self) {
        self.sections.clear();
        self.order.clear();
        self.stale = true;
        // Far less may be needed from here on.
        self.free.truncate(1);
        for page in &mut self.free {
            *page = std::iter::once(0..PAGE).collect();
        }
    }
    /// Take in a list of changes. `picture` gets what changed on the block sheet:
    /// where, how large, which smaller copy and its colors.
    pub fn feed(
        &mut self,
        block: &mut Block,
        mut picture: impl FnMut([u32; 2], [u32; 2], u32, &[u8]),
    ) -> Result<(), String> {
        loop {
            let kind = block.int()?;
            match kind {
                0 => return Ok(()),
                4 | 5 => {
                    let at = [block.int()?, block.int()?, block.int()?];
                    let used = if kind == 5 { block.int()? } else { 0 };
                    let Some(mut slots) = self.sections.remove(&at) else {
                        continue;
                    };
                    for (i, slot) in slots.iter_mut().enumerate() {
                        if used >> i & 1 == 0 {
                            self.drop(slot.take());
                        }
                    }
                    if slots.iter().any(Option::is_some) {
                        self.sections.insert(at, slots);
                    }
                }
                6 => self.clear(),
                11 => {
                    let at = [count(block.int()?)?, count(block.int()?)?];
                    let size = [count(block.int()?)?, count(block.int()?)?];
                    for level in 0..count(block.int()?)? {
                        let [w, h] = size.map(|n| n >> level);
                        let length = w.saturating_mul(h).saturating_mul(4);
                        let argb = block.bytes(length as usize)?;
                        picture(at.map(|n| n >> level), [w, h], level, argb);
                    }
                }
                12 => {
                    self.order.clear();
                    for _ in 0..count(block.int()?)? {
                        let (x, z) = (block.int()?, block.int()?);
                        self.order.push([x >> 4, x & 15, z]);
                    }
                    self.stale = true;
                }
                other => return Err(format!("Unknown change {other}.")),
            }
        }
    }
    /// Find room for a mesh. It can be in a buffer that isn't there yet.
    pub fn put(&mut self, at: [i32; 3], layer: usize, quads: u32) -> Option<Slot> {
        let old = self.sections.get_mut(&at).and_then(|s| s[layer].take());
        self.drop(old);
        if quads == 0 || quads > PAGE {
            return None;
        }
        let mut found = (0..)
            .zip(&mut self.free)
            .find_map(|(i, p)| Some((i, take(p, quads)?)));
        if found.is_none() {
            self.free.push(std::iter::once(quads..PAGE).collect());
            found = Some((self.free.len() - 1, 0));
        }
        let (page, start) = found?;
        let slot = Slot { page, start, quads };
        self.sections.entry(at).or_default()[layer] = Some(slot);
        self.stale = true;
        Some(slot)
    }
    /// Find the meshes of what is in the picture. Answers whether that changed, with
    /// where each section is.
    pub fn list(&mut self) -> Option<Vec<u8>> {
        if !std::mem::take(&mut self.stale) {
            return None;
        }
        self.draws.clear();
        let found: Vec<_> = self.order.iter().map(|at| self.sections.get(at)).collect();
        let draw = |place: usize, slot: Slot| [slot.quads * 6, 1, 0, slot.start * 4, place as u32];
        for layer in 0..4 {
            let all = found.iter().enumerate();
            let all = all.filter_map(|(i, s)| Some((i, (*s)?[layer]?)));
            let runs = &mut self.runs[layer];
            runs.clear();
            if layer < 3 {
                // Nearest first saves work, within what one page holds.
                let mut pages = vec![Vec::new(); self.free.len()];
                all.for_each(|(i, slot)| pages[slot.page].push(draw(i, slot)));
                for (page, draws) in pages.iter().enumerate().filter(|p| !p.1.is_empty()) {
                    let from = self.draws.len() as u32;
                    self.draws.extend(draws);
                    runs.push((page, from..self.draws.len() as u32));
                }
                continue;
            }
            // Clear surfaces need the opposite, one after the other.
            for (i, slot) in all.collect::<Vec<_>>().into_iter().rev() {
                let from = self.draws.len() as u32;
                self.draws.push(draw(i, slot));
                match runs.last_mut() {
                    Some((page, run)) if *page == slot.page => run.end += 1,
                    _ => runs.push((slot.page, from..from + 1)),
                }
            }
        }
        let places = self.order.iter().flatten();
        Some(places.flat_map(|n| (n * 16).to_ne_bytes()).collect())
    }
    /// How many draws and quads some layers have.
    pub fn counts(&self, layers: Range<usize>) -> [u32; 2] {
        let runs = self.runs[layers].iter().flatten();
        runs.fold([0; 2], |all, (_, run)| {
            let draws = &self.draws[run.start as usize..run.end as usize];
            let quads: u32 = draws.iter().map(|d| d[0] / 6).sum();
            [all[0] + draws.len() as u32, all[1] + quads]
        })
    }
    /// The draws as the card reads them.
    pub fn bytes(&self) -> Vec<u8> {
        let all = self.draws.iter().flatten();
        all.flat_map(|n| n.to_ne_bytes()).collect()
    }
}

pub struct Plain {
    device: g::Device,
    queue: g::Queue,
    clock: Clock,
    sheet: g::Texture,
    light: g::Texture,
    lit: Vec<u8>,
    frame: g::Buffer,
    group: g::BindGroup,
    shape: g::BindGroupLayout,
    pipes: [g::RenderPipeline; 4],
    /// Ground and water beyond the game's own.
    beyond: [g::RenderPipeline; 2],
    pages: Vec<g::Buffer>,
    corners: g::Buffer,
    most: u32,
    meshes: Meshes,
    places: g::Buffer,
    /// The same for what lies beyond.
    beyonds: g::Buffer,
    list: Option<g::Buffer>,
    depth: Option<([u32; 2], g::TextureView)>,
    /// How many draws and quads.
    drawn: [u32; 2],
}

/// How the game sees its world in this frame.
pub struct Sight {
    pub projection: [[f32; 4]; 4],
    pub view: [[f32; 4]; 4],
    /// Where the view starts, as whole blocks and the rest.
    pub feet: [i32; 3],
    pub rest: [f32; 3],
    pub fog: [f32; 8],
}
fn matrix(block: &mut Block) -> Result<[[f32; 4]; 4], String> {
    let mut m = [[0.; 4]; 4];
    for n in m.as_flattened_mut() {
        *n = block.num()?;
    }
    Ok(m)
}
impl Sight {
    /// The game's lens without an end, as wgpu counts depth.
    fn endless(&self) -> [[f32; 4]; 4] {
        let mut m = self.projection;
        // `land` in `plain.wgsl` does the same.
        (m[2][2], m[3][2]) = (-1., -0.5);
        m
    }
    pub fn read(block: &mut Block) -> Result<Self, String> {
        let (projection, view) = (matrix(block)?, matrix(block)?);
        let feet = [block.int()?, block.int()?, block.int()?];
        let rest = [block.num()?, block.num()?, block.num()?];
        block.on()?;
        let mut fog = [0.; 8];
        for n in &mut fog {
            *n = block.num()?;
        }
        Ok(Self {
            projection,
            view,
            feet,
            rest,
            fog,
        })
    }
}

impl Plain {
    /// Reads the block sheet with all its smaller copies.
    pub fn open(
        device: &g::Device,
        queue: &g::Queue,
        block: &mut Block,
        pixels: &[u8],
        clock: Clock,
    ) -> Result<Self, String> {
        let [wide, tall, levels] = [
            count(block.int()?)?,
            count(block.int()?)?,
            count(block.int()?)?.clamp(1, 16),
        ];
        let size = |level: u32| [(wide >> level).max(1), (tall >> level).max(1)];
        let bytes: u64 = (0..levels)
            .map(|l| size(l).iter().map(|n| u64::from(*n)).product::<u64>() * 4)
            .sum();
        let largest = device.limits().max_texture_dimension_2d;
        if wide == 0 || tall == 0 || wide.max(tall) > largest || bytes != pixels.len() as u64 {
            return Err("The game's block pictures have an unexpected size.".into());
        }
        let picture = |label, [w, h]: [u32; 2], levels| {
            device.create_texture(&g::TextureDescriptor {
                label: Some(label),
                size: g::Extent3d {
                    width: w,
                    height: h,
                    depth_or_array_layers: 1,
                },
                mip_level_count: levels,
                sample_count: 1,
                dimension: g::TextureDimension::D2,
                format: g::TextureFormat::Rgba8Unorm,
                usage: g::TextureUsages::TEXTURE_BINDING | g::TextureUsages::COPY_DST,
                view_formats: &[],
            })
        };
        let sheet = picture("sheet", [wide, tall], levels);
        let light = picture("light", [16; 2], 1);
        let mut from = 0;
        for level in 0..levels {
            let [w, h] = size(level);
            let to = from + (w * h * 4) as usize;
            write(queue, &sheet, level, [0; 2], [w, h], &pixels[from..to]);
            from = to;
        }
        let frame = device.create_buffer(&g::BufferDescriptor {
            label: Some("frame"),
            size: FRAME,
            usage: g::BufferUsages::UNIFORM | g::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let pixel = device.create_sampler(&g::SamplerDescriptor {
            mipmap_filter: g::MipmapFilterMode::Linear,
            ..Default::default()
        });
        let smooth = device.create_sampler(&g::SamplerDescriptor {
            mag_filter: g::FilterMode::Linear,
            min_filter: g::FilterMode::Linear,
            ..Default::default()
        });
        let texture = |binding, filterable| g::BindGroupLayoutEntry {
            binding,
            visibility: g::ShaderStages::FRAGMENT,
            ty: g::BindingType::Texture {
                sample_type: g::TextureSampleType::Float { filterable },
                view_dimension: g::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        };
        let sampler = |binding| g::BindGroupLayoutEntry {
            binding,
            visibility: g::ShaderStages::FRAGMENT,
            ty: g::BindingType::Sampler(g::SamplerBindingType::Filtering),
            count: None,
        };
        let layout = device.create_bind_group_layout(&g::BindGroupLayoutDescriptor {
            label: Some("plain"),
            entries: &[
                g::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: g::ShaderStages::VERTEX_FRAGMENT,
                    ty: g::BindingType::Buffer {
                        ty: g::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                texture(1, true),
                texture(2, true),
                sampler(3),
                sampler(4),
            ],
        });
        let shape = device.create_bind_group_layout(&g::BindGroupLayoutDescriptor {
            label: Some("there"),
            entries: &[texture(0, false)],
        });
        let views = [&sheet, &light].map(|t| t.create_view(&Default::default()));
        let group = device.create_bind_group(&g::BindGroupDescriptor {
            label: Some("plain"),
            layout: &layout,
            entries: &[
                g::BindGroupEntry {
                    binding: 0,
                    resource: frame.as_entire_binding(),
                },
                g::BindGroupEntry {
                    binding: 1,
                    resource: g::BindingResource::TextureView(&views[0]),
                },
                g::BindGroupEntry {
                    binding: 2,
                    resource: g::BindingResource::TextureView(&views[1]),
                },
                g::BindGroupEntry {
                    binding: 3,
                    resource: g::BindingResource::Sampler(&pixel),
                },
                g::BindGroupEntry {
                    binding: 4,
                    resource: g::BindingResource::Sampler(&smooth),
                },
            ],
        });
        let module = device.create_shader_module(g::include_wgsl!("plain.wgsl"));
        let pipes = ["whole", "holes", "sharp", "glass"]
            .map(|name| pipe(device, &module, [&layout, &shape], name));
        let most = Far::QUADS;
        Ok(Self {
            corners: corners(device, most),
            most,
            device: device.clone(),
            queue: queue.clone(),
            clock,
            sheet,
            light,
            lit: Vec::new(),
            frame,
            group,
            beyond: ["land", "lake"].map(|name| pipe(device, &module, [&layout, &shape], name)),
            shape,
            pipes,
            pages: Vec::new(),
            meshes: Meshes::default(),
            beyonds: buffer(device, "far places", 1024 * 12, g::BufferUsages::VERTEX),
            places: buffer(device, "places", 1024 * 12, g::BufferUsages::VERTEX),
            list: None,
            depth: None,
            drawn: [0; 2],
        })
    }

    /// Take in a list of changes to the world.
    pub fn feed(&mut self, block: &mut Block) -> Result<(), String> {
        let (queue, sheet) = (&self.queue, &self.sheet);
        self.meshes.feed(block, |to, [w, h], level, argb| {
            let whole = sheet.size();
            let fits = level < sheet.mip_level_count()
                && to[0].saturating_add(w) <= whole.width >> level
                && to[1].saturating_add(h) <= whole.height >> level;
            if fits && w > 0 && h > 0 {
                write(queue, sheet, level, to, [w, h], &rgba(argb));
            }
        })?;
        self.pages.truncate(self.meshes.pages());
        Ok(())
    }

    pub fn mesh(&mut self, at: [i32; 3], layer: usize, data: &[u8]) {
        let quads = (data.len() as u64 / QUAD) as u32;
        let Some(slot) = self.meshes.put(at, layer, quads) else {
            return;
        };
        if quads > self.most {
            self.most = quads.next_power_of_two();
            self.corners = corners(&self.device, self.most);
        }
        if slot.page == self.pages.len() {
            self.pages
                .push(self.device.create_buffer(&g::BufferDescriptor {
                    label: Some("page"),
                    size: u64::from(PAGE) * QUAD,
                    usage: g::BufferUsages::VERTEX | g::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                }));
        }
        // Frames that still use the old mesh were sent before this is written.
        let bytes = &data[..(u64::from(quads) * QUAD) as usize];
        self.queue
            .write_buffer(&self.pages[slot.page], u64::from(slot.start) * QUAD, bytes);
    }

    /// The game's light for each pair of levels, as it is right now.
    pub fn light(&mut self, argb: &[u8]) {
        if self.lit != argb && argb.len() == 1024 {
            self.lit = argb.into();
            write(&self.queue, &self.light, 0, [0; 2], [16; 2], &rgba(argb));
        }
    }

    /// Everything but water and the like, with how deep in the picture it is.
    /// `far` lies behind all of it.
    pub fn draw(&mut self, sight: &Sight, size: [u32; 2], to: [&g::TextureView; 2], far: &mut Far) {
        far.drawn(self.meshes.sections.keys());
        far.prepare(sight.feet, None);
        let mut fog = sight.fog;
        // The game's fog hides where its terrain ends. That is farther away now.
        // Fog that is nearer has another reason, such as blindness.
        const EVEN: f32 = 1.;
        if fog[3] == EVEN && fog[5] > 30. && fog[5] < far.reach() {
            (fog[4], fog[5]) = (fog[4].max(far.reach() * 0.4), far.reach());
        }
        self.look(&Sight { fog, ..*sight });
        if self.depth.as_ref().is_none_or(|d| d.0 != size) {
            let texture = self.device.create_texture(&g::TextureDescriptor {
                label: Some("depth"),
                size: g::Extent3d {
                    width: size[0],
                    height: size[1],
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: g::TextureDimension::D2,
                format: DEPTH,
                usage: g::TextureUsages::RENDER_ATTACHMENT,
                view_formats: &[],
            });
            self.depth = Some((size, texture.create_view(&Default::default())));
        }
        let mut encoder = self.device.create_command_encoder(&Default::default());
        self.clock.mark(&mut encoder, Work::Terrain);
        self.drawn = [0; 2];
        {
            let clear = |view, color| {
                Some(g::RenderPassColorAttachment {
                    view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: g::Operations {
                        load: g::LoadOp::Clear(color),
                        store: g::StoreOp::Store,
                    },
                })
            };
            let keep = |view| {
                Some(g::RenderPassColorAttachment {
                    view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: g::Operations {
                        load: g::LoadOp::Load,
                        store: g::StoreOp::Store,
                    },
                })
            };
            let depth = self.depth.as_ref().map(|(_, view)| view);
            let depth = || {
                depth.map(|view| g::RenderPassDepthStencilAttachment {
                    view,
                    depth_ops: Some(g::Operations {
                        load: g::LoadOp::Clear(1.),
                        store: g::StoreOp::Discard,
                    }),
                    stencil_ops: None,
                })
            };
            let shown = far.shown(|low, high| {
                let near = |at: [i32; 3]| {
                    [0, 1, 2].map(|i| (at[i] - sight.feet[i]) as f32 - sight.rest[i])
                };
                seen(&times(sight.endless(), sight.view), near(low), near(high))
            });
            let empty = shown.is_empty();
            if !empty {
                let mut pass = encoder.begin_render_pass(&g::RenderPassDescriptor {
                    label: Some("far"),
                    color_attachments: &[
                        clear(to[0], g::Color::TRANSPARENT),
                        clear(to[1], g::Color::WHITE),
                    ],
                    depth_stencil_attachment: depth(),
                    ..Default::default()
                });
                let places: Vec<u8> = shown
                    .iter()
                    .flat_map(|s| s.at)
                    .flat_map(i32::to_ne_bytes)
                    .collect();
                fill(&self.device, &self.queue, &mut self.beyonds, &places);
                pass.set_bind_group(0, &self.group, &[]);
                pass.set_index_buffer(self.corners.slice(..), g::IndexFormat::Uint32);
                pass.set_vertex_buffer(1, self.beyonds.slice(..));
                for (i, pipe) in self.beyond.iter().enumerate() {
                    pass.set_pipeline(pipe);
                    for (place, one) in (0..).zip(&shown) {
                        let Some(mesh) = [one.land, one.water][i] else {
                            continue;
                        };
                        pass.set_vertex_buffer(0, mesh.buffer.slice(..));
                        pass.draw_indexed(0..mesh.quads * 6, 0, place..place + 1);
                        self.drawn = [self.drawn[0] + 1, self.drawn[1] + mesh.quads];
                    }
                }
            }
            let mut pass = encoder.begin_render_pass(&g::RenderPassDescriptor {
                label: Some("blocks"),
                color_attachments: &if empty {
                    [
                        clear(to[0], g::Color::TRANSPARENT),
                        clear(to[1], g::Color::WHITE),
                    ]
                } else {
                    [keep(to[0]), keep(to[1])]
                },
                depth_stencil_attachment: depth(),
                ..Default::default()
            });
            let own = self.run(&mut pass, 0..3);
            self.drawn = [0, 1].map(|i| self.drawn[i] + own[i]);
        }
        self.queue.submit([encoder.finish()]);
    }
    /// Sections in the picture, and how much was drawn, in the last frame.
    pub fn counts(&self) -> ([u32; 2], Drawn) {
        let [draws, quads] = self.drawn;
        let triangles = quads * 2;
        ([self.meshes.shown(), 0], Drawn { draws, triangles })
    }
    /// Whether there is anything for `glass`.
    pub fn clear(&self) -> bool {
        !self.meshes.runs[3].is_empty()
    }
    /// Water and the like, in front of what is `there` by now. It goes over that
    /// with its own opacity.
    pub fn glass(&mut self, there: &g::TextureView, to: &g::TextureView) {
        let group = self.device.create_bind_group(&g::BindGroupDescriptor {
            label: Some("there"),
            layout: &self.shape,
            entries: &[g::BindGroupEntry {
                binding: 0,
                resource: g::BindingResource::TextureView(there),
            }],
        });
        let mut encoder = self.device.create_command_encoder(&Default::default());
        self.clock.mark(&mut encoder, Work::Terrain);
        {
            let mut pass = encoder.begin_render_pass(&g::RenderPassDescriptor {
                label: Some("water"),
                color_attachments: &[Some(g::RenderPassColorAttachment {
                    view: to,
                    depth_slice: None,
                    resolve_target: None,
                    ops: g::Operations {
                        load: g::LoadOp::Clear(g::Color::TRANSPARENT),
                        store: g::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            pass.set_bind_group(1, &group, &[]);
            let more = self.run(&mut pass, 3..4);
            self.drawn = [0, 1].map(|i| self.drawn[i] + more[i]);
        }
        self.queue.submit([encoder.finish()]);
    }

    /// Draw some layers of everything in the picture. Answers how much that was.
    fn run(&self, pass: &mut g::RenderPass<'_>, layers: Range<usize>) -> [u32; 2] {
        let drawn = self.meshes.counts(layers.clone());
        pass.set_bind_group(0, &self.group, &[]);
        pass.set_index_buffer(self.corners.slice(..), g::IndexFormat::Uint32);
        pass.set_vertex_buffer(1, self.places.slice(..));
        for layer in layers {
            pass.set_pipeline(&self.pipes[layer]);
            for (page, run) in &self.meshes.runs[layer] {
                pass.set_vertex_buffer(0, self.pages[*page].slice(..));
                let draws = &self.meshes.draws[run.start as usize..run.end as usize];
                if let Some(list) = &self.list {
                    let from = u64::from(run.start) * DRAW;
                    pass.multi_draw_indexed_indirect(list, from, draws.len() as u32);
                } else {
                    for [corners, _, _, base, place] in draws {
                        pass.draw_indexed(0..*corners, *base as i32, *place..place + 1);
                    }
                }
            }
        }
        drawn
    }

    /// Pass on what is in the picture.
    fn list(&mut self) {
        let Some(places) = self.meshes.list() else {
            return;
        };
        fill(&self.device, &self.queue, &mut self.places, &places);
        if self.device.features().contains(LISTS) {
            let usage = g::BufferUsages::INDIRECT;
            let list = self
                .list
                .get_or_insert_with(|| buffer(&self.device, "draws", DRAW, usage));
            fill(&self.device, &self.queue, list, &self.meshes.bytes());
        }
    }

    /// Tell the card about this frame.
    fn look(&mut self, sight: &Sight) {
        self.list();
        let numbers = sight.view.as_flattened().iter();
        let numbers = numbers.chain(sight.projection.as_flattened());
        let numbers = numbers.chain(&sight.fog).chain(&sight.rest).chain(&[0.]);
        let mut bytes: Vec<u8> = numbers.flat_map(|n| n.to_ne_bytes()).collect();
        bytes.extend(sight.feet.iter().chain(&[0]).flat_map(|n| n.to_ne_bytes()));
        self.queue.write_buffer(&self.frame, 0, &bytes);
    }
}

const DEPTH: g::TextureFormat = g::TextureFormat::Depth32Float;

fn buffer(device: &g::Device, label: &str, size: u64, usage: g::BufferUsages) -> g::Buffer {
    device.create_buffer(&g::BufferDescriptor {
        label: Some(label),
        size,
        usage: usage | g::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}
/// Replace what a buffer holds, with a larger one if it has to be.
fn fill(device: &g::Device, queue: &g::Queue, to: &mut g::Buffer, bytes: &[u8]) {
    if bytes.len() as u64 > to.size() {
        let size = bytes.len().next_multiple_of(1 << 16) as u64 * 2;
        let usage = to.usage() - g::BufferUsages::COPY_DST;
        *to = buffer(device, "list", size, usage);
    }
    queue.write_buffer(to, 0, bytes);
}
/// The game's order of colors in a picture is blue, green, red and alpha.
fn rgba(argb: &[u8]) -> Vec<u8> {
    let mut out = argb.to_vec();
    out.as_chunks_mut::<4>()
        .0
        .iter_mut()
        .for_each(|p| p.swap(0, 2));
    out
}
fn write(
    queue: &g::Queue,
    to: &g::Texture,
    level: u32,
    [x, y]: [u32; 2],
    [w, h]: [u32; 2],
    bytes: &[u8],
) {
    queue.write_texture(
        g::TexelCopyTextureInfo {
            texture: to,
            mip_level: level,
            origin: g::Origin3d { x, y, z: 0 },
            aspect: g::TextureAspect::All,
        },
        bytes,
        g::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(w * 4),
            rows_per_image: Some(h),
        },
        g::Extent3d {
            width: w,
            height: h,
            depth_or_array_layers: 1,
        },
    );
}
fn pipe(
    device: &g::Device,
    module: &g::ShaderModule,
    [frame, there]: [&g::BindGroupLayout; 2],
    name: &str,
) -> g::RenderPipeline {
    let clear = name == "glass";
    let far = ["land", "lake"].contains(&name);
    let both = [Some(frame), Some(there)];
    let layout = device.create_pipeline_layout(&g::PipelineLayoutDescriptor {
        label: Some(name),
        bind_group_layouts: &both[..if clear { 2 } else { 1 }],
        ..Default::default()
    });
    let color = |format, blend| {
        Some(g::ColorTargetState {
            format,
            blend,
            write_mask: g::ColorWrites::ALL,
        })
    };
    let solid = [color(FORMAT, None), color(g::TextureFormat::R32Float, None)];
    let over = [color(
        FORMAT,
        Some(g::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
    )];
    // Goes over the ground, which has the same depth for the game.
    let lake = [
        over[0].clone(),
        Some(g::ColorTargetState {
            format: g::TextureFormat::R32Float,
            blend: None,
            write_mask: g::ColorWrites::ALL,
        }),
    ];
    let corner =
        g::vertex_attr_array![0 => Float32x3, 1 => Unorm8x4, 2 => Float32x2, 3 => Uint16x2];
    let land = g::vertex_attr_array![0 => Sint16x4, 1 => Unorm8x4];
    let section = g::vertex_attr_array![4 => Sint32x3];
    device.create_render_pipeline(&g::RenderPipelineDescriptor {
        label: Some(name),
        layout: Some(&layout),
        vertex: g::VertexState {
            module,
            entry_point: Some(if far { "beyond" } else { "corner" }),
            compilation_options: Default::default(),
            buffers: &[
                Some(g::VertexBufferLayout {
                    array_stride: if far { far::CORNER } else { CORNER },
                    step_mode: g::VertexStepMode::Vertex,
                    attributes: if far { &land } else { &corner },
                }),
                Some(g::VertexBufferLayout {
                    array_stride: 12,
                    step_mode: g::VertexStepMode::Instance,
                    attributes: &section,
                }),
            ],
        },
        primitive: g::PrimitiveState {
            cull_mode: Some(g::Face::Back),
            ..Default::default()
        },
        depth_stencil: (!clear).then(|| g::DepthStencilState {
            format: DEPTH,
            depth_write_enabled: Some(true),
            depth_compare: Some(g::CompareFunction::LessEqual),
            stencil: Default::default(),
            bias: Default::default(),
        }),
        multisample: Default::default(),
        fragment: Some(g::FragmentState {
            module,
            entry_point: Some(name),
            compilation_options: Default::default(),
            targets: match name {
                "glass" => &over,
                "lake" => &lake,
                _ => &solid,
            },
        }),
        multiview_mask: None,
        cache: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn room_is_used_again() {
        let mut free: Vec<_> = std::iter::once(0..100).collect();
        let [a, b, c] = [30, 30, 40].map(|n| take(&mut free, n));
        assert_eq!([a, b, c], [Some(0), Some(30), Some(60)]);
        assert!(free.is_empty() && take(&mut free, 1).is_none());
        give(&mut free, 60..100);
        give(&mut free, 0..30);
        assert_eq!(free, [0..30, 60..100]);
        assert_eq!(take(&mut free, 35), Some(60));
        give(&mut free, 60..95);
        give(&mut free, 30..60);
        assert_eq!(free.len(), 1, "Neighbors become one again");
        assert_eq!(free[0], 0..100);
    }
}
