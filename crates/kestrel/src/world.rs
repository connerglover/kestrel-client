//! The world in the way the library takes it: as the official game's sheet of pictures,
//! corners, blocks and light.
use crate::{Inside, Out, blocks, casts};
use kestrel_bridge::{Block, Things};
use kestrel_seam::{Answer, Eye, Lent, Mesh, Scene, Sheet, shared};
use wgpu::util::DeviceExt;

/// How many pictures lie side by side on the sheet.
const ACROSS: usize = 32;
/// As many lights as the library takes.
const LIGHTS: usize = 24;
/// Sections above each other.
const HIGH: i32 = 24;
/// Bytes of a corner as it comes, and as it goes on.
const CORNER: [usize; 2] = [24, 28];

#[derive(Default)]
pub struct Sheets {
    names: Vec<String>,
    /// Width and height in pictures.
    size: [usize; 2],
    numbers: Vec<u8>,
}

/// The game's corners of blocks without and with holes, or all of them in `clear`.
fn corners(from: &[u8], size: [usize; 2]) -> [Vec<u8>; 2] {
    let mut out = [
        Vec::with_capacity(from.len() * CORNER[1] / CORNER[0]),
        Vec::new(),
    ];
    for c in from.as_chunks::<{ CORNER[0] }>().0 {
        let short = |at: usize| u16::from_ne_bytes([c[at], c[at + 1]]);
        let layer = short(16);
        let to = &mut out[usize::from(layer >> 15 == 0)];
        let tile = usize::from(layer & 0x7fff);
        to.extend(&c[..12]);
        to.extend(&c[20..24]);
        for (i, tile) in [tile % ACROSS, tile / ACROSS].into_iter().enumerate() {
            let within = f32::from(short(12 + i * 2)) / 32768.;
            to.extend(((tile as f32 + within) / size[i] as f32).to_ne_bytes());
        }
        // The sky's light comes first here, and the lamps' there.
        for level in [c[19], c[18]] {
            to.extend(u16::from(level).to_ne_bytes());
        }
    }
    out
}

/// Blocks and light as the library reads them.
fn cells(out: &mut Out, numbers: &[u8], (kinds, light): (&[u32; 4096], &[u8; 4096])) {
    for kind in kinds {
        let id = numbers.get(*kind as usize).copied().unwrap_or(0);
        out.0.extend((u16::from(id) << 4).to_ne_bytes());
    }
    for shift in [0, 4] {
        out.0.extend(
            light
                .as_chunks::<2>()
                .0
                .iter()
                .map(|[a, b]| (a >> shift & 15) | (b >> shift & 15) << 4),
        );
    }
}

const SHADER: &str = "
struct Lens { both: array<vec4f, 2> }
@group(0) @binding(0) var world: texture_depth_2d;
@group(0) @binding(1) var hand: texture_depth_2d;
@group(0) @binding(2) var<uniform> lens: Lens;
struct Corner { @builtin(position) at: vec4f, @location(0) @interpolate(flat) which: u32 }
@vertex fn corner(@builtin(vertex_index) i: u32, @builtin(instance_index) which: u32) -> Corner {
  return Corner(vec4f(f32(i & 1u) * 4. - 1., f32(i >> 1u) * 4. - 1., 0., 1.), which);
}
@fragment fn measure(c: Corner) -> @location(0) f32 {
  let at = vec2i(c.at.xy);
  let depth = select(textureLoad(world, at, 0), textureLoad(hand, at, 0), c.which == 1u);
  let m = lens.both[c.which];
  return select(m.y / (depth + m.x), 100000., depth <= 0.);
}";

/// Turns the game's depth into blocks in front of the eye.
pub struct Ruler {
    pipe: wgpu::RenderPipeline,
    size: wgpu::Extent3d,
    to: [wgpu::TextureView; 2],
}
impl Ruler {
    fn new(device: &wgpu::Device, size: wgpu::Extent3d) -> Self {
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("ruler"),
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });
        let format = wgpu::TextureFormat::R32Float;
        let pipe = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("ruler"),
            layout: None,
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("corner"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("measure"),
                compilation_options: Default::default(),
                targets: &[Some(format.into())],
            }),
            multiview_mask: None,
            cache: None,
        });
        let to = [(); 2].map(|()| {
            let texture = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("distance"),
                size,
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
                texture_binding_view_dimension: None,
            });
            texture.create_view(&Default::default())
        });
        Self { pipe, size, to }
    }
    fn measure(&self, lent: &mut Lent<'_>, scene: &Scene<'_>) {
        let numbers = [scene.depth, scene.hand_depth].map(|[a, b]| [a, b, 0., 0.]);
        let bytes: Vec<u8> = numbers
            .iter()
            .flatten()
            .flat_map(|n: &f32| n.to_ne_bytes())
            .collect();
        let lens = lent
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("ruler"),
                contents: &bytes,
                usage: wgpu::BufferUsages::UNIFORM,
            });
        let entry = |binding, resource| wgpu::BindGroupEntry { binding, resource };
        let group = lent.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("ruler"),
            layout: &self.pipe.get_bind_group_layout(0),
            entries: &[
                entry(0, wgpu::BindingResource::TextureView(scene.things[1])),
                entry(1, wgpu::BindingResource::TextureView(scene.hand[1])),
                entry(2, lens.as_entire_binding()),
            ],
        });
        for (view, which) in self.to.iter().zip(0..) {
            let mut pass = lent.encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("ruler"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            pass.set_pipeline(&self.pipe);
            pass.set_bind_group(0, &group, &[]);
            pass.draw(0..3, which..which + 1);
        }
    }
}

/// How the player sees the world, in the order that the library's `Look` reads.
fn put_look(out: &mut Out, eye: &Eye, scene: &Scene<'_>, held: &str, items: bool) {
    let mut lens = [0.; 16];
    (lens[0], lens[5]) = (scene.lens[0], scene.lens[1]);
    lens.iter().chain(&scene.view).for_each(|n| {
        out.num(*n);
    });
    let whole = eye.at.map(f64::floor);
    whole.iter().for_each(|n| {
        out.int(*n as i32);
    });
    for (at, whole) in eye.at.iter().zip(whole) {
        out.num((at - whole) as f32);
    }
    out.num(eye.sun).int(eye.fluid).num(eye.rain).int(eye.place);
    out.num(eye.blind).num(eye.night_sight);
    let cracks = &eye.cracks[..eye.cracks.len().min(8)];
    out.int(cracks.len() as i32);
    for ([x, y, z], stage) in cracks {
        out.int(*x).int(*y).int(*z).int(*stage);
    }
    // The library draws the rain. What happened, torches in the hand and burning creatures
    // don't come yet.
    out.text(held).on(true);
    let lights = || eye.lights.iter().filter(|l| items || !l.item).take(LIGHTS);
    out.int(lights().count() as i32);
    for light in lights() {
        for n in light.at {
            out.int(n.floor() as i32);
        }
        for n in light.at {
            out.num((n - n.floor()) as f32);
        }
        out.num(light.reach);
        for n in light.color.into_iter().chain(light.toward) {
            out.num(n);
        }
    }
    out.num(eye.storm);
    let bolts = &eye.bolts[..eye.bolts.len().min(8)];
    out.int(bolts.len() as i32);
    for (at, age) in bolts {
        for n in at {
            out.int(n.floor() as i32);
        }
        for n in at {
            out.num((n - n.floor()) as f32);
        }
        // Every place has its own shape.
        let [x, y, z] = at.map(|n| n.floor() as i32);
        let seed = x.wrapping_mul(7919) ^ z.wrapping_mul(104_729) ^ y;
        out.num(*age).int(seed);
    }
    out.int(0).int(0).int(0);
}

impl Inside {
    /// Pass on changes to the blocks. They only matter once there are pictures.
    fn feed(&mut self, what: impl FnOnce(&mut Out)) {
        if self.world.numbers.is_empty() {
            return;
        }
        let Some(host) = &mut self.host else { return };
        let mut out = Out::default();
        what(&mut out);
        out.int(0);
        if let Err(problem) = host.feed(&mut Block::new(&mut out.0)) {
            log::warn!("Kestrel could not read the blocks. {problem}");
        }
    }

    pub(crate) fn world_sheet(&mut self, sheet: Sheet<'_>) {
        let Some(host) = &mut self.host else { return };
        let edge = sheet.edge as usize;
        let size = [ACROSS, sheet.names.len().div_ceil(ACROSS)];
        let (numbers, colors) = blocks::numbers(&sheet.kinds);
        let names = blocks::pictures(&sheet.names);
        let mut out = Out::default();
        for color in colors {
            out.int(color);
        }
        out.int((size[0] * edge) as i32)
            .int((size[1] * edge) as i32);
        out.int(names.len() as i32);
        let row = edge * 4;
        let mut pixels = vec![0; size[0] * size[1] * edge * row];
        for (i, name) in names.iter().enumerate() {
            let at = [i % ACROSS, i / ACROSS].map(|n| n * edge);
            out.text(name).int(at[0] as i32).int(at[1] as i32);
            out.int(edge as i32).int(edge as i32);
            let one = sheet.pixels.chunks_exact(row).skip(i * edge).take(edge);
            for (y, line) in one.enumerate() {
                let start = ((at[1] + y) * size[0] * edge + at[0]) * 4;
                pixels[start..start + row].copy_from_slice(line);
            }
        }
        match host.atlas(&mut Block::new(&mut out.0), &pixels) {
            Ok(_) => {
                self.world = Sheets {
                    names,
                    size,
                    numbers,
                }
            }
            Err(problem) => log::warn!("Kestrel could not read the blocks' pictures. {problem}"),
        }
    }

    pub(crate) fn world_moving(&mut self, layer: usize, edge: u32, pixels: &[u8]) {
        let Some(name) = self.world.names.get(layer).cloned() else {
            return;
        };
        self.feed(|out| {
            out.int(3).text(&name).int(edge as i32).int(edge as i32);
            for &[r, g, b, a] in pixels.as_chunks::<4>().0 {
                out.int(i32::from_be_bytes([a, r, g, b]));
            }
        });
    }

    pub(crate) fn world_mesh(&mut self, at: [i32; 3], mesh: Mesh<'_>) {
        if self.world.numbers.is_empty() {
            return;
        }
        let Some(host) = &mut self.host else { return };
        let size = self.world.size;
        let [whole, holes] = corners(mesh.solid, size);
        let [mut clear, more] = corners(mesh.clear, size);
        clear.extend(more);
        let mut used = 0;
        for (layer, data) in [(0, whole), (1, holes), (3, clear)] {
            if data.is_empty() {
                continue;
            }
            used |= 1 << layer;
            let mut out = Out::default();
            out.int(at[0]).int(at[1]).int(at[2]).int(layer);
            if let Err(problem) = host.mesh(&mut Block::new(&mut out.0), &data) {
                log::warn!("Kestrel could not read a section. {problem}");
            }
        }
        self.feed(|out| {
            out.int(5).int(at[0]).int(at[1]).int(at[2]).int(used);
            out.int(10).int(at[0]).int(at[1]).int(at[2]);
            out.int(mesh.sides as i32).int((mesh.sides >> 32) as i32);
        });
    }

    pub(crate) fn world_forget(&mut self, columns: Option<&[(i32, i32)]>) {
        self.feed(|out| match columns {
            None => {
                out.int(6);
            }
            Some(columns) => {
                for (x, z) in columns {
                    for y in 0..HIGH {
                        out.int(4).int(*x).int(y).int(*z);
                    }
                }
            }
        });
    }

    pub(crate) fn world_grid(&mut self, corner: [i32; 2]) {
        self.feed(|out| {
            out.int(7).int(corner[0]).int(corner[1]);
        });
    }

    pub(crate) fn world_cells(
        &mut self,
        at: [i32; 3],
        blocks: Result<(&[u32; 4096], &[u8; 4096]), u8>,
    ) {
        let numbers = std::mem::take(&mut self.world.numbers);
        let mut out = Out::default();
        out.int(if blocks.is_ok() { 1 } else { 2 });
        out.int(at[0]).int(at[1]).int(at[2]);
        match blocks {
            Ok(blocks) => cells(&mut out, &numbers, blocks),
            Err(sky) => {
                out.int(sky.into());
            }
        }
        self.world.numbers = numbers;
        self.feed(|to| to.0 = out.0);
    }

    pub(crate) fn world_draw(
        &mut self,
        mut lent: Lent<'_>,
        scene: &Scene<'_>,
        _: &mut Answer,
    ) -> Result<(), String> {
        if self.world.numbers.is_empty() {
            return Ok(());
        }
        let size = lent.picture.size();
        if self.ruler.as_ref().is_none_or(|r| r.size != size) {
            self.ruler = Some(Ruler::new(lent.device, size));
        }
        let Some(ruler) = &self.ruler else {
            return Ok(());
        };
        ruler.measure(&mut lent, scene);
        let pair = |color: &wgpu::TextureView, i: usize| [color.clone(), ruler.to[i].clone()];
        let mut things = Things {
            world: pair(scene.things[0], 0),
            hand: pair(scene.hand[0], 1),
            parts: None,
            casts: None,
        };
        let held = self.now.stuff.hand.name.trim_start_matches("minecraft:");
        let held = blocks::held(held, &self.world.names);
        let mut look = Out::default();
        look.int(size.width as i32).int(size.height as i32);
        let mut lens = [0; 256];
        let mut lens = Block::new(&mut lens);
        if let Some(host) = &mut self.host {
            host.lens(&mut lens)?;
            host.floor = self.eye.floor;
        }
        lens.rewind();
        // The last of twelve says whether torches in hands and on the ground shine, and the
        // next one how bright lightning is.
        let items = (0..12).map(|_| lens.num()).last() == Some(Ok(1.));
        shared::BOLTS.set(lens.num().is_ok_and(|n| n > 0.).into());
        put_look(&mut look, &self.eye, scene, &held, items);
        // It answers with a matrix.
        look.0.resize(look.0.len().max(256), 0);
        let mut hand = Out::default();
        hand.num(scene.hand_lens[0]).num(scene.hand_lens[1]);
        hand.num(0.).num(0.).num(0.).int(0);
        // It answers with how the sun sees the world and how wide a picture of that is.
        let mut wide = 0;
        let again = Lent {
            before: &mut *lent.before,
            encoder: &mut *lent.encoder,
            ..lent
        };
        self.draw(again, |host| {
            wide = host.keep(&mut Block::new(&mut look.0))?;
            Ok(())
        })?;
        shared::CASTS.set((wide > 0).into());
        if wide > 0 {
            let mut block = Block::new(&mut look.0);
            let mut sun = [0.; 16];
            for n in &mut sun {
                *n = block.num()?;
            }
            things.casts = Some(casts::draw(
                &mut self.casts,
                &mut lent,
                &scene.casters,
                sun,
                wide as u32,
            ));
        } else {
            self.casts = None;
        }
        self.draw(lent, |host| {
            host.share.things = Some(things);
            host.world(&mut Block::new(&mut hand.0))?;
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn corners_and_blocks_come_out_as_the_library_reads_them() {
        let mut c = Vec::new();
        for n in [1_f32, 2., 3.] {
            c.extend(n.to_ne_bytes());
        }
        // Half across and at the top of picture 33, which has no holes.
        for n in [16384_u16, 0, 33 | 1 << 15] {
            c.extend(n.to_ne_bytes());
        }
        c.extend([240, 16, 9, 8, 7, 255]);
        let [whole, holes] = corners(&c, [32, 2]);
        assert!(holes.is_empty());
        assert_eq!(whole.len(), CORNER[1]);
        assert_eq!(whole[..12], c[..12]);
        assert_eq!(whole[12..16], [9, 8, 7, 255]);
        let num = |at: usize| f32::from_ne_bytes(whole[at..at + 4].try_into().unwrap());
        assert_eq!([num(16), num(20)], [1.5 / 32., 0.5]);
        assert_eq!(
            whole[24..],
            [16_u16.to_ne_bytes(), 240_u16.to_ne_bytes()].concat()
        );

        let mut kinds = [0; 4096];
        kinds[1] = 2;
        let mut light = [0; 4096];
        light[1] = 0xf3;
        let mut out = Out::default();
        cells(&mut out, &[0, 0, 89], (&kinds, &light));
        assert_eq!(out.0.len(), 12288);
        assert_eq!(out.0[2..4], (89_u16 << 4).to_ne_bytes());
        assert_eq!([out.0[8192], out.0[8192 + 2048]], [0x30, 0xf0]);
    }

    #[test]
    fn the_shader_can_be_read() {
        wgpu::naga::front::wgsl::parse_str(SHADER).unwrap();
    }
}
