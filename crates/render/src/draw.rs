use crate::{
    Clock, Part,
    camera::{self, Camera, Lens, Matrix, invert, moved, times, unit},
    flow::{Flow, Stages, Wanted},
    pack::{After, Pack, Step, value},
    particles::{Birth, Ground, Particles, Piece, Taste, Wick, clouds},
    rays::Rays,
    storm,
};
use kestrel_scene::shader::settings::Values;
use std::cell::{Cell as Slot, RefCell};
use std::collections::BTreeMap;
use wgpu::{self as g, util::DeviceExt};

/// Usual size of the loaded world in blocks. Positions start at a corner of it.
pub const WORLD: [u32; 3] = [96, 256, 96];
const DEPTH: g::TextureFormat = g::TextureFormat::Depth32Float;
const LIGHT: g::TextureFormat = g::TextureFormat::Rgba16Float;
const COLOR: g::TextureFormat = g::TextureFormat::Rgba8UnormSrgb;
const PLAIN: g::TextureFormat = g::TextureFormat::Rgba8Unorm;
/// Directions, a little finer than colors.
const FINE: g::TextureFormat = g::TextureFormat::Rgb10a2Unorm;

/// One block: its number, and sky and lamp light from 0 to 15.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Cell {
    pub id: u8,
    pub sky: u8,
    pub lamp: u8,
}
/// Images that meshes refer to by number.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tiles {
    Blocks,
    Models,
    Fluids,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Surface {
    Block,
    Model,
    /// Lights itself, such as a spider's eyes.
    Glowing,
    Lava,
    Water,
    /// Colored glass, ice and other blocks that light passes through.
    Ice,
    /// A block that lets light through its holes and its frame alike.
    Glass,
    Fire,
    /// A box for each block of fire, for looks that fill it with flames. Its
    /// color is its lowest corner, and its place on the tile what it burns on.
    Flames,
    /// Terrain far away, in flat colors.
    Far,
}
/// Something small that lights up what is around it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Light {
    /// From the loaded corner of the world.
    pub at: [f32; 3],
    /// How many blocks it reaches.
    pub reach: f32,
    pub color: [f32; 3],
    /// Where it points, or nothing if it shines all around.
    pub toward: [f32; 3],
}
/// Lightning that strikes.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Bolt {
    /// What it hits, from the loaded corner of the world.
    pub at: [f32; 3],
    /// Seconds since it struck.
    pub age: f32,
    /// Gives each its own shape.
    pub seed: u32,
}
/// Most lights at a time. `common.wgsl` has room for as many.
pub const LIGHTS: usize = 24;
/// Triangles. Water and lava use a fluid vertex of 32 bytes: position, texture
/// position, tile, color as four bytes, light level. The higher bytes of the
/// last can hold the height of the surface there and its flow, see
/// `fluids.wgsl`. Everything else uses 40 bytes: position, texture position,
/// tile, color, and light or hurt tint.
#[derive(Clone, Copy)]
pub struct Mesh<'a> {
    pub surface: Surface,
    pub vertices: &'a g::Buffer,
    /// Its first corner in there.
    pub base: u32,
    pub indices: Option<&'a g::Buffer>,
    pub count: u32,
    pub offset: [f32; 3],
}
#[derive(Clone, Copy, Debug)]
pub struct Fluid {
    pub color: [f32; 3],
    pub density: f32,
}
/// Everything the picture depends on.
pub struct Scene<'a> {
    pub eye: Eye,
    /// Direction toward the sun. The moon is on the other side.
    pub sun: [f32; 3],
    /// Fluid that the eye is in.
    pub fluid: Option<Fluid>,
    /// World position of the loaded part's corner.
    pub origin: [i32; 2],
    pub seconds: f64,
    pub meshes: &'a [Mesh<'a>],
    /// The held item, relative to the eye.
    pub hand: Option<Mesh<'a>>,
    pub solid: &'a dyn Fn([f32; 3]) -> bool,
}
use crate::camera::Eye;

/// Where the player is. Only the Overworld has a sun.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Place {
    #[default]
    Overworld,
    Nether,
    End,
}
/// What another game that shares the drawing adds to a scene. Pictures are the
/// size of its window: color times alpha, and distance in blocks.
#[derive(Clone, Debug, Default)]
pub struct Given {
    /// The game's own camera, instead of one made from `Scene::eye`.
    pub camera: Option<Camera>,
    /// Creatures and other things it drew itself.
    pub things: Option<[g::TextureView; 2]>,
    /// The hand, and how much its lens magnifies width and height.
    pub hand: Option<([g::TextureView; 2], [f32; 2])>,
    /// Which way each pixel of the hand faces and where on the sheet it is, as
    /// `held_part` in `game.wgsl` reads it, and its color without light.
    pub parts: Option<[g::TextureView; 2]>,
    /// Depth of its things as [`Renderer::sun_view`] sees them.
    pub casts: Option<g::TextureView>,
    pub place: Place,
    /// How far there is terrain to see, in blocks, if that is farther than usual.
    pub reach: f32,
    /// How hard it rains, from 0 to 1. Rain covers the sun and grays the sky.
    pub rain: f32,
    /// How much of a thunderstorm it is, from 0 to 1.
    pub storm: f32,
    pub bolts: Vec<Bolt>,
    /// Whether the renderer should draw the falling drops.
    pub drops: bool,
    /// Up to [`LIGHTS`] of them, nearest first.
    pub lights: Vec<Light>,
    /// Strength of night vision, from 0 to 1.
    pub night_sight: f32,
    /// How many blocks a blinded player can see, or 0.
    pub blind: f32,
    /// Blocks being broken and the tile that shows their cracks. Up to eight.
    pub cracks: Vec<([i32; 3], u32)>,
    /// What the held item is made of, from [`crate::matter::held`].
    pub held: Option<[[f32; 4]; 2]>,
    /// Shapes for cards that trace rays themselves.
    pub rays: Option<Rays>,
}
/// The sun or moon, and how its shadows are drawn.
struct Sunlight {
    toward: [f32; 3],
    power: f32,
    tint: [f32; 3],
    range: f32,
    /// Size of the shadow map, or 1 without shadows.
    texels: u32,
    matrix: Matrix,
}

/// Where a game can add its own small extras, such as a block outline.
pub struct Extras {
    pub color: g::TextureView,
    pub depth: g::TextureView,
    pub size: [u32; 2],
    pub to_clip: Matrix,
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Frame {
    to_clip: Matrix,
    to_world: Matrix,
    still: Matrix,
    before: Matrix,
    to_sun: Matrix,
    hand: Matrix,
    eye: [f32; 4],
    sun: [f32; 4],
    lamp: [f32; 4],
    lamp_color: [f32; 4],
    fluid: [f32; 4],
    size: [f32; 4],
    info: [f32; 4],
    origin: [f32; 4],
    side: [f32; 4],
    up: [f32; 4],
    leafy: [[u32; 4]; 8],
    mood: [f32; 4],
    cracks: [[i32; 4]; 8],
    held: [[f32; 4]; 2],
    more: [f32; 4],
    lights: [[[f32; 4]; 3]; LIGHTS],
    flash: [f32; 4],
    burns: [f32; 4],
    torch: [[f32; 4]; 2],
}

/// How much Sparrow drew in a frame, shadows included.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Drawn {
    pub draws: u32,
    pub triangles: u32,
}

struct Screen {
    size: [u32; 2],
    color: g::TextureView,
    normal: g::TextureView,
    level: g::TextureView,
    matter: g::TextureView,
    depth: g::TextureView,
    hand_depth: g::TextureView,
    /// Depth of the world with the nearest glass in it.
    clear_depth: g::TextureView,
    /// Depth of the last frame, with the nearest glass in it.
    old_depth: g::TextureView,
    lit: g::Texture,
    lit_view: g::TextureView,
    behind: g::Texture,
    behind_view: g::TextureView,
    /// How much smoke hides.
    veil: g::TextureView,
    history: [g::Texture; 2],
    history_view: [g::TextureView; 2],
    bounce: [g::TextureView; 2],
    guide: [g::TextureView; 2],
    smooth: [g::TextureView; 2],
    air: g::TextureView,
    bloom: Vec<g::TextureView>,
    picture: g::TextureView,
    /// Reflections of this frame and the last, then calmed down. Made when
    /// first needed, since many looks do without.
    mirror: Option<[g::TextureView; 3]>,
    /// Results of the pack's own passes, for this frame and the last.
    own: Vec<[g::TextureView; 2]>,
    /// Where a pass draws that takes the place of the finished picture.
    spare: Option<g::TextureView>,
}

/// One compiled pass, and which of the pack's own pictures it reads.
struct Stage {
    pipeline: g::RenderPipeline,
    uses: Vec<usize>,
}

/// The pack's compiled passes.
struct Passes {
    things: Stage,
    thin: Stage,
    hold: Stage,
    hold_thin: Stage,
    palm: Option<Stage>,
    others: Stage,
    block: Stage,
    land: Stage,
    model: Stage,
    glowing: Stage,
    lava: Stage,
    shadow: Stage,
    bounce: Stage,
    smooth: [Stage; 3],
    air: Stage,
    light: Stage,
    water: Stage,
    ice: Stage,
    /// Older packs do without these.
    glass: Option<[Stage; 4]>,
    stain: Option<Stage>,
    alone: Stage,
    fire: Stage,
    blaze: Stage,
    strike: Stage,
    puff: Stage,
    sharp: Stage,
    /// What smoke hides, and see-through things drawn before that smoke.
    veil: Option<[Stage; 2]>,
    /// The flame of a torch in the hand.
    carried: Option<Stage>,
    flow: Stages,
    hand: Stage,
    settle: Stage,
    meter: Stage,
    shrink: Stage,
    spread: Stage,
    finish: Stage,
    show: Stage,
    mirror: Stage,
    polish: Stage,
    own: Vec<Stage>,
}

pub struct Renderer {
    device: g::Device,
    queue: g::Queue,
    output: g::TextureFormat,
    pack: Pack,
    passes: Passes,
    values: Values,
    /// The settings that this file reads, worked out once per change.
    known: BTreeMap<&'static str, f32>,
    layout: g::BindGroupLayout,
    settings: g::Buffer,
    frame: g::Buffer,
    blocks: g::Buffer,
    colors: Vec<([f32; 3], bool)>,
    leafy: [[u32; 4]; 8],
    tiles: [g::TextureView; 3],
    /// Bumps and materials of the block tiles, if the host has any.
    maps: Option<[g::TextureView; 2]>,
    no_maps: g::TextureView,
    /// The pack's own pictures.
    pictures: Vec<g::TextureView>,
    /// Whether the card may trace rays, whether the passes do, and an empty
    /// world for when the host has no shapes.
    rays: Option<Rays>,
    hard: bool,
    /// Shadows of creatures alone, for when rays find the others.
    cast_map: Option<g::TextureView>,
    /// Color and depth of the glass that the sun shines through.
    stain_map: Option<g::TextureView>,
    /// A picture that leaves light as it is.
    no_stain: g::TextureView,
    cells: g::Texture,
    levels: g::Texture,
    samplers: [g::Sampler; 3],
    sun_map: g::TextureView,
    sun_size: u32,
    no_sun: g::TextureView,
    exposure: [g::TextureView; 2],
    /// Light on the hand from each side and from the sun, now and before.
    palm: [g::TextureView; 2],
    /// Which tile is where on the game's sheet, see `game.wgsl`.
    sheet: g::TextureView,
    screen: Option<Screen>,
    world: [u32; 3],
    given: Given,
    /// Rain and thunder as the sky shows them. Clouds need longer to form than
    /// the game takes to change its weather.
    weather: Option<[f32; 2]>,
    /// How far the clouds have drifted, in seconds of calm wind.
    drift: f32,
    /// The height that the world starts at. Everything here counts from there.
    floor: f32,
    /// How high the player burns.
    burns: f32,
    /// Color of flames, or nothing for the usual one.
    fire: [f32; 3],
    torch: Option<[[f32; 3]; 2]>,
    particles: Particles,
    ground: RefCell<Ground>,
    /// The shape of smoke, made when the first puff needs it.
    heaps: Option<g::TextureView>,
    flow: Flow,
    /// An empty picture, for when there is no hand.
    nothing: g::TextureView,
    count: u32,
    last: Option<(Matrix, [i32; 2], f64)>,
    /// Told which part of the frame comes next, if anyone wants to know.
    clock: Option<Clock>,
    drawn: Slot<Drawn>,
}

const READ: [&str; 29] = [
    "far_view",
    "lightning",
    "particles",
    "particle_amount",
    "lava",
    "water",
    "fov",
    "hand_fov",
    "hand",
    "bobbing",
    "distance",
    "shoulder",
    "scale",
    "smoothing",
    "shadows",
    "shadow_detail",
    "shadow_range",
    "bounce",
    "shafts",
    "bloom",
    "flashes",
    "held_light",
    "sunlight",
    "night",
    "rays",
    "ray_shadows",
    "reflections",
    "gloss",
    "rainfall",
];
const MESH: [g::VertexAttribute; 5] = g::vertex_attr_array![0 => Float32x3, 1 => Float32x2, 2 => Uint32, 3 => Float32x3, 4 => Float32];
const FLUID: [g::VertexAttribute; 5] =
    g::vertex_attr_array![0 => Float32x3, 1 => Float32x2, 2 => Uint32, 3 => Unorm8x4, 4 => Uint32];
/// Where `fluids.wgsl` starts in the first group. Rays may come before it.
const FLUIDS: u32 = 13;
const BITS: [g::VertexAttribute; 4] =
    g::vertex_attr_array![0 => Float32x4, 1 => Float32x4, 2 => Float32x4, 3 => Float32x4];
/// Position in sixteenths of a block and which side it is, then the color.
const LAND: [g::VertexAttribute; 2] = g::vertex_attr_array![0 => Sint16x4, 1 => Unorm8x4];
const OFFSET: [g::VertexAttribute; 1] = g::vertex_attr_array![5 => Float32x3];

fn texture(
    device: &g::Device,
    size: [u32; 3],
    dimension: g::TextureDimension,
    format: g::TextureFormat,
    usage: g::TextureUsages,
) -> g::Texture {
    device.create_texture(&g::TextureDescriptor {
        label: Some("picture"),
        size: g::Extent3d {
            width: size[0].max(1),
            height: size[1].max(1),
            depth_or_array_layers: size[2].max(1),
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension,
        format,
        usage: usage | g::TextureUsages::TEXTURE_BINDING,
        texture_binding_view_dimension: None,
        view_formats: &[],
    })
}
fn flat(device: &g::Device, size: [u32; 2], format: g::TextureFormat) -> g::Texture {
    let copy = if matches!(format, LIGHT | DEPTH) {
        g::TextureUsages::COPY_SRC | g::TextureUsages::COPY_DST
    } else {
        g::TextureUsages::empty()
    };
    let usage = g::TextureUsages::RENDER_ATTACHMENT | copy;
    let size = [size[0], size[1], 1];
    texture(device, size, g::TextureDimension::D2, format, usage)
}
fn volume(device: &g::Device, size: [u32; 3], format: g::TextureFormat) -> g::Texture {
    let usage = g::TextureUsages::COPY_DST | g::TextureUsages::COPY_SRC;
    texture(device, size, g::TextureDimension::D3, format, usage)
}
fn view(t: &g::Texture) -> g::TextureView {
    t.create_view(&Default::default())
}

struct Builder<'a> {
    device: &'a g::Device,
    globals: &'a g::BindGroupLayout,
    pack: &'a Pack,
    world: [u32; 3],
    hard: bool,
}
/// What a pass reads: `f` a picture, `n` plain numbers, `d` a depth picture,
/// `a` a list of tiles, `v` a volume, `u` whole numbers.
fn inputs(kinds: &str) -> Vec<g::BindGroupLayoutEntry> {
    let entry = |(i, kind)| g::BindGroupLayoutEntry {
        binding: i as u32,
        visibility: g::ShaderStages::FRAGMENT,
        ty: g::BindingType::Texture {
            sample_type: if kind == 'd' {
                g::TextureSampleType::Depth
            } else if kind == 'u' {
                g::TextureSampleType::Uint
            } else {
                g::TextureSampleType::Float {
                    filterable: kind != 'n',
                }
            },
            view_dimension: match kind {
                'a' => g::TextureViewDimension::D2Array,
                'v' => g::TextureViewDimension::D3,
                _ => g::TextureViewDimension::D2,
            },
            multisampled: false,
        },
        count: None,
    };
    kinds.chars().enumerate().map(entry).collect()
}
#[derive(Clone, Copy, PartialEq)]
enum Shape {
    Screen,
    /// The whole screen, setting the depth as well.
    Cover(g::CompareFunction),
    Mesh(&'static str, Depth),
    Fluid(Depth),
    /// Terrain far away.
    Land,
    /// Six corners for each particle.
    Bits,
}
#[derive(Clone, Copy, PartialEq)]
enum Depth {
    None,
    Write,
    Test,
    Sun,
}
/// How a pass joins what is already there.
#[derive(Clone, Copy, PartialEq)]
enum Mix {
    Put,
    Add,
    Over,
    /// Colors multiply, and the smallest alpha stays.
    Tint,
}
impl Builder<'_> {
    /// Whether the game knows which of its own things our blocks hide. The game with
    /// taller worlds draws them before it has our depth.
    fn knows(&self) -> bool {
        self.world[1] <= 256
    }
    fn module(&self, file: &str) -> (g::ShaderModule, Vec<usize>) {
        let [x, y, z] = self.world;
        // Newer worlds are taller and begin 64 blocks further down.
        let sea = if y > 256 { 126 } else { 62 };
        let knows = self.knows();
        let world = format!(
            "const WORLD = vec3i({x}, {y}, {z});\nconst SEA = {sea}.;\nconst KNOWS = {knows};\n"
        );
        // Copies of older packs still have the usual size written in them.
        let source = self.pack.source(file, self.hard);
        let source = source.replace("const WORLD = vec3i(96, 256, 96);", "");
        let source = source.replacen("struct Settings", &(world + "struct Settings"), 1);
        let module = self.device.create_shader_module(g::ShaderModuleDescriptor {
            label: Some(file),
            source: g::ShaderSource::Wgsl(source.into()),
        });
        let names = names(self.pack);
        let uses = self.pack.uses(file).into_iter();
        let uses = uses.filter_map(|u| names.iter().position(|n| *n == u));
        (module, uses.collect())
    }
    fn pass(
        &self,
        (module, uses): &(g::ShaderModule, Vec<usize>),
        entry: &str,
        reads: &str,
        shape: Shape,
        writes: &[g::TextureFormat],
        mix: Mix,
    ) -> Stage {
        let group = |reads: &str| {
            self.device
                .create_bind_group_layout(&g::BindGroupLayoutDescriptor {
                    label: Some(entry),
                    entries: &inputs(reads),
                })
        };
        let own = group(reads);
        let brought = group(&"f".repeat(uses.len()));
        let mut groups = vec![Some(self.globals), Some(&own)];
        groups.extend((!uses.is_empty()).then_some(Some(&brought)));
        let layout = self
            .device
            .create_pipeline_layout(&g::PipelineLayoutDescriptor {
                label: Some(entry),
                bind_group_layouts: &groups,
                immediate_size: 0,
            });
        let (stride, attributes) = match shape {
            Shape::Fluid(_) => (32, &FLUID[..]),
            Shape::Land => (12, &LAND[..]),
            _ => (40, &MESH[..]),
        };
        let bits = [Some(g::VertexBufferLayout {
            array_stride: size_of::<Piece>() as u64,
            step_mode: g::VertexStepMode::Instance,
            attributes: &BITS,
        })];
        let buffers = [
            Some(g::VertexBufferLayout {
                array_stride: stride,
                step_mode: g::VertexStepMode::Vertex,
                attributes,
            }),
            Some(g::VertexBufferLayout {
                array_stride: 12,
                step_mode: g::VertexStepMode::Instance,
                attributes: &OFFSET,
            }),
        ];
        let depth = match shape {
            Shape::Mesh(_, Depth::None) => None,
            Shape::Mesh(_, d) | Shape::Fluid(d) => Some(d),
            Shape::Cover(_) | Shape::Land => Some(Depth::Write),
            Shape::Screen | Shape::Bits => None,
        };
        let one = g::BlendComponent {
            src_factor: g::BlendFactor::One,
            dst_factor: if mix == Mix::Add {
                g::BlendFactor::One
            } else {
                g::BlendFactor::OneMinusSrcAlpha
            },
            operation: g::BlendOperation::Add,
        };
        let state = if mix == Mix::Tint {
            g::BlendState {
                color: g::BlendComponent {
                    src_factor: g::BlendFactor::Dst,
                    dst_factor: g::BlendFactor::Zero,
                    operation: g::BlendOperation::Add,
                },
                alpha: g::BlendComponent {
                    src_factor: g::BlendFactor::One,
                    dst_factor: g::BlendFactor::One,
                    operation: g::BlendOperation::Min,
                },
            }
        } else {
            g::BlendState {
                color: one,
                alpha: one,
            }
        };
        let targets: Vec<_> = writes
            .iter()
            .map(|&format| {
                Some(g::ColorTargetState {
                    format,
                    blend: (mix != Mix::Put).then_some(state),
                    write_mask: g::ColorWrites::ALL,
                })
            })
            .collect();
        let pipeline = self
            .device
            .create_render_pipeline(&g::RenderPipelineDescriptor {
                label: Some(entry),
                layout: Some(&layout),
                vertex: g::VertexState {
                    module,
                    entry_point: Some(match shape {
                        Shape::Screen if entry == "show" => "fill",
                        Shape::Screen | Shape::Cover(_) => "full",
                        Shape::Mesh(name, _) => name,
                        Shape::Fluid(_) => "fluid",
                        Shape::Land => "land_at",
                        Shape::Bits => "bit",
                    }),
                    compilation_options: Default::default(),
                    buffers: match shape {
                        Shape::Mesh(..) | Shape::Fluid(_) | Shape::Land => &buffers,
                        Shape::Bits => &bits,
                        _ => &[],
                    },
                },
                primitive: g::PrimitiveState {
                    // Both sides of thin things such as ladders are in the mesh,
                    // in the same place. The one that faces away has to go.
                    cull_mode: match shape {
                        Shape::Fluid(_) | Shape::Land => Some(g::Face::Back),
                        _ if ["block", "ice", "nearest"].contains(&entry) => Some(g::Face::Back),
                        // Boxes still work from the inside.
                        _ if entry == "blaze" => Some(g::Face::Front),
                        _ => None,
                    },
                    ..Default::default()
                },
                depth_stencil: depth.map(|d| g::DepthStencilState {
                    format: DEPTH,
                    depth_write_enabled: Some(d != Depth::Test),
                    depth_compare: Some(match shape {
                        Shape::Cover(compare) => compare,
                        _ => g::CompareFunction::LessEqual,
                    }),
                    stencil: Default::default(),
                    bias: if d == Depth::Sun {
                        g::DepthBiasState {
                            constant: 1,
                            slope_scale: 1.5,
                            clamp: 0.,
                        }
                    } else if entry == "tinted" {
                        // Glass that lies on a block is behind its surface.
                        g::DepthBiasState {
                            constant: 32,
                            slope_scale: 1.,
                            clamp: 0.,
                        }
                    } else {
                        Default::default()
                    },
                }),
                multisample: Default::default(),
                fragment: Some(g::FragmentState {
                    module,
                    entry_point: Some(entry),
                    compilation_options: Default::default(),
                    targets: &targets,
                }),
                multiview_mask: None,
                cache: None,
            });
        Stage {
            pipeline,
            uses: uses.clone(),
        }
    }
    fn own(&self, step: &Step, output: g::TextureFormat) -> Stage {
        let kind = |r: &String| if r == "depth" { 'd' } else { 'f' };
        let reads: String = step.reads.iter().map(kind).collect();
        let to = match (step.after, step.replaces) {
            (After::Finish, true) => output,
            _ => LIGHT,
        };
        let module = self.module(&step.file);
        self.pass(&module, &step.entry, &reads, Shape::Screen, &[to], Mix::Put)
    }
    fn passes(&self, output: g::TextureFormat) -> Passes {
        let surface = self.module("surface.wgsl");
        let bounce = self.module("bounce.wgsl");
        let water = self.module("water.wgsl");
        let lens = self.module("lens.wgsl");
        let game = self.module("game.wgsl");
        let shadow = self.module("shadow.wgsl");
        let mirror = self.module("mirror.wgsl");
        let bits = self.module("particles.wgsl");
        let made = [COLOR, FINE, PLAIN, PLAIN];
        let has = |file: &str, entry: &str| self.pack.has(file, entry);
        let layers = has("water.wgsl", "tinted");
        let over = |entry| {
            let shape = Shape::Cover(g::CompareFunction::LessEqual);
            self.pass(&shadow, entry, "n", shape, &[], Mix::Put)
        };
        let solid = Shape::Mesh("vs", Depth::Write);
        let screen = |m, entry, reads, to: &[g::TextureFormat]| {
            self.pass(m, entry, reads, Shape::Screen, to, Mix::Put)
        };
        Passes {
            things: self.pass(
                &game,
                "things",
                "fn",
                Shape::Cover(if self.knows() {
                    g::CompareFunction::Always
                } else {
                    g::CompareFunction::LessEqual
                }),
                &made,
                Mix::Put,
            ),
            thin: self.pass(&game, "thin", "fnffd", Shape::Screen, &[output], Mix::Over),
            hold: screen(&game, "hold", "fnfnfuaaf", &[LIGHT]),
            palm: has("game.wgsl", "palm").then(|| screen(&game, "palm", "f", &[LIGHT])),
            hold_thin: self.pass(
                &game,
                "hold_thin",
                "fn",
                Shape::Screen,
                &[output],
                Mix::Over,
            ),
            others: over("others_too"),
            alone: over(if has("shadow.wgsl", "others_alone") {
                "others_alone"
            } else {
                "others_too"
            }),
            stain: has("shadow.wgsl", "stained").then(|| {
                let shape = Shape::Mesh("vs", Depth::None);
                self.pass(&shadow, "stained", "a", shape, &[LIGHT], Mix::Tint)
            }),
            glass: layers.then(|| {
                let fluid = |entry| {
                    let shape = Shape::Fluid(Depth::Test);
                    self.pass(&water, entry, "adfd", shape, &[LIGHT], Mix::Put)
                };
                [
                    self.pass(
                        &water,
                        "nearest",
                        "adf",
                        Shape::Mesh("vs", Depth::Write),
                        &[],
                        Mix::Put,
                    ),
                    fluid("water_behind"),
                    self.pass(
                        &water,
                        "tinted",
                        "adf",
                        Shape::Mesh("vs", Depth::Test),
                        &[LIGHT],
                        Mix::Tint,
                    ),
                    fluid("water_over"),
                ]
            }),
            fire: if has("surface.wgsl", "fire") {
                self.pass(&surface, "fire", "aaa", solid, &made, Mix::Put)
            } else {
                self.pass(&surface, "block", "aaa", solid, &made, Mix::Put)
            },
            blaze: self.pass(
                &self.module("fire.wgsl"),
                "blaze",
                "adv",
                Shape::Mesh("flame", Depth::None),
                &[LIGHT],
                Mix::Over,
            ),
            strike: self.pass(
                &self.module("storm.wgsl"),
                "channel",
                "a",
                Shape::Mesh("bolt", Depth::Test),
                &[LIGHT],
                Mix::Add,
            ),
            puff: self.pass(&bits, "puff", "adfv", Shape::Bits, &[LIGHT], Mix::Over),
            sharp: self.pass(&bits, "sharp", "adfv", Shape::Bits, &[LIGHT], Mix::Over),
            veil: (has("particles.wgsl", "veil") && has("game.wgsl", "smoky")).then(|| {
                [
                    self.pass(&bits, "veil", "adnv", Shape::Bits, &[PLAIN], Mix::Over),
                    self.pass(&game, "smoky", "fnffd", Shape::Screen, &[LIGHT], Mix::Over),
                ]
            }),
            carried: has("particles.wgsl", "torchlit").then(|| {
                self.pass(
                    &bits,
                    "torchlit",
                    "adnv",
                    Shape::Screen,
                    &[LIGHT],
                    Mix::Over,
                )
            }),
            flow: Stages::new(self.device, &self.module("flow.wgsl").0),
            block: self.pass(&surface, "block", "aaa", solid, &made, Mix::Put),
            land: self.pass(
                &self.module("far.wgsl"),
                "land",
                "",
                Shape::Land,
                &made,
                Mix::Put,
            ),
            model: self.pass(&surface, "model", "a", solid, &made, Mix::Put),
            glowing: self.pass(&surface, "glowing", "a", solid, &made, Mix::Put),
            lava: self.pass(
                &surface,
                "lava",
                "a",
                Shape::Fluid(Depth::Write),
                &made,
                Mix::Put,
            ),
            shadow: self.pass(
                &shadow,
                "fs",
                "a",
                Shape::Mesh("vs", Depth::Sun),
                &[],
                Mix::Put,
            ),
            bounce: screen(&bounce, "bounce", "dffff", &[LIGHT, LIGHT]),
            smooth: ["smooth1", "smooth2", "smooth4"]
                .map(|entry| screen(&bounce, entry, "ff", &[LIGHT])),
            air: screen(&self.module("air.wgsl"), "air", "df", &[LIGHT]),
            light: screen(&self.module("light.wgsl"), "light", "dffffffffdf", &[LIGHT]),
            water: self.pass(
                &water,
                "water",
                "adf",
                Shape::Fluid(Depth::Test),
                &[LIGHT],
                Mix::Put,
            ),
            ice: self.pass(
                &water,
                "ice",
                "adf",
                Shape::Mesh("vs", if layers { Depth::Write } else { Depth::Test }),
                &[LIGHT],
                if layers { Mix::Over } else { Mix::Put },
            ),
            hand: self.pass(
                &self.module("hand.wgsl"),
                "hand",
                "a",
                solid,
                &[LIGHT],
                Mix::Put,
            ),
            settle: screen(&lens, "settle", "ffddd", &[LIGHT]),
            meter: screen(&lens, "meter", "ff", &[LIGHT]),
            shrink: screen(&lens, "shrink", "f", &[LIGHT]),
            spread: self.pass(&lens, "spread", "f", Shape::Screen, &[LIGHT], Mix::Add),
            finish: screen(&lens, "finish", "ffdf", &[output]),
            show: screen(&lens, "show", "f", &[output]),
            mirror: screen(&mirror, "mirror", "dfffff", &[LIGHT]),
            polish: screen(&mirror, "polish", "dffffff", &[LIGHT]),
            own: self
                .pack
                .steps
                .iter()
                .map(|s| self.own(s, output))
                .collect(),
        }
    }
}
/// The pack's own pictures, then the passes whose results have a name.
fn names(pack: &Pack) -> Vec<&str> {
    let pictures = pack.pictures.iter().map(|p| &*p.name);
    let steps = pack.steps.iter().filter(|s| !s.replaces);
    pictures.chain(steps.map(|s| &*s.name)).collect()
}
fn compile(
    device: &g::Device,
    globals: &g::BindGroupLayout,
    pack: &Pack,
    output: g::TextureFormat,
    world: [u32; 3],
    hard: bool,
) -> Result<Passes, String> {
    let internal = device.push_error_scope(g::ErrorFilter::Internal);
    let invalid = device.push_error_scope(g::ErrorFilter::Validation);
    let builder = Builder {
        device,
        globals,
        pack,
        world,
        hard,
    };
    let passes = builder.passes(output);
    let problem = pollster::block_on(invalid.pop());
    let problem = pollster::block_on(internal.pop()).or(problem);
    match problem {
        Some(e) => Err(format!("The shaders of {} don't work. {e}", pack.name)),
        None => Ok(passes),
    }
}

/// Which body lights the world, how strongly, and in what color.
fn lamp(sun: [f32; 3]) -> ([f32; 3], f32, [f32; 3]) {
    let step = |a: f32, b: f32, v: f32| {
        let t = ((v - a) / (b - a)).clamp(0., 1.);
        t * t * (3. - 2. * t)
    };
    // Shadows fade out while the sun and moon trade places at the horizon.
    let rise = step(0.02, 0.16, sun[1].abs());
    if sun[1] >= 0. {
        let high = step(0., 0.55, sun[1]);
        let mix = |low: f32, noon: f32| low + (noon - low) * high;
        (sun, rise * 3.6, [1., mix(0.48, 0.93), mix(0.16, 0.8)])
    } else {
        (sun.map(|v| -v), rise * 0.075, [0.5, 0.65, 1.])
    }
}
fn halton(mut i: u32, base: u32) -> f32 {
    let (mut f, mut r) = (1., 0.);
    while i > 0 {
        f /= base as f32;
        r += f * (i % base) as f32;
        i /= base;
    }
    r
}

impl Renderer {
    /// `tiles` are the images for blocks, models and fluids. `colors` gives each
    /// block's average color and whether it fills its whole cell. `leafy` holds
    /// two bits per block tile: 1 for plants and 2 for leaves.
    pub fn new(
        device: &g::Device,
        queue: &g::Queue,
        output: g::TextureFormat,
        pack: Pack,
        tiles: [g::TextureView; 3],
        colors: Vec<([f32; 3], bool)>,
        leafy: [[u32; 4]; 8],
    ) -> Result<Self, String> {
        Self::sized(device, queue, output, pack, tiles, colors, leafy, WORLD)
    }
    /// The same for a loaded world of another size, in whole sections.
    #[allow(clippy::too_many_arguments)]
    pub fn sized(
        device: &g::Device,
        queue: &g::Queue,
        output: g::TextureFormat,
        pack: Pack,
        tiles: [g::TextureView; 3],
        colors: Vec<([f32; 3], bool)>,
        leafy: [[u32; 4]; 8],
        world: [u32; 3],
    ) -> Result<Self, String> {
        let uniform = g::BindingType::Buffer {
            ty: g::BufferBindingType::Uniform,
            has_dynamic_offset: false,
            min_binding_size: None,
        };
        let image = |sample_type, view_dimension| g::BindingType::Texture {
            sample_type,
            view_dimension,
            multisampled: false,
        };
        let float = g::TextureSampleType::Float { filterable: true };
        let rays = device
            .features()
            .contains(crate::RAYS)
            .then(|| Rays::none(device, queue));
        let mut kinds = vec![
            uniform,
            uniform,
            uniform,
            image(g::TextureSampleType::Uint, g::TextureViewDimension::D3),
            image(float, g::TextureViewDimension::D3),
            image(g::TextureSampleType::Depth, g::TextureViewDimension::D2),
            g::BindingType::Sampler(g::SamplerBindingType::Comparison),
            g::BindingType::Sampler(g::SamplerBindingType::Filtering),
            g::BindingType::Sampler(g::SamplerBindingType::Filtering),
        ];
        let usual = kinds.len();
        if rays.is_some() {
            kinds.extend([
                g::BindingType::AccelerationStructure {
                    vertex_return: false,
                },
                g::BindingType::Buffer {
                    ty: g::BufferBindingType::Storage { read_only: true },
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                image(float, g::TextureViewDimension::D2Array),
                image(float, g::TextureViewDimension::D2Array),
            ]);
        }
        let fluids = [
            g::BindingType::Sampler(g::SamplerBindingType::Filtering),
            image(float, g::TextureViewDimension::D2Array),
        ];
        let entries: Vec<_> = (0..)
            .zip(kinds)
            .chain((FLUIDS..).zip(fluids))
            .map(|(binding, ty)| g::BindGroupLayoutEntry {
                binding,
                visibility: if (binding as usize) < usual {
                    g::ShaderStages::VERTEX_FRAGMENT
                } else {
                    g::ShaderStages::FRAGMENT
                },
                ty,
                count: None,
            })
            .collect();
        let layout = device.create_bind_group_layout(&g::BindGroupLayoutDescriptor {
            label: Some("world"),
            entries: &entries,
        });
        let hard = rays.is_some() && value(&pack, &Values::new(), "rays") > 0.;
        let passes = compile(device, &layout, &pack, output, world, hard)?;
        let buffer = |size| {
            device.create_buffer(&g::BufferDescriptor {
                label: Some("world"),
                size,
                usage: g::BufferUsages::UNIFORM | g::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        };
        let sampler = |mag, min, compare| {
            device.create_sampler(&g::SamplerDescriptor {
                mag_filter: mag,
                min_filter: min,
                mipmap_filter: g::MipmapFilterMode::Linear,
                compare,
                ..Default::default()
            })
        };
        let (near, linear) = (g::FilterMode::Nearest, g::FilterMode::Linear);
        let no_sun = view(&flat(device, [1; 2], DEPTH));
        let meter = || view(&flat(device, [1; 2], LIGHT));
        let mut ground = Ground::new(world);
        ground.full(&colors.iter().map(|c| c.1).collect::<Vec<_>>());
        let mut r = Self {
            weather: None,
            drift: 0.,
            burns: 0.,
            floor: 0.,
            fire: [0.; 3],
            torch: None,
            particles: Particles::default(),
            ground: RefCell::new(ground),
            heaps: None,
            settings: buffer(4096),
            frame: buffer(size_of::<Frame>() as u64),
            blocks: buffer(256 * 48),
            cells: volume(device, world, g::TextureFormat::R8Uint),
            levels: volume(device, world, g::TextureFormat::Rg8Unorm),
            samplers: [
                sampler(linear, linear, Some(g::CompareFunction::LessEqual)),
                sampler(linear, linear, None),
                sampler(near, linear, None),
            ],
            sun_map: no_sun.clone(),
            sun_size: 1,
            no_sun,
            exposure: [meter(), meter()],
            palm: [(); 2].map(|()| view(&flat(device, [7, 1], LIGHT))),
            sheet: view(&flat(device, [1; 2], g::TextureFormat::Rgba32Uint)),
            device: device.clone(),
            queue: queue.clone(),
            output,
            values: Values::new(),
            known: BTreeMap::new(),
            passes,
            layout,
            colors,
            leafy,
            tiles,
            maps: None,
            no_maps: flat(device, [1; 2], PLAIN).create_view(&g::TextureViewDescriptor {
                dimension: Some(g::TextureViewDimension::D2Array),
                ..Default::default()
            }),
            pictures: pictures(device, queue, &pack),
            pack,
            rays,
            hard,
            cast_map: None,
            stain_map: None,
            no_stain: white(device, queue),
            screen: None,
            world,
            given: Given::default(),
            flow: Flow::new(device),
            nothing: view(&flat(device, [1; 2], PLAIN)),
            count: 0,
            last: None,
            clock: None,
            drawn: Slot::default(),
        };
        r.settle();
        Ok(r)
    }

    fn materials(&self) {
        let mut data = [[[0_f32; 4]; 3]; 256];
        for (id, out) in data.iter_mut().enumerate() {
            let m = self.pack.materials.get(&(id as u8));
            let m = m.copied().unwrap_or_default();
            let (c, solid) = self.colors.get(id).copied().unwrap_or(([0.4; 3], false));
            let linear = |v: f32| v.max(0.).powf(2.2);
            let [r, g, b] = c.map(linear);
            let [x, y, z] = m.light;
            *out = [
                [r, g, b, f32::from(u8::from(solid))],
                [x, y, z, m.power],
                [m.rough, m.metal, 0., 0.],
            ];
        }
        self.queue
            .write_buffer(&self.blocks, 0, bytemuck::cast_slice(&data));
    }

    /// Switch packs. A pack that doesn't work leaves everything as it was.
    pub fn set_pack(&mut self, pack: Pack) -> Result<(), String> {
        self.passes = self.compiled(&pack, self.hard)?;
        self.pictures = pictures(&self.device, &self.queue, &pack);
        self.pack = pack;
        self.last = None;
        // The pack's own passes may need other pictures now.
        self.screen = None;
        self.settle();
        Ok(())
    }
    fn compiled(&self, pack: &Pack, hard: bool) -> Result<Passes, String> {
        let (output, world) = (self.output, self.world);
        compile(&self.device, &self.layout, pack, output, world, hard)
    }
    pub fn set(&mut self, values: &Values) {
        self.values.clone_from(values);
        self.settle();
        // Other cards never see the code that asks the hardware.
        let hard = self.rays.is_some() && self.value("rays") > 0.;
        if hard != self.hard {
            match self.compiled(&self.pack, hard) {
                Ok(passes) => (self.passes, self.hard) = (passes, hard),
                Err(e) => eprintln!("The shaders for ray tracing don't work here. {e}"),
            }
        }
    }
    /// Whether this card can trace rays itself.
    pub fn traces(&self) -> bool {
        self.rays.is_some()
    }
    fn settle(&mut self) {
        self.known = READ
            .map(|id| (id, value(&self.pack, &self.values, id)))
            .into();
        let numbers = self.pack.numbers(&self.values);
        let numbers = &numbers[..numbers.len().min(1024)];
        self.queue
            .write_buffer(&self.settings, 0, bytemuck::cast_slice(numbers));
        self.materials();
    }
    /// One of the settings that affect more than the shaders, such as shadows.
    pub fn setting(&self, id: &str) -> f32 {
        self.value(id)
    }
    fn value(&self, id: &str) -> f32 {
        self.known.get(id).copied().unwrap_or(0.)
    }

    /// Take what another game adds to the next scene.
    pub fn given(&mut self, given: Given) {
        self.given = given;
    }
    /// What happened since the last frame, and where small flames burn. Does
    /// nothing unless the look asks for realistic particles.
    pub fn happened(&mut self, births: &[Birth], wicks: Vec<Wick>) {
        if self.value("particles") < 0.5 {
            self.particles.clear();
            return;
        }
        let taste = self.taste();
        for birth in births {
            self.particles.born(birth, taste);
        }
        self.particles.wicks(wicks);
    }
    /// Flames in front of the eyes, where 1 is their usual height and 0 is none.
    /// Flames of another color, with a brightness of 1.
    pub fn fire(&mut self, color: Option<[f32; 3]>) {
        self.fire = color.unwrap_or_default();
    }
    pub fn burns(&mut self, high: f32) {
        self.burns = high;
    }
    /// The height that the world starts at, so that clouds are where they belong.
    pub fn floor(&mut self, floor: i32) {
        self.floor = floor as f32;
    }
    /// The burning end of a torch in the hand, seen from the eye, and which way
    /// that points times how large the torch is.
    pub fn torch(&mut self, end: Option<[[f32; 3]; 2]>) {
        self.torch = end;
    }
    fn taste(&self) -> Taste {
        Taste {
            amount: self.value("particle_amount"),
            rain: self.weather().iter().sum::<f32>() / 2.,
        }
    }
    /// Rain and thunder as the sky shows them right now, from 0 to 1.
    fn weather(&self) -> [f32; 2] {
        let given = [self.given.rain, self.given.storm].map(|v| v.clamp(0., 1.));
        self.weather.unwrap_or(given)
    }
    fn change_weather(&mut self, seconds: f64, passed: Option<f32>) {
        /// Seconds that clouds take to form or to clear up.
        const FORMS: f32 = 16.;
        let given = [self.given.rain, self.given.storm].map(|v| v.clamp(0., 1.));
        self.weather = match (self.weather, passed) {
            (Some(old), Some(passed)) => Some([0, 1].map(|i| {
                let by = passed / FORMS;
                old[i] + (given[i] - old[i]).clamp(-by, by)
            })),
            _ => Some(given),
        };
        // Wind picks up in a storm. Adding it up keeps the clouds from jumping.
        self.drift = match passed {
            Some(passed) => self.drift + passed * (1. + 1.6 * self.weather()[1]),
            None => (seconds % 3600.) as f32,
        } % 36000.;
    }
    fn sunlight(&self, sun: [f32; 3], at: [f32; 3]) -> Sunlight {
        let sun = unit(sun);
        let (toward, power, tint) = lamp(sun);
        let strength = if sun[1] >= 0. { "sunlight" } else { "night" };
        // The clouds close before the rain is at its strongest.
        let closed = ((self.weather()[0] - 0.05) / 0.8).clamp(0., 1.);
        let closed = closed * closed * (3. - 2. * closed);
        let (toward, power, tint) = match self.given.place {
            Place::Overworld => (
                toward,
                power * self.value(strength) * (1. - 0.98 * closed),
                tint,
            ),
            Place::Nether => (toward, 0., tint),
            // A pale light from far out in the void, so things have a bright
            // and a dark side.
            Place::End => (unit([0.48, 0.62, 0.36]), 0.15, [0.78, 0.66, 1.]),
        };
        let limit = self.device.limits().max_texture_dimension_2d;
        let texels = if self.value("shadows") > 0. && power > 0. {
            (1024 << self.value("shadow_detail") as u32).min(limit)
        } else {
            1
        };
        let range = self.value("shadow_range").max(4.);
        Sunlight {
            toward,
            power,
            tint,
            range,
            texels,
            matrix: camera::sun_matrix(toward, at, range, texels),
        }
    }
    /// How the sun or moon sees the world from [`Given::camera`], so the game
    /// can draw its things that way. Also the size of the shadow map. None when
    /// nothing casts shadows.
    pub fn sun_view(&self, sun: [f32; 3]) -> Option<(Matrix, u32)> {
        let light = self.sunlight(sun, self.given.camera?.at);
        (light.texels > 1).then_some((light.matrix, light.texels))
    }
    /// Swap the images of tiles.
    pub fn set_tiles(&mut self, tiles: [g::TextureView; 3], leafy: [[u32; 4]; 8]) {
        self.tiles = tiles;
        self.leafy = leafy;
    }
    /// Bumps and materials for the block tiles, as in [`crate::matter::Maps`].
    /// Both have as many tiles as the picture.
    /// For every small square of the game's sheet of pictures: where its picture
    /// starts, how large that is, its tile with the size of a square, and the
    /// size of the sheet. Two numbers share each.
    pub fn set_sheet(&mut self, sheet: g::TextureView) {
        self.sheet = sheet;
    }
    pub fn set_maps(&mut self, maps: Option<[g::TextureView; 2]>) {
        self.maps = maps;
    }
    /// The rules that say what block pictures are made of.
    pub fn pack(&self) -> &Pack {
        &self.pack
    }
    /// Move the loaded part of the world. What stays inside is kept, and the
    /// rest is dark air until it is described.
    pub fn shift(&mut self, by: [i32; 2]) {
        self.particles.shift([by[0] as f32, 0., by[1] as f32]);
        self.ground.borrow_mut().shift(by);
        let moves = [by[0], 0, by[1]];
        let old = [&self.cells, &self.levels];
        let new = old.map(|t| volume(&self.device, self.world, t.format()));
        let kept: [u32; 3] =
            std::array::from_fn(|i| self.world[i].saturating_sub(moves[i].unsigned_abs()));
        if !kept.contains(&0) {
            let corner = |sign: i32| {
                let [x, y, z] = moves.map(|m| (m * sign).max(0) as u32);
                g::Origin3d { x, y, z }
            };
            let mut encoder = self.device.create_command_encoder(&Default::default());
            for (a, b) in old.into_iter().zip(&new) {
                let part = |texture, origin| g::TexelCopyTextureInfo {
                    texture,
                    mip_level: 0,
                    origin,
                    aspect: g::TextureAspect::All,
                };
                encoder.copy_texture_to_texture(
                    part(a, corner(1)),
                    part(b, corner(-1)),
                    g::Extent3d {
                        width: kept[0],
                        height: kept[1],
                        depth_or_array_layers: kept[2],
                    },
                );
            }
            self.queue.submit([encoder.finish()]);
        }
        [self.cells, self.levels] = new;
    }

    /// Describe a 16×16×16 part of the world, in x, z, y order.
    pub fn section(&self, corner: [u32; 3], cells: &[Cell; 4096]) {
        let [x, y, z] = corner;
        let [w, h, d] = self.world;
        if x + 16 > w || y + 16 > h || z + 16 > d {
            return;
        }
        self.ground
            .borrow_mut()
            .put(corner, &cells.each_ref().map(|c| c.id));
        // Textures store rows of x, then y, then z.
        let order = |i: usize| cells[(i % 16) + 16 * (i / 256) + 256 * (i / 16 % 16)];
        let ids: Vec<u8> = (0..4096).map(|i| order(i).id).collect();
        let levels: Vec<[u8; 2]> = (0..4096)
            .map(|i| [order(i).sky, order(i).lamp].map(|v| v.min(15) * 17))
            .collect();
        let write = |to: &g::Texture, bytes: &[u8], row| {
            self.queue.write_texture(
                g::TexelCopyTextureInfo {
                    texture: to,
                    mip_level: 0,
                    origin: g::Origin3d { x, y, z },
                    aspect: g::TextureAspect::All,
                },
                bytes,
                g::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(row),
                    rows_per_image: Some(16),
                },
                g::Extent3d {
                    width: 16,
                    height: 16,
                    depth_or_array_layers: 16,
                },
            );
        };
        write(&self.cells, &ids, 16);
        write(&self.levels, bytemuck::cast_slice(&levels), 32);
    }

    fn resize(&mut self, size: [u32; 2]) {
        if self.screen.as_ref().is_some_and(|s| s.size == size) {
            return;
        }
        let d = &self.device;
        let half = size.map(|v| v.div_ceil(2));
        let light = |size| flat(d, size, LIGHT);
        let pair = |size| [view(&light(size)), view(&light(size))];
        let (lit, behind, history) = (light(size), light(size), [light(size), light(size)]);
        let picture = || {
            let usage = g::TextureUsages::RENDER_ATTACHMENT
                | g::TextureUsages::COPY_SRC
                | g::TextureUsages::COPY_DST;
            let size = [size[0], size[1], 1];
            texture(d, size, g::TextureDimension::D2, self.output, usage)
        };
        let bloom = (1..=6).map(|i| view(&light(size.map(|v| (v >> i).max(1)))));
        self.screen = Some(Screen {
            size,
            color: view(&flat(d, size, COLOR)),
            normal: view(&flat(d, size, FINE)),
            level: view(&flat(d, size, PLAIN)),
            matter: view(&flat(d, size, PLAIN)),
            depth: view(&flat(d, size, DEPTH)),
            hand_depth: view(&flat(d, size, DEPTH)),
            clear_depth: view(&flat(d, size, DEPTH)),
            old_depth: view(&flat(d, size, DEPTH)),
            lit_view: view(&lit),
            behind_view: view(&behind),
            veil: view(&flat(d, size, PLAIN)),
            history_view: [view(&history[0]), view(&history[1])],
            lit,
            behind,
            history,
            bounce: pair(half),
            guide: pair(half),
            smooth: pair(half),
            air: view(&light(half)),
            bloom: bloom.collect(),
            // The game draws over this with pipelines made for its window.
            picture: view(&picture()),
            mirror: None,
            own: self
                .pack
                .steps
                .iter()
                .map(|s| {
                    let part = if s.replaces { 0. } else { s.size };
                    pair(size.map(|v| ((v as f32 * part) as u32).max(1)))
                })
                .collect(),
            spare: {
                let wanted = |s: &Step| s.replaces && s.after == After::Finish;
                let any = self.pack.steps.iter().any(wanted);
                any.then(|| view(&picture()))
            },
        });
        self.last = None;
    }

    fn globals(&self, sun: &g::TextureView) -> g::BindGroup {
        let image = g::BindingResource::TextureView;
        let sampler = |i: usize| g::BindingResource::Sampler(&self.samplers[i]);
        let (cells, levels) = (view(&self.cells), view(&self.levels));
        let mut resources = vec![
            self.frame.as_entire_binding(),
            self.settings.as_entire_binding(),
            self.blocks.as_entire_binding(),
            image(&cells),
            image(&levels),
            image(sun),
            sampler(0),
            sampler(1),
            sampler(2),
        ];
        let rays = self.given.rays.as_ref().or(self.rays.as_ref());
        if let Some(rays) = rays.filter(|_| self.rays.is_some()) {
            resources.push(rays.shapes.as_binding());
            resources.push(rays.quads.as_entire_binding());
            resources.push(image(&self.tiles[0]));
            let matter = self.maps.as_ref().map_or(&self.no_maps, |m| &m[1]);
            resources.push(image(matter));
        }
        let mut all: Vec<_> = (0..).zip(resources).collect();
        all.push((FLUIDS, g::BindingResource::Sampler(&self.flow.again)));
        all.push((FLUIDS + 1, image(&self.flow.sheets)));
        bind(&self.device, &self.layout, all)
    }

    /// Measure how long each part takes.
    pub fn time(&mut self, clock: Clock) {
        self.clock = Some(clock);
    }
    /// How much the last picture took.
    pub fn drawn(&self) -> Drawn {
        self.drawn.get()
    }
    /// Start over as after opening, so that two pictures can be compared.
    pub fn forget(&mut self) {
        self.count = 0;
        self.last = None;
        self.screen = None;
        self.weather = None;
        self.exposure = [(); 2].map(|()| view(&flat(&self.device, [1; 2], LIGHT)));
        self.palm = [(); 2].map(|()| view(&flat(&self.device, [7, 1], LIGHT)));
    }
    /// Draw the world. The host may add extras to the result before `present`.
    pub fn draw(
        &mut self,
        encoder: &mut g::CommandEncoder,
        scene: &Scene<'_>,
        size: [u32; 2],
    ) -> Extras {
        self.draw_with(encoder, scene, None, size)
    }
    /// The same with a list of its own for what can throw a shadow into view.
    pub fn draw_with(
        &mut self,
        encoder: &mut g::CommandEncoder,
        scene: &Scene<'_>,
        casters: Option<&[Mesh<'_>]>,
        size: [u32; 2],
    ) -> Extras {
        let limit = self.device.limits().max_texture_dimension_2d;
        let scale = self.value("scale").clamp(0.1, 2.);
        let size = size.map(|v| ((v as f32 * scale).round() as u32).clamp(1, limit));
        self.resize(size);
        let mirrors = self.value("reflections") > 1.5 && self.value("gloss") > 0.;
        let device = &self.device;
        let screen = self.screen.as_mut().unwrap();
        if mirrors {
            let new = || view(&flat(device, size, LIGHT));
            screen.mirror.get_or_insert_with(|| [(); 3].map(|()| new()));
        }
        let rays = self.hard && self.value("ray_shadows") > 0.;
        if rays && self.cast_map.is_none() {
            // `shadow.wgsl` knows this size.
            let size = [2048; 2];
            self.cast_map = Some(view(&flat(&self.device, size, DEPTH)));
        }
        if self.stain_map.is_none() && self.value("shadows") > 0. {
            self.stain_map = Some(view(&flat(&self.device, [2048; 2], LIGHT)));
        }
        let [w, h] = size.map(|v| v as f32);
        let lens = Lens {
            fov: self.value("fov"),
            hand_fov: self.value("hand_fov"),
            bobbing: self.value("bobbing"),
            distance: self.value("distance"),
            shoulder: self.value("shoulder"),
        };
        let own = || Camera::new(&scene.eye, lens, w / h, scene.solid);
        let mut camera = self.given.camera.unwrap_or_else(own);
        if let Some((_, [wide, tall])) = &self.given.hand {
            (camera.hand[0][0], camera.hand[1][1]) = (*wide, *tall);
        }
        let still = camera.to_clip;
        let temporal = self.value("smoothing") > 1.5;
        self.count = self.count.wrapping_add(1) % (1 << 20);
        let mut to_clip = still;
        if temporal {
            let i = self.count % 16 + 1;
            let shift = [(halton(i, 2) - 0.5) * 2. / w, (halton(i, 3) - 0.5) * 2. / h];
            for c in &mut to_clip {
                c[0] += shift[0] * c[3];
                c[1] += shift[1] * c[3];
            }
        }
        // The loaded part of the world can move while the player stays put.
        let old = self.last.replace((still, scene.origin, scene.seconds));
        let (before, passed) = match old {
            Some((matrix, origin, at)) => {
                let by = |i: usize| (scene.origin[i] - origin[i]) as f32;
                let passed = (scene.seconds - at).clamp(0., 1.) as f32;
                (times(matrix, moved([by(0), 0., by(1)])), passed)
            }
            None => (still, 0.),
        };
        // Unlike the rest, the sky makes up for a long pause.
        let since = old.map(|(.., at)| (scene.seconds - at).max(0.) as f32);
        self.change_weather(scene.seconds, since);
        let [rain, storm] = self.weather();
        let taste = self.taste();
        self.particles.step(passed, &self.ground.borrow(), taste);
        let forward = {
            let ([a, b, c], [x, y, z]) = (camera.up, camera.side);
            [b * z - c * y, c * x - a * z, a * y - b * x]
        };
        let shapes = self
            .particles
            .shapes(camera.at, forward, temporal, &self.ground.borrow());
        if !(shapes.beyond.is_empty() && shapes.soft.is_empty() && shapes.sharp.is_empty()) {
            let (device, queue) = (&self.device, &self.queue);
            self.heaps.get_or_insert_with(|| clouds(device, queue));
        }
        let filled = |label, contents: &[u8]| {
            let usage = g::BufferUsages::VERTEX;
            (!contents.is_empty()).then(|| {
                self.device
                    .create_buffer_init(&g::util::BufferInitDescriptor {
                        label: Some(label),
                        contents,
                        usage,
                    })
            })
        };
        let pieces = filled("pieces", bytemuck::cast_slice(&shapes.solid));
        let bits: [_; 3] = [&shapes.beyond, &shapes.soft, &shapes.sharp].map(|list| {
            let buffer = filled("particles", bytemuck::cast_slice(list))?;
            Some((buffer, list.len() as u32))
        });
        let pieces = pieces.as_ref().map(|vertices| Mesh {
            surface: Surface::Model,
            vertices,
            base: 0,
            indices: None,
            count: shapes.solid.len() as u32,
            offset: [0.; 3],
        });
        // What is in view comes first, then what throws shadows.
        let mut meshes = scene.meshes.to_vec();
        meshes.extend(pieces);
        let shown = meshes.len();
        if let Some(casters) = casters {
            meshes.extend(casters);
            meshes.extend(pieces);
        }
        let (seen, others) = meshes.split_at_mut(shown);
        gather(seen);
        gather(others);
        let torch = self.torch.filter(|_| self.value("particles") > 0.5);
        let torch = torch.map(|[at, up]| {
            let size = up.iter().map(|n| n * n).sum::<f32>().sqrt().max(1e-3);
            (at, up.map(|n| n / size), size)
        });
        let sun = unit(scene.sun);
        let Sunlight {
            toward,
            power,
            tint,
            range,
            texels,
            matrix: to_sun,
        } = self.sunlight(sun, camera.at);
        let shadows = texels > 1;
        if self.sun_size != texels {
            self.sun_size = texels;
            self.sun_map = view(&flat(&self.device, [texels; 2], DEPTH));
        }
        let with = |[x, y, z]: [f32; 3], w: f32| [x, y, z, w];
        let day = ((sun[1] + 0.12) / 0.34).clamp(0., 1.);
        let fluid = scene.fluid.map_or([0.; 4], |f| with(f.color, f.density));
        let mut cracks = [[0; 4]; 8];
        for (place, ([x, y, z], tile)) in cracks.iter_mut().zip(&self.given.cracks) {
            *place = [*x, *y, *z, *tile as i32 + 1];
        }
        // Flashes are short but strong, so they come before faint lights.
        let mut lights = self.particles.lights();
        lights.truncate(6);
        lights.extend(&self.given.lights);
        let count = lights.len().min(LIGHTS);
        let mut lit = [[[0.; 4]; 3]; LIGHTS];
        for (to, l) in lit.iter_mut().zip(&lights) {
            *to = [
                with(l.at, l.reach.max(0.1)),
                with(l.color, 0.),
                with(l.toward, 0.),
            ];
        }
        // The brightest bolt lights the world from halfway up to the clouds.
        let flash = self.given.bolts.iter().map(|b| {
            let [x, y, z] = b.at;
            [
                x,
                y + 45.,
                z,
                storm::brightness(b)[0] * self.value("flashes"),
            ]
        });
        let flash = flash.fold([0.; 4], |a, b| if b[3] > a[3] { b } else { a });
        let frame = Frame {
            more: [
                count as f32,
                if self.given.drops {
                    self.given.rain.clamp(0., 1.)
                } else {
                    0.
                },
                self.given.casts.is_some().into(),
                storm,
            ],
            flash,
            burns: {
                let [r, g, b] = self.fire;
                [self.burns, r, g, b]
            },
            torch: torch.map_or(
                [[0.; 4], [0., 0., 0., self.given.reach]],
                |([x, y, z], up, size)| [[x, y, z, size], with(up, self.given.reach)],
            ),
            lights: lit,
            to_clip,
            to_world: invert(to_clip),
            still,
            before,
            to_sun,
            hand: camera.hand,
            eye: with(camera.at, (scene.seconds % 3600.) as f32),
            sun: with(sun, day * day * (3. - 2. * day)),
            lamp: with(toward, power),
            lamp_color: with(tint, 2. * range / texels as f32),
            fluid,
            size: [w, h, 1. / w, 1. / h],
            info: [
                self.count as f32,
                f32::from(u8::from(old.is_some())),
                camera::NEAR,
                camera::FAR,
            ],
            // Noise repeats far away instead of losing precision.
            origin: [
                scene.origin[0].rem_euclid(65536) as f32,
                self.floor,
                scene.origin[1].rem_euclid(65536) as f32,
                passed,
            ],
            side: with(camera.side, rain),
            up: with(camera.up, self.drift),
            leafy: self.leafy,
            mood: [
                self.given.place as u8 as f32,
                self.given.blind,
                self.given.night_sight,
                f32::from(u8::from(self.maps.is_some())),
            ],
            cracks,
            held: self.given.held.unwrap_or([[0.8, 0.04, 0., 0.], [0.; 4]]),
        };
        self.queue
            .write_buffer(&self.frame, 0, bytemuck::bytes_of(&frame));

        let any = |kind| {
            let mut all = meshes[..shown].iter();
            all.any(|m| m.surface == kind && m.count > 0)
        };
        let blazing = self.value("lava") > 0.5 && any(Surface::Flames);
        let wanted = Wanted {
            fire: blazing,
            lava: self.value("lava") > 0.5 && any(Surface::Lava),
            water: self.value("water") > 0.5 && any(Surface::Water),
        };
        let buffers = [&self.frame, &self.settings];
        self.drawn.set(Drawn::default());
        let mark = |encoder: &mut g::CommandEncoder, part| {
            if let Some(clock) = &self.clock {
                clock.mark(encoder, part);
            }
        };
        mark(encoder, Part::Water);
        self.flow
            .run(encoder, &self.passes.flow, buffers, wanted, passed);

        let screen = self.screen.as_ref().unwrap();
        let world = self.globals(&self.sun_map);
        let sunless = self.globals(&self.no_sun);
        let mut offsets: Vec<[f32; 3]> = meshes.iter().map(|m| m.offset).collect();
        offsets.push([0.; 3]);
        let offsets = self
            .device
            .create_buffer_init(&g::util::BufferInitDescriptor {
                label: Some("mesh offsets"),
                contents: bytemuck::cast_slice(&offsets),
                usage: g::BufferUsages::VERTEX,
            });
        let lists = g::Features::INDIRECT_FIRST_INSTANCE;
        let list = self.device.features().contains(lists).then(|| {
            let draws = (0..).zip(&meshes);
            let draws: Vec<_> = draws.map(|(i, m)| [m.count, 1, 0, m.base, i]).collect();
            self.device
                .create_buffer_init(&g::util::BufferInitDescriptor {
                    label: Some("draws"),
                    contents: bytemuck::cast_slice(&draws),
                    usage: g::BufferUsages::INDIRECT,
                })
        });
        let run = Run {
            r: self,
            offsets: &offsets,
            list: list.filter(|l| l.size() > 0),
            ran: RefCell::new(vec![false; self.pack.steps.len()]),
        };
        let p = &self.passes;
        let (now, was) = ((self.count % 2) as usize, (self.count as usize + 1) % 2);

        let offset = meshes.len() as u32;
        let (meshes, casters) = match casters {
            Some(_) => {
                let (meshes, casters) = meshes.split_at(shown);
                (meshes, (casters, shown as u32))
            }
            None => (&meshes[..], (&meshes[..], 0)),
        };
        mark(encoder, Part::Shadows);
        if shadows {
            let mut pass = pass(encoder, &[], Some((&self.sun_map, true)));
            let casts = [Surface::Block, Surface::Model];
            for kind in casts {
                run.meshes_from(&mut pass, &p.shadow, &sunless, casters, kind, &[]);
            }
            if let Some(casts) = &self.given.casts {
                run.fill(&mut pass, &p.others, &sunless, &[casts]);
            }
        }
        let cast_map = self.cast_map.as_ref().filter(|_| rays);
        if let Some(map) = cast_map {
            // Rays only find blocks, so creatures get a map of their own.
            let mut pass = pass(encoder, &[], Some((map, true)));
            if let Some(casts) = self.given.casts.as_ref().filter(|_| shadows) {
                run.fill(&mut pass, &p.alone, &sunless, &[casts]);
            }
        }
        let stain = p.stain.as_ref().filter(|_| shadows);
        if let (Some(stage), Some(map)) = (stain, &self.stain_map) {
            let mut pass = white_pass(encoder, map);
            for kind in [Surface::Ice, Surface::Glass] {
                run.meshes_from(&mut pass, stage, &sunless, casters, kind, &[]);
            }
        }
        let stained = self.stain_map.as_ref().filter(|_| stain.is_some());
        mark(encoder, Part::Terrain);
        let surface = [&screen.color, &screen.normal, &screen.level, &screen.matter];
        {
            let to = surface.map(|v| (v, true));
            let mut pass = pass(encoder, &to, Some((&screen.depth, true)));
            for (kind, pipeline) in [
                (Surface::Block, &p.block),
                (Surface::Glass, &p.block),
                (Surface::Fire, &p.fire),
                (Surface::Model, &p.model),
                (Surface::Glowing, &p.glowing),
                (Surface::Lava, &p.lava),
            ] {
                let maps = match &self.maps {
                    Some([bumps, matter]) => [bumps, matter],
                    None => [&self.no_maps; 2],
                };
                if kind == Surface::Fire && blazing {
                    continue;
                }
                let mapped = matches!(kind, Surface::Block | Surface::Glass | Surface::Fire);
                let reads: &[_] = if mapped { &maps } else { &[] };
                run.meshes(&mut pass, pipeline, &sunless, meshes, kind, reads);
            }
            run.meshes(&mut pass, &p.land, &sunless, meshes, Surface::Far, &[]);
        }
        mark(encoder, Part::Creatures);
        if let Some([color, reach]) = &self.given.things {
            let to = surface.map(|v| (v, false));
            let mut pass = begin(encoder, &to, Some(kept_depth(&screen.depth)));
            run.fill(&mut pass, &p.things, &world, &[color, reach]);
        }
        mark(encoder, Part::Light);
        run.own(encoder, After::Surface, &world, [now, was]);
        let bounces = self.value("bounce") > 0.;
        if bounces {
            run.screen(
                encoder,
                &p.bounce,
                &world,
                &[&screen.bounce[now], &screen.guide[now]],
                &[
                    &screen.depth,
                    &screen.normal,
                    &screen.bounce[was],
                    &screen.guide[was],
                    &screen.level,
                ],
            );
            let steps = [
                (&screen.bounce[now], &screen.smooth[0]),
                (&screen.smooth[0], &screen.smooth[1]),
                (&screen.smooth[1], &screen.smooth[0]),
            ];
            for (pipeline, (read, write)) in p.smooth.iter().zip(steps) {
                run.screen(
                    encoder,
                    pipeline,
                    &world,
                    &[write],
                    &[read, &screen.guide[now]],
                );
            }
        }
        let mirror = screen.mirror.as_ref().filter(|_| mirrors);
        if let Some(mirror) = mirror {
            // This frame's rays first, then what earlier frames add to them.
            let mut reads = vec![
                &screen.depth,
                &screen.normal,
                &screen.level,
                &screen.matter,
                &screen.history_view[was],
                &mirror[was],
            ];
            run.screen(encoder, &p.mirror, &world, &[&mirror[2]], &reads);
            reads.push(&mirror[2]);
            run.screen(encoder, &p.polish, &world, &[&mirror[now]], &reads);
        }
        if self.value("shafts") > 0. {
            let reads = [&screen.depth, stained.unwrap_or(&self.no_stain)];
            run.screen(encoder, &p.air, &world, &[&screen.air], &reads);
        }
        run.screen(
            encoder,
            &p.light,
            &world,
            &[&screen.lit_view],
            &[
                &screen.depth,
                &screen.color,
                &screen.normal,
                &screen.level,
                &screen.smooth[0],
                &screen.guide[now],
                &screen.air,
                &screen.matter,
                mirror.map_or(&self.nothing, |m| &m[now]),
                cast_map.unwrap_or(&self.no_sun),
                stained.unwrap_or(&self.no_stain),
            ],
        );
        if blazing {
            let mut pass = pass(encoder, &[(&screen.lit_view, false)], None);
            let kind = Surface::Flames;
            let reads = [&screen.depth, self.flow.gas()];
            run.meshes(&mut pass, &p.blaze, &world, meshes, kind, &reads);
        }
        // Otherwise the game draws its own, and only their light is ours.
        let bolts = storm::shapes(&self.given.bolts, self.floor);
        if !bolts.is_empty() && self.value("lightning") > 0. {
            let vertices = self
                .device
                .create_buffer_init(&g::util::BufferInitDescriptor {
                    label: Some("lightning"),
                    contents: bytemuck::cast_slice(&bolts),
                    usage: g::BufferUsages::VERTEX,
                });
            let to = [(&screen.lit_view, false)];
            let mut pass = read_depth_pass(encoder, &to, &screen.depth);
            run.start(&mut pass, &p.strike, &world, &[&self.tiles[0]]);
            pass.set_vertex_buffer(0, vertices.slice(..));
            pass.set_vertex_buffer(1, offsets.slice(..));
            let place = offset;
            pass.draw(0..bolts.len() as u32, place..place + 1);
        }
        run.own(encoder, After::Light, &world, [now, was]);
        let bit = |encoder: &mut g::CommandEncoder, which: usize, stages: &[&Stage]| {
            let (Some((buffer, count)), Some(heaps)) = (&bits[which], &self.heaps) else {
                return;
            };
            // Drops show what is behind them.
            if stages.iter().any(|s| std::ptr::eq(*s, &p.sharp)) {
                copy(encoder, &screen.lit, &screen.behind);
            }
            let to = [(&screen.lit_view, false)];
            let mut pass = pass(encoder, &to, None);
            let reads = [&self.tiles[0], &screen.depth, &screen.behind_view, heaps];
            for stage in stages {
                run.start(&mut pass, stage, &world, &reads);
                pass.set_vertex_buffer(0, buffer.slice(..));
                pass.draw(0..6, 0..*count);
            }
        };
        bit(encoder, 0, &[&p.puff, &p.sharp]);
        // Smoke goes over a see-through thing behind it, although the rest of that
        // goes over the finished picture.
        let veiled = std::cell::Cell::new(&self.nothing);
        let smoky = |encoder: &mut g::CommandEncoder| {
            let (Some([color, reach]), Some([veil, smoky])) = (&self.given.things, &p.veil) else {
                return;
            };
            let (Some((buffer, count)), Some(heaps)) = (&bits[1], &self.heaps) else {
                return;
            };
            veiled.set(&screen.veil);
            {
                let mut pass = pass(encoder, &[(&screen.veil, true)], None);
                let reads = [&self.tiles[0], &screen.depth, reach, heaps];
                run.start(&mut pass, veil, &world, &reads);
                pass.set_vertex_buffer(0, buffer.slice(..));
                pass.draw(0..6, 0..*count);
            }
            let to = [(&screen.lit_view, false)];
            let reads = [color, reach, &self.nothing, &screen.veil, &screen.depth];
            run.fill(&mut pass(encoder, &to, None), smoky, &world, &reads);
        };
        mark(encoder, Part::Water);
        let (wet, icy) = (any(Surface::Water), any(Surface::Ice));
        if let Some([nearest, back, tinted, front]) = &p.glass {
            // Water behind the nearest glass, then all glass, then water in
            // front of it.
            let to = [(&screen.lit_view, false)];
            let reads = [&screen.depth, &screen.behind_view];
            let all = [&screen.depth, &screen.behind_view, &screen.clear_depth];
            let (solid, clear) = (&screen.depth, &screen.clear_depth);
            if wet || icy {
                copy(encoder, solid.texture(), clear.texture());
            }
            if icy {
                let kind = Surface::Ice;
                {
                    let mut pass = begin(encoder, &[], Some(kept_depth(clear)));
                    run.meshes(&mut pass, nearest, &world, meshes, kind, &reads);
                }
                if wet {
                    copy(encoder, &screen.lit, &screen.behind);
                    let mut pass = read_depth_pass(encoder, &to, solid);
                    let kind = Surface::Water;
                    run.meshes(&mut pass, back, &world, meshes, kind, &all);
                }
                {
                    let mut pass = read_depth_pass(encoder, &to, solid);
                    run.meshes(&mut pass, tinted, &world, meshes, kind, &reads);
                }
                copy(encoder, &screen.lit, &screen.behind);
                let mut pass = begin(encoder, &to, Some(kept_depth(clear)));
                run.meshes(&mut pass, &p.ice, &world, meshes, kind, &reads);
            }
            if wet {
                copy(encoder, &screen.lit, &screen.behind);
                let mut pass = read_depth_pass(encoder, &to, solid);
                let kind = Surface::Water;
                run.meshes(&mut pass, front, &world, meshes, kind, &all);
            }
        } else if wet || icy {
            for (kind, pipeline) in [(Surface::Ice, &p.ice), (Surface::Water, &p.water)] {
                copy(encoder, &screen.lit, &screen.behind);
                let to = [(&screen.lit_view, false)];
                let mut pass = read_depth_pass(encoder, &to, &screen.depth);
                let reads = [&screen.depth, &screen.behind_view];
                run.meshes(&mut pass, pipeline, &world, meshes, kind, &reads);
            }
        }
        mark(encoder, Part::Light);
        if !temporal {
            smoky(encoder);
            bit(encoder, 1, &[&p.puff, &p.sharp]);
            bit(encoder, 2, &[&p.sharp]);
        }
        run.own(encoder, After::Water, &world, [now, was]);
        let front = if p.glass.is_some() && (wet || icy) {
            &screen.clear_depth
        } else {
            &screen.depth
        };
        run.screen(
            encoder,
            &p.settle,
            &world,
            &[&screen.history_view[now]],
            &[
                &screen.lit_view,
                &screen.history_view[was],
                &screen.depth,
                front,
                &screen.old_depth,
            ],
        );
        if temporal {
            copy(encoder, front.texture(), screen.old_depth.texture());
        }
        copy(encoder, &screen.history[now], &screen.lit);
        // These move by themselves. Several frames of them would leave ghosts.
        if temporal {
            smoky(encoder);
            bit(encoder, 1, &[&p.puff, &p.sharp]);
            bit(encoder, 2, &[&p.sharp]);
        }
        run.own(encoder, After::Settle, &world, [now, was]);
        run.screen(
            encoder,
            &p.meter,
            &world,
            &[&self.exposure[now]],
            &[&screen.lit_view, &self.exposure[was]],
        );
        if let Some(hand) = scene.hand.as_ref().filter(|_| self.value("hand") > 0.) {
            let to = [(&screen.lit_view, false)];
            let mut pass = pass(encoder, &to, Some((&screen.hand_depth, true)));
            let hand = std::slice::from_ref(hand);
            run.meshes(&mut pass, &p.hand, &world, hand, hand[0].surface, &[]);
        }
        let front = self.given.hand.as_ref().map(|([color, _], _)| color);
        if let Some(([color, reach], _)) = &self.given.hand {
            if let Some(palm) = &p.palm {
                let to = [&self.palm[now]];
                run.screen(encoder, palm, &world, &to, &[&self.palm[was]]);
            }
            let none = [&self.nothing, &self.nothing];
            let parts = self.given.parts.as_ref().map_or(none, |p| [&p[0], &p[1]]);
            let maps = match &self.maps {
                Some([bumps, matter]) => [bumps, matter],
                None => [&self.no_maps; 2],
            };
            let to = [(&screen.lit_view, false)];
            let mut pass = pass(encoder, &to, None);
            let reads = [
                color,
                reach,
                &self.palm[now],
                parts[0],
                parts[1],
                &self.sheet,
                maps[0],
                maps[1],
                &self.exposure[now],
            ];
            run.fill(&mut pass, &p.hold, &world, &reads);
            if let (Some(stage), Some(heaps), true) = (&p.carried, &self.heaps, torch.is_some()) {
                let reads = [&self.tiles[0], &screen.depth, reach, heaps];
                run.fill(&mut pass, stage, &world, &reads);
            }
        }
        if self.value("bloom") > 0. {
            let mut read = &screen.lit_view;
            for level in &screen.bloom {
                run.screen(encoder, &p.shrink, &world, &[level], &[read]);
                read = level;
            }
            for i in (1..screen.bloom.len()).rev() {
                let to = [(&screen.bloom[i - 1], false)];
                let reads = [&screen.bloom[i]];
                run.fill(&mut pass(encoder, &to, None), &p.spread, &world, &reads);
            }
        }
        run.screen(
            encoder,
            &p.finish,
            &world,
            &[&screen.picture],
            &[
                &screen.lit_view,
                &self.exposure[now],
                &screen.depth,
                &screen.bloom[0],
            ],
        );
        if let Some([color, reach]) = &self.given.things {
            let to = [(&screen.picture, false)];
            run.fill(
                &mut pass(encoder, &to, None),
                &p.thin,
                &world,
                &[
                    color,
                    reach,
                    front.unwrap_or(&self.nothing),
                    veiled.get(),
                    &screen.depth,
                ],
            );
        }
        if let Some(([color, reach], _)) = &self.given.hand {
            let to = [(&screen.picture, false)];
            let mut pass = pass(encoder, &to, None);
            run.fill(&mut pass, &p.hold_thin, &world, &[color, reach]);
        }
        run.own(encoder, After::Finish, &world, [now, was]);
        // Whatever comes next belongs to someone else.
        if let Some(clock) = &self.clock {
            clock.rest(encoder);
        }
        Extras {
            color: screen.picture.clone(),
            depth: screen.depth.clone(),
            size,
            to_clip: still,
        }
    }

    /// Fit the finished picture to the window.
    pub fn present(&self, encoder: &mut g::CommandEncoder, output: &g::TextureView) {
        let Some(screen) = &self.screen else { return };
        let world = self.globals(&self.no_sun);
        let run = Run {
            r: self,
            offsets: &self.frame,
            list: None,
            ran: RefCell::new(vec![true; self.pack.steps.len()]),
        };
        if let Some(clock) = &self.clock {
            clock.mark(encoder, Part::Light);
        }
        run.screen(
            encoder,
            &self.passes.show,
            &world,
            &[output],
            &[&screen.picture],
        );
        if let Some(clock) = &self.clock {
            clock.rest(encoder);
        }
    }
}

fn pictures(device: &g::Device, queue: &g::Queue, pack: &Pack) -> Vec<g::TextureView> {
    let made = pack.pictures.iter().map(|p| {
        let [width, height] = p.size;
        let about = g::TextureDescriptor {
            label: Some(&p.name),
            size: g::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: g::TextureDimension::D2,
            format: if p.color { COLOR } else { PLAIN },
            usage: g::TextureUsages::TEXTURE_BINDING,
            texture_binding_view_dimension: None,
            view_formats: &[],
        };
        view(&device.create_texture_with_data(queue, &about, Default::default(), &p.pixels))
    });
    made.collect()
}
fn bind(
    device: &g::Device,
    layout: &g::BindGroupLayout,
    resources: Vec<(u32, g::BindingResource<'_>)>,
) -> g::BindGroup {
    let entries: Vec<_> = resources
        .into_iter()
        .map(|(binding, resource)| g::BindGroupEntry { binding, resource })
        .collect();
    device.create_bind_group(&g::BindGroupDescriptor {
        label: Some("pass"),
        layout,
        entries: &entries,
    })
}
fn copy(encoder: &mut g::CommandEncoder, a: &g::Texture, b: &g::Texture) {
    encoder.copy_texture_to_texture(a.as_image_copy(), b.as_image_copy(), a.size());
}
type To<'a> = (&'a g::TextureView, bool);
fn begin<'a>(
    encoder: &'a mut g::CommandEncoder,
    to: &[To<'_>],
    depth: Option<g::RenderPassDepthStencilAttachment<'_>>,
) -> g::RenderPass<'a> {
    let color: Vec<_> = to
        .iter()
        .map(|&(view, clear)| {
            Some(g::RenderPassColorAttachment {
                view,
                depth_slice: None,
                resolve_target: None,
                ops: g::Operations {
                    load: if clear {
                        g::LoadOp::Clear(g::Color::TRANSPARENT)
                    } else {
                        g::LoadOp::Load
                    },
                    store: g::StoreOp::Store,
                },
            })
        })
        .collect();
    encoder.begin_render_pass(&g::RenderPassDescriptor {
        label: Some("Sparrow"),
        color_attachments: &color,
        depth_stencil_attachment: depth,
        ..Default::default()
    })
}
fn pass<'a>(
    encoder: &'a mut g::CommandEncoder,
    to: &[To<'_>],
    depth: Option<To<'_>>,
) -> g::RenderPass<'a> {
    let depth = depth.map(|(view, _)| g::RenderPassDepthStencilAttachment {
        view,
        depth_ops: Some(g::Operations {
            load: g::LoadOp::Clear(1.),
            store: g::StoreOp::Store,
        }),
        stencil_ops: None,
    });
    begin(encoder, to, depth)
}
fn kept_depth(view: &g::TextureView) -> g::RenderPassDepthStencilAttachment<'_> {
    g::RenderPassDepthStencilAttachment {
        view,
        depth_ops: Some(g::Operations {
            load: g::LoadOp::Load,
            store: g::StoreOp::Store,
        }),
        stencil_ops: None,
    }
}
fn white_pass<'a>(encoder: &'a mut g::CommandEncoder, to: &g::TextureView) -> g::RenderPass<'a> {
    encoder.begin_render_pass(&g::RenderPassDescriptor {
        label: Some("Sparrow"),
        color_attachments: &[Some(g::RenderPassColorAttachment {
            view: to,
            depth_slice: None,
            resolve_target: None,
            ops: g::Operations {
                load: g::LoadOp::Clear(g::Color::WHITE),
                store: g::StoreOp::Store,
            },
        })],
        ..Default::default()
    })
}
fn white(device: &g::Device, queue: &g::Queue) -> g::TextureView {
    let new = view(&flat(device, [1; 2], LIGHT));
    let mut encoder = device.create_command_encoder(&Default::default());
    drop(white_pass(&mut encoder, &new));
    queue.submit([encoder.finish()]);
    new
}
/// Test against depth that the pass also reads.
fn read_depth_pass<'a>(
    encoder: &'a mut g::CommandEncoder,
    to: &[To<'_>],
    view: &g::TextureView,
) -> g::RenderPass<'a> {
    let depth = g::RenderPassDepthStencilAttachment {
        view,
        depth_ops: None,
        stencil_ops: None,
    };
    begin(encoder, to, Some(depth))
}

/// Whether the card can draw both without a change in between.
fn together(a: &Mesh<'_>, b: &Mesh<'_>) -> bool {
    a.surface == b.surface && a.vertices == b.vertices && a.indices == b.indices
}
/// Put meshes next to each other that go together. Where one is seen through
/// another, their order stays.
fn gather(meshes: &mut [Mesh<'_>]) {
    let clear = |s| matches!(s, Surface::Water | Surface::Ice | Surface::Flames);
    meshes.sort_by(|a, b| {
        let kind = (a.surface as u8).cmp(&(b.surface as u8));
        kind.then_with(|| match clear(a.surface) {
            true => std::cmp::Ordering::Equal,
            false => a.vertices.cmp(b.vertices),
        })
    });
}
struct Run<'a> {
    r: &'a Renderer,
    offsets: &'a g::Buffer,
    /// How the card reads each draw, in the order of the offsets: corners, copies,
    /// first corner, base and place. None if it can't.
    list: Option<g::Buffer>,
    /// Which of the pack's own passes are done in this frame.
    ran: RefCell<Vec<bool>>,
}
impl Run<'_> {
    /// Run the pack's own passes that belong here.
    fn own(
        &self,
        encoder: &mut g::CommandEncoder,
        after: After,
        world: &g::BindGroup,
        [now, was]: [usize; 2],
    ) {
        let screen = self.r.screen.as_ref().unwrap();
        for (i, step) in self.r.pack.steps.iter().enumerate() {
            if step.after != after {
                continue;
            }
            let done = after == After::Finish;
            let picture = if done {
                &screen.picture
            } else {
                &screen.lit_view
            };
            let mut scene = picture;
            if step.replaces {
                // A pass can't read what it draws on.
                scene = match &screen.spare {
                    Some(spare) if done => spare,
                    _ => &screen.behind_view,
                };
                copy(encoder, picture.texture(), scene.texture());
            }
            let reads: Vec<_> = step
                .reads
                .iter()
                .map(|r| match &**r {
                    "depth" => &screen.depth,
                    "colors" => &screen.color,
                    "normals" => &screen.normal,
                    "light_levels" => &screen.level,
                    "matters" => &screen.matter,
                    "last" => &screen.history_view[was],
                    "bloom" => &screen.bloom[0],
                    _ => scene,
                })
                .collect();
            let to = if step.replaces {
                picture
            } else {
                &screen.own[i][now]
            };
            self.screen(encoder, &self.r.passes.own[i], world, &[to], &reads);
            self.ran.borrow_mut()[i] = true;
        }
    }
    /// Pictures of the pack's own that a stage reads. A pass that hasn't run
    /// yet still has its result from the last frame.
    fn brought(&self, stage: &Stage) -> Option<g::BindGroup> {
        let r = self.r;
        let now = (r.count % 2) as usize;
        let steps = r.pack.steps.iter().enumerate().filter(|s| !s.1.replaces);
        let steps: Vec<_> = steps.map(|s| s.0).collect();
        let picture = |&i: &usize| {
            r.pictures.get(i).unwrap_or_else(|| {
                let step = steps[i - r.pictures.len()];
                let turn = if self.ran.borrow()[step] {
                    now
                } else {
                    1 - now
                };
                &r.screen.as_ref().unwrap().own[step][turn]
            })
        };
        let all: Vec<_> = stage.uses.iter().map(picture).collect();
        (!all.is_empty()).then(|| self.group(&stage.pipeline, 2, &all))
    }
    fn start(
        &self,
        pass: &mut g::RenderPass<'_>,
        stage: &Stage,
        world: &g::BindGroup,
        reads: &[&g::TextureView],
    ) {
        pass.set_pipeline(&stage.pipeline);
        pass.set_bind_group(0, world, &[]);
        pass.set_bind_group(1, &self.group(&stage.pipeline, 1, reads), &[]);
        if let Some(brought) = self.brought(stage) {
            pass.set_bind_group(2, &brought, &[]);
        }
    }
    fn group(
        &self,
        pipeline: &g::RenderPipeline,
        index: u32,
        reads: &[&g::TextureView],
    ) -> g::BindGroup {
        let entries: Vec<_> = (0..)
            .zip(reads)
            .map(|(binding, v)| g::BindGroupEntry {
                binding,
                resource: g::BindingResource::TextureView(v),
            })
            .collect();
        self.r.device.create_bind_group(&g::BindGroupDescriptor {
            label: Some("pass"),
            layout: &pipeline.get_bind_group_layout(index),
            entries: &entries,
        })
    }
    fn fill(
        &self,
        pass: &mut g::RenderPass<'_>,
        pipeline: &Stage,
        world: &g::BindGroup,
        reads: &[&g::TextureView],
    ) {
        self.start(pass, pipeline, world, reads);
        pass.draw(0..3, 0..1);
        self.count(1);
    }
    fn screen(
        &self,
        encoder: &mut g::CommandEncoder,
        pipeline: &Stage,
        world: &g::BindGroup,
        to: &[&g::TextureView],
        reads: &[&g::TextureView],
    ) {
        let to: Vec<_> = to.iter().map(|&v| (v, true)).collect();
        self.fill(&mut pass(encoder, &to, None), pipeline, world, reads);
    }
    fn count(&self, triangles: u32) {
        let old = self.r.drawn.get();
        self.r.drawn.set(Drawn {
            draws: old.draws + 1,
            triangles: old.triangles + triangles,
        });
    }
    fn meshes(
        &self,
        pass: &mut g::RenderPass<'_>,
        pipeline: &Stage,
        world: &g::BindGroup,
        meshes: &[Mesh<'_>],
        kind: Surface,
        reads: &[&g::TextureView],
    ) {
        self.meshes_from(pass, pipeline, world, (meshes, 0), kind, reads);
    }
    /// `first` is where the first mesh has its offset.
    fn meshes_from(
        &self,
        pass: &mut g::RenderPass<'_>,
        pipeline: &Stage,
        world: &g::BindGroup,
        (meshes, first): (&[Mesh<'_>], u32),
        kind: Surface,
        reads: &[&g::TextureView],
    ) {
        let tiles = match kind {
            Surface::Block | Surface::Ice | Surface::Glass | Surface::Fire | Surface::Flames => {
                Tiles::Blocks
            }
            Surface::Model | Surface::Glowing => Tiles::Models,
            // Far terrain has no pictures.
            Surface::Lava | Surface::Water | Surface::Far => Tiles::Fluids,
        };
        let mut all = vec![&self.r.tiles[tiles as usize]];
        if kind == Surface::Far {
            all.clear();
        }
        all.extend(reads);
        self.start(pass, pipeline, world, &all);
        pass.set_vertex_buffer(1, self.offsets.slice(..));
        let mut next = first;
        for some in meshes.chunk_by(together) {
            let from = next;
            next += some.len() as u32;
            if some[0].surface != kind {
                continue;
            }
            some.iter().for_each(|m| self.count(m.count / 3));
            pass.set_vertex_buffer(0, some[0].vertices.slice(..));
            if let Some(indices) = some[0].indices {
                pass.set_index_buffer(indices.slice(..), g::IndexFormat::Uint32);
                if let Some(list) = self.list.as_ref().filter(|_| some.len() > 1) {
                    pass.multi_draw_indexed_indirect(list, u64::from(from) * 20, next - from);
                    continue;
                }
            }
            for (i, m) in (from..).zip(some) {
                if m.indices.is_some() {
                    pass.draw_indexed(0..m.count, m.base as i32, i..i + 1);
                } else {
                    pass.draw(m.base..m.base + m.count, i..i + 1);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests;
