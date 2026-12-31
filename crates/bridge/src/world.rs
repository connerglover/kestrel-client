//! Keeps what the game says about its world and has Sparrow's renderer draw it.
use crate::{
    block::Block,
    far::Far,
    hide::{OPEN, Sections, Walk},
    pages::{Pages, Slot},
    share::FORMAT,
    tiles::{Kind, Sprite, Tiles, short},
};
use kestrel_overlay::Options;
use kestrel_render::{
    Birth, Bolt, Camera, Cell, Clock, Drawn, Event, Eye, Fluid, Given, Id, LIGHTS, Light, Mesh,
    Pack, Part as Work, Place, Quad, Reached, Renderer, Scene, Stuff, Surface, Tracer, Wick,
    camera::{moved, times},
    matter,
};
use std::collections::HashMap;
use wgpu::{self as g, util::DeviceExt};

/// Blocks around the player that light can be traced through.
const SIZE: [u32; 3] = [256, if cfg!(feature = "opengl") { 256 } else { 384 }, 256];
/// One corner of the game's block meshes: position, color, place on the sheet
/// and light.
const CORNER: usize = 28;
/// Size of one corner in the renderer's meshes of blocks and of fluids.
const STRIDE: [u64; 2] = [40, 32];

/// What the game drew itself, before Sparrow adds the world. Each has a color
/// and a distance.
pub struct Things {
    pub world: [wgpu::TextureView; 2],
    pub hand: [wgpu::TextureView; 2],
    /// What the hand is made of and its color without light, if the game said.
    pub parts: Option<[wgpu::TextureView; 2]>,
    /// Depth as seen from the sun, if the game drew that.
    pub casts: Option<wgpu::TextureView>,
}

/// Which of the two kinds of corners it has.
fn fluid(surface: Surface) -> usize {
    matches!(surface, Surface::Lava | Surface::Water).into()
}
struct Part {
    surface: Surface,
    slot: Slot,
    /// What rays need to know, on cards that trace them.
    list: Vec<Quad>,
    holes: bool,
    shape: Option<Id>,
    /// Where torches burn, from the corner of the section.
    wicks: Vec<[[f32; 3]; 2]>,
}
impl Part {
    fn mesh<'a>(&self, room: (&'a [Pages; 2], &'a g::Buffer), offset: [f32; 3]) -> Mesh<'a> {
        Mesh {
            surface: self.surface,
            vertices: room.0[fluid(self.surface)].buffer(self.slot.page),
            base: self.slot.start * 4,
            indices: Some(room.1),
            count: self.slot.quads * 6,
            offset,
        }
    }
}
pub struct World {
    device: g::Device,
    queue: g::Queue,
    renderer: Renderer,
    tiles: Tiles,
    /// Meshes by section, for each of the game's four kinds of block mesh.
    sections: Sections<[Vec<Part>; 4]>,
    /// Blocks on their way, such as those a piston pushes, for one frame.
    moving: Vec<([i32; 3], Vec<Part>)>,
    /// The corners of all meshes, of blocks and of fluids.
    pages: [Pages; 2],
    /// Two triangles for every four corners, shared by all meshes.
    corners: g::Buffer,
    most: u32,
    origin: [i32; 2],
    pack: Pack,
    revision: Option<u64>,
    /// Shapes for the card's own ray tracing, while a look asks for them.
    tracer: Option<Tracer>,
    /// Which sides of a section can be seen from each other through it.
    sides: Sections<u64>,
    /// What the eye and the sun reach.
    walks: [Walk; 2],
    /// Leave out what other terrain hides.
    hides: bool,
    /// Sections drawn and sections that others hid in the last frame.
    counts: [u32; 2],
    clock: Clock,
}
/// How the game sees its world in this frame.
pub struct Look {
    projection: [f32; 16],
    view: [f32; 16],
    /// Where the view starts, as whole blocks and the rest.
    feet: [i32; 3],
    rest: [f32; 3],
    /// How far the sun has turned since noon, from 0 to 1.
    sun: f32,
    /// What the eye is in: 1 for water, 2 for lava and 3 for a solid block.
    fluid: i32,
    /// How hard it rains, from 0 to 1.
    rain: f32,
    place: Place,
    /// How far a blinded player sees, or 0.
    blind: f32,
    night_sight: f32,
    /// Blocks being broken, and how far that is from 0 to 9.
    cracks: Vec<([i32; 3], i32)>,
    /// Picture of the held item.
    held: String,
    /// Whether Sparrow draws the falling rain.
    drops: bool,
    /// Glowing creatures and the like, in whole blocks and the rest.
    lights: Vec<([i32; 3], Light)>,
    /// How much of a thunderstorm it is, from 0 to 1.
    storm: f32,
    bolts: Vec<([i32; 3], Bolt)>,
    /// What happened since the last frame.
    births: Vec<Born>,
    /// Burning ends of torches that are items, from the feet.
    torches: Vec<[[f32; 3]; 2]>,
    /// Burning creatures: where their fires are, from the feet, and how large.
    burning: Vec<([f32; 3], f32)>,
    /// Flames that a test adds.
    #[cfg(test)]
    wicks: Vec<([i32; 3], [f32; 3])>,
}
/// Something that happened in the game, for `kestrel_render::particles`.
#[derive(Clone, Copy)]
struct Born {
    birth: Birth,
    cell: [i32; 3],
    /// A place on the sheet of pictures.
    picture: Option<[f32; 2]>,
}
/// By the game's own numbers, then some that only Sparrow has.
fn event(number: i32) -> Option<Event> {
    Some(match number {
        0 => Event::Poof,
        1 => Event::Blast,
        2 => Event::GreatBlast,
        3 => Event::FireworkStar,
        4 => Event::Bubble,
        5 => Event::Splash,
        6 => Event::Wake,
        7 | 8 | 22 => Event::Speck,
        9 => Event::Hit,
        10 => Event::MagicHit,
        11 => Event::Smoke,
        12 => Event::LargeSmoke,
        13 | 14 => Event::Potion,
        15 | 16 => Event::Effect,
        17 => Event::Witch,
        18 => Event::WaterDrip,
        19 => Event::LavaDrip,
        20 => Event::Anger,
        21 => Event::Joy,
        24 => Event::Portal,
        25 => Event::Enchanting,
        26 => Event::Flame,
        27 => Event::LavaPop,
        29 => Event::Steam,
        30 => Event::Redstone,
        31 | 32 => Event::Snow,
        33 => Event::Slime,
        36..=38 => Event::Crumb,
        39 => Event::RainDrop,
        100 => Event::FireworkFlash,
        101 => Event::Footstep,
        102 => Event::Wade,
        _ => return None,
    })
}
fn stuff(number: i32) -> Stuff {
    let all = [
        Stuff::Stone,
        Stuff::Earth,
        Stuff::Sand,
        Stuff::Snow,
        Stuff::Wood,
        Stuff::Metal,
        Stuff::Glass,
        Stuff::Plant,
        Stuff::Cloth,
        Stuff::Water,
    ];
    let place = usize::try_from(number).ok();
    place.and_then(|i| all.get(i)).copied().unwrap_or_default()
}
/// Burning ends of torches: where they are, and where they point times their size.
pub fn ends(block: &mut Block) -> Result<Vec<[[f32; 3]; 2]>, String> {
    let mut all = Vec::new();
    for _ in 0..block.int().unwrap_or(0).clamp(0, 32) {
        let mut three = || Ok::<_, String>([block.num()?, block.num()?, block.num()?]);
        all.push([three()?, three()?]);
    }
    Ok(all)
}
fn births(block: &mut Block) -> Result<Vec<Born>, String> {
    let mut all = Vec::new();
    for _ in 0..block.int().unwrap_or(0).clamp(0, 1024) {
        let (kind, of) = (block.int()?, block.int()?);
        let cell = [block.int()?, block.int()?, block.int()?];
        let mut three = || Ok::<_, String>([block.num()?, block.num()?, block.num()?]);
        let (at, speed, color) = (three()?, three()?, three()?);
        let picture = [block.num()?, block.num()?];
        let Some(event) = event(kind) else { continue };
        let fine = at.iter().chain(&speed).chain(&color).all(|n| n.is_finite());
        if !fine {
            continue;
        }
        all.push(Born {
            birth: Birth {
                event,
                stuff: stuff(of),
                at,
                speed: speed.map(|n| n.clamp(-100., 100.)),
                // The game counts in the numbers that a screen gets.
                color: color.map(|n| n.clamp(0., 1.).powf(2.2)),
                tile: None,
            },
            cell,
            picture: (picture[0] >= 0.).then_some(picture),
        });
    }
    Ok(all)
}
impl Look {
    pub fn read(block: &mut Block) -> Result<Self, String> {
        let mut numbers = [0.; 32];
        for n in &mut numbers {
            *n = block.num()?;
        }
        Ok(Self {
            projection: std::array::from_fn(|i| numbers[i]),
            view: std::array::from_fn(|i| numbers[i + 16]),
            feet: [block.int()?, block.int()?, block.int()?],
            rest: [block.num()?, block.num()?, block.num()?],
            sun: block.num()?,
            fluid: block.int()?,
            rain: block.num()?,
            place: match block.int()? {
                -1 => Place::Nether,
                1 => Place::End,
                _ => Place::Overworld,
            },
            blind: block.num()?.max(0.),
            night_sight: block.num()?.clamp(0., 1.),
            cracks: (0..block.int()?.clamp(0, 8))
                .map(|_| Ok(([block.int()?, block.int()?, block.int()?], block.int()?)))
                .collect::<Result<_, String>>()?,
            held: block.text().unwrap_or_default(),
            // Older recordings end here.
            drops: block.on().unwrap_or(false),
            lights: (0..block.int().unwrap_or(0).clamp(0, LIGHTS as i32))
                .map(|_| {
                    let cell = [block.int()?, block.int()?, block.int()?];
                    let at = [block.num()?, block.num()?, block.num()?];
                    let reach = block.num()?;
                    let color = [block.num()?, block.num()?, block.num()?];
                    let toward = [block.num()?, block.num()?, block.num()?];
                    let light = Light {
                        at,
                        reach,
                        color,
                        toward,
                    };
                    Ok((cell, light))
                })
                .collect::<Result<_, String>>()?,
            storm: block.num().unwrap_or(0.),
            bolts: (0..block.int().unwrap_or(0).clamp(0, 8))
                .map(|_| {
                    let cell = [block.int()?, block.int()?, block.int()?];
                    let at = [block.num()?, block.num()?, block.num()?];
                    let (age, seed) = (block.num()?, block.int()? as u32);
                    Ok((cell, Bolt { at, age, seed }))
                })
                .collect::<Result<_, String>>()?,
            births: births(block)?,
            torches: ends(block)?,
            burning: (0..block.int().unwrap_or(0).clamp(0, 128))
                .map(|_| {
                    let at = [block.num()?, block.num()?, block.num()?];
                    Ok((at, block.num()?.clamp(0.1, 20.)))
                })
                .collect::<Result<_, String>>()?,
            #[cfg(test)]
            wicks: Vec::new(),
        })
    }
    /// Try other weather than was recorded: rain, thunder, and the age of a bolt
    /// so many blocks away in x and z.
    #[cfg(test)]
    pub fn weather(&mut self, [rain, storm, age, x, z]: [f32; 5]) {
        (self.rain, self.storm, self.drops) = (rain, storm, rain > 0.);
        self.bolts.clear();
        if age >= 0. {
            let bolt = Bolt {
                at: [x, 0., z],
                age,
                seed: 7,
            };
            self.bolts = vec![([self.feet[0], 64, self.feet[2]], bolt)];
        }
    }
    /// Look another way, in degrees, with the sun that far around since noon.
    #[cfg(test)]
    pub fn turn(&mut self, yaw: f32, pitch: f32, sun: f32) {
        let v = &self.view;
        let eye: [f32; 3] =
            std::array::from_fn(|i| -(0..3).map(|r| v[i * 4 + r] * v[12 + r]).sum::<f32>());
        let ((a, b), (c, d)) = (yaw.to_radians().sin_cos(), pitch.to_radians().sin_cos());
        let rows = [[-b, 0., -a], [-a * c, d, b * c], [a * d, c, -b * d]];
        for (r, row) in rows.iter().enumerate() {
            for (i, v) in row.iter().enumerate() {
                self.view[i * 4 + r] = *v;
            }
            self.view[12 + r] = -(0..3).map(|i| row[i] * eye[i]).sum::<f32>();
        }
        self.sun = sun;
    }
    /// Nothing new happened, as in every frame but the one it was told in.
    #[cfg(test)]
    pub fn quiet(&mut self) {
        self.births.clear();
    }
    /// Let something happen in front of the eye: the game's number for it, what
    /// breaks, how far ahead, to the right and up, its speed, and its color.
    #[cfg(test)]
    pub fn happen(&mut self, n: &[f32], picture: Option<[f32; 2]>) {
        let v = &self.view;
        let (side, up, back) = ([v[0], v[4], v[8]], [v[1], v[5], v[9]], [v[2], v[6], v[10]]);
        // The view starts at the feet.
        let eye: [f32; 3] =
            std::array::from_fn(|i| -(side[i] * v[12] + up[i] * v[13] + back[i] * v[14]));
        let flat = back[0].hypot(back[2]).max(0.01);
        let ahead = [-back[0] / flat, 0., -back[2] / flat];
        let at = std::array::from_fn(|i| {
            // The last number says how far they are apart.
            let seed = (self.births.len() * 3 + i) as f32 * 12.9898 + n[2];
            let apart = (seed.sin() * 43758.547).fract() * n.get(11).unwrap_or(&0.);
            self.rest[i] + eye[i] + ahead[i] * n[2] + side[i] * n[3] + [0., n[4], 0.][i] + apart
        });
        let Some(event) = event(n[0] as i32) else {
            return;
        };
        if event == Event::Flame && n[5..8] == [0.; 3] {
            self.wicks.push((self.feet, at));
            return;
        }
        self.births.push(Born {
            birth: Birth {
                event,
                stuff: stuff(n[1] as i32),
                at,
                speed: [n[5], n[6], n[7]],
                color: [n[8], n[9], n[10]],
                tile: None,
            },
            cell: self.feet,
            picture,
        });
    }
    /// What turns the game's depth into blocks.
    pub fn depth(&self) -> [f32; 2] {
        [self.projection[10], self.projection[14]]
    }
    /// Where the game draws from, seen from the loaded corner.
    fn from(&self, origin: [i32; 2]) -> [f32; 3] {
        let [x, z] = origin;
        let from = [self.feet[0] - x, self.feet[1], self.feet[2] - z];
        std::array::from_fn(|i| from[i] as f32 + self.rest[i])
    }
    fn toward_sun(&self) -> [f32; 3] {
        let (s, c) = (self.sun * std::f32::consts::TAU).sin_cos();
        [-s, c, 0.]
    }
    fn camera(&self, origin: [i32; 2]) -> Camera {
        let mut m: [[f32; 4]; 4] =
            std::array::from_fn(|c| std::array::from_fn(|r| self.view[c * 4 + r]));
        // The game draws around the player. Sparrow draws from the loaded corner.
        let from = self.from(origin);
        let [x, y, z, last] = &mut m;
        for (r, out) in last.iter_mut().enumerate() {
            *out -= x[r] * from[0] + y[r] * from[1] + z[r] * from[2];
        }
        Camera::of_game(m, [self.projection[0], self.projection[5]])
    }
}

/// Both light levels in one number, as `surface.wgsl` reads them. They come in
/// sixteenths of a level, up to 240.
fn packed(lamp: f32, sky: f32) -> f32 {
    -1. - sky / 16. - 16. * lamp
}

struct Made {
    surface: Surface,
    bytes: Vec<u8>,
    quads: u32,
    list: Vec<Quad>,
    wicks: Vec<[[f32; 3]; 2]>,
}
/// The same corners for rays.
fn traced(
    tile: u32,
    glow: f32,
    at: [[f32; 3]; 4],
    color: [f32; 3],
    level: [f32; 2],
    uv: [[f32; 2]; 4],
) -> Quad {
    let from = |i: usize| [0, 1, 2].map(|a| at[i][a] - at[0][a]);
    let (a, b) = (from(1), from(2));
    let n = [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ];
    let long = n.iter().map(|v| v * v).sum::<f32>().sqrt().max(1e-9);
    let n = n.map(|v| v / long);
    // The game's fixed shade per side goes, and only real tints stay.
    let side = match n.map(|v| v.abs() > 0.95) {
        [_, true, _] if n[1] < 0. => 0.5,
        [_, _, true] => 0.8,
        [true, ..] => 0.6,
        _ => 1.,
    };
    let tone = color.map(|c| (c / side).min(1.));
    let high = tone.iter().copied().fold(0., f32::max);
    let low = tone.iter().copied().fold(1., f32::min);
    let tint = if high - low < 0.03 { [1.; 3] } else { tone };
    Quad::new(tile, glow, tint, n, level, uv)
}

/// Whether a picture runs with the horizontal direction that `rays.wgsl` works
/// out for its side, or against it.
fn along(at: [[f32; 3]; 4], uv: [[f32; 2]; 4]) -> i32 {
    let from = |i: usize| [0, 1, 2].map(|a| at[i][a] - at[0][a]);
    let (a, b) = (from(1), from(2));
    let n = [a[1] * b[2] - a[2] * b[1], 0., a[0] * b[1] - a[1] * b[0]];
    // Straight up times the direction that the side faces.
    let side = [n[2], -n[0]];
    let mid = [0, 1, 2].map(|k| (0..4).map(|i| at[i][k]).sum::<f32>() / 4.);
    let half = (0..4).map(|i| uv[i][0]).sum::<f32>() / 4.;
    let sum: f32 = (0..4)
        .map(|i| {
            let along = side[0] * (at[i][0] - mid[0]) + side[1] * (at[i][2] - mid[2]);
            along * (uv[i][0] - half)
        })
        .sum();
    if sum < 0. { -1 } else { 1 }
}

/// The parts of a quad's four corners that fluids and fire are worked out from.
type Corners = [[f32; 3]; 4];
fn corners_of(quad: &[u8; CORNER * 4]) -> Corners {
    std::array::from_fn(|c| {
        std::array::from_fn(|i| {
            let at = c * CORNER + i * 4;
            f32::from_ne_bytes([quad[at], quad[at + 1], quad[at + 2], quad[at + 3]])
        })
    })
}
fn middle(at: &Corners) -> [f32; 3] {
    [0, 1, 2].map(|i| at.iter().map(|p| p[i]).sum::<f32>() / 4.)
}
/// A point of a mesh, exact enough to find the same corner again.
fn point(p: [f32; 3]) -> [i32; 3] {
    p.map(|n| (n * 64.).round() as i32)
}
/// Which way the top of a fluid leans, at every corner of a mesh. Corners that
/// several blocks share get the average, so the flow turns without a seam.
fn slopes(quads: &[Corners]) -> HashMap<[i32; 3], [f32; 3]> {
    let mut all: HashMap<_, [f32; 3]> = HashMap::new();
    for at in quads {
        let mid = middle(at);
        let mut lean = [0.; 2];
        let mut area = [0.; 2];
        for p in at {
            for (k, axis) in [0, 2].into_iter().enumerate() {
                let by = p[axis] - mid[axis];
                lean[k] += by * (p[1] - mid[1]);
                area[k] += by * by;
            }
        }
        if area.iter().any(|a| *a < 0.1) {
            continue; // a side
        }
        for p in at {
            let sum = all.entry(point(*p)).or_default();
            sum[0] -= lean[0] / area[0];
            sum[1] -= lean[1] / area[1];
            sum[2] += 1.;
        }
    }
    all
}
/// What `fluids.wgsl` reads next to the light of a corner: how high the fluid
/// is there, and its flow.
fn body(at: &Corners, corner: usize, slopes: &HashMap<[i32; 3], [f32; 3]>) -> u32 {
    let own = at[corner];
    let same = |p: &&[f32; 3]| (p[0] - own[0]).abs() + (p[2] - own[2]).abs() < 1e-3;
    let above = at.iter().filter(same);
    let top = above.fold(own, |a, b| if b[1] > a[1] { *b } else { a });
    let floor = (middle(at)[1] - 5e-4).floor();
    let high = ((top[1] - floor).clamp(0.01, 1.) * 250.).round() as u32;
    let [x, z] = slopes
        .get(&point(top))
        .map_or([0.; 2], |s| [s[0] / s[2], s[1] / s[2]]);
    let signed = |v: f32| u32::from((v.clamp(-1., 1.) * 127.).round() as i8 as u8);
    high << 8 | signed(x) << 16 | signed(z) << 24
}
/// Boxes for `fire.wgsl`, from the sides that the game draws for each fire, and whether
/// it is one of souls.
fn flames(quads: &[(Corners, bool)], light: f32) -> Option<Made> {
    let mut cells: std::collections::BTreeMap<[i32; 3], (u32, bool)> = Default::default();
    for (at, soul) in quads {
        let mid = middle(at);
        // Flames are taller than their block and lean out of it at the top.
        let low = at.iter().map(|p| p[1]).fold(f32::MAX, f32::min);
        let high = at.iter().map(|p| p[1]).fold(f32::MIN, f32::max);
        let cell = [mid[0], low + 0.1, mid[2]].map(|n| n.floor() as i32);
        let near = |axis: usize, side: f32| {
            let edge = cell[axis] as f32 + side;
            at.iter().all(|p| (p[axis] - edge).abs() < 0.1)
        };
        let on = [(0, 0.), (0, 1.), (2, 0.), (2, 1.)];
        let wall = on.iter().position(|&(axis, side)| near(axis, side));
        let side = match wall {
            Some(i) if high - low > 1. => 2 << i,
            _ if high - low < 0.7 => 32,
            _ => 1,
        };
        let one = cells.entry(cell).or_default();
        *one = (one.0 | side, *soul);
    }
    let mut bytes = Vec::with_capacity(cells.len() * 24 * STRIDE[0] as usize);
    for (cell, (sides, soul)) in &cells {
        let corner = cell.map(|n| n as f32);
        for side in 0..6 {
            let (axis, high) = (side / 2, side % 2);
            for turn in 0..4 {
                // Around the side, the other way for the opposite one.
                let turn = if high == 1 { turn } else { 3 - turn };
                let (u, v) = [(0, 0), (1, 0), (1, 1), (0, 1)][turn];
                let mut p = [0; 3];
                p[axis] = high;
                p[(axis + 1) % 3] = u;
                p[(axis + 2) % 3] = v;
                let size = [1., 1.6, 1.];
                for i in 0..3 {
                    bytes.extend((corner[i] + p[i] as f32 * size[i]).to_ne_bytes());
                }
                for n in [*sides as f32, f32::from(u8::from(*soul))] {
                    bytes.extend(n.to_ne_bytes());
                }
                bytes.extend(0_u32.to_ne_bytes());
                for n in corner.into_iter().chain([light]) {
                    bytes.extend(n.to_ne_bytes());
                }
            }
        }
    }
    (!cells.is_empty()).then(|| Made {
        surface: Surface::Flames,
        bytes,
        quads: cells.len() as u32 * 6,
        list: Vec::new(),
        wicks: Vec::new(),
    })
}

fn corners_uv(quad: &[u8; CORNER * 4]) -> [[f32; 2]; 4] {
    std::array::from_fn(|c| {
        [16, 20].map(|i| {
            let i = c * CORNER + i;
            f32::from_ne_bytes([quad[i], quad[i + 1], quad[i + 2], quad[i + 3]])
        })
    })
}
/// Only for looks without realistic flames, and only for those with them.
/// `common.wgsl` has the same numbers.
const PAINTED: u32 = 1 << 30;
const BURNT: u32 = 1 << 31;
/// Where the painted flame of a torch ends on its picture, from the top, and
/// how tall it is.
const FLAME_ENDS: f32 = 8. / 16.;
const FLAME: f32 = 2. / 16.;
type Piece = ([u8; CORNER * 4], u32, Option<[[f32; 3]; 2]>);
/// Split the painted flame off a torch, so that a real one can take its place.
fn head(tiles: &Tiles, quad: &[u8; CORNER * 4]) -> Vec<Piece> {
    let (at, uv) = (corners_of(quad), corners_uv(quad));
    let mid = [0, 1].map(|i| uv.iter().map(|p| p[i]).sum::<f32>() / 4.);
    let tile = tiles.find(mid);
    let on = uv.map(|p| tile.place(p));
    let with = |at: Corners, uv: [[f32; 2]; 4]| {
        let mut out = *quad;
        for c in 0..4 {
            let start = c * CORNER;
            for (i, n) in at[c].into_iter().enumerate() {
                out[start + i * 4..][..4].copy_from_slice(&n.to_ne_bytes());
            }
            for (i, n) in uv[c].into_iter().enumerate() {
                out[start + 16 + i * 4..][..4].copy_from_slice(&n.to_ne_bytes());
            }
        }
        out
    };
    let (low, high) = on
        .iter()
        .fold((1_f32, 0_f32), |(l, h), p| (l.min(p[1]), h.max(p[1])));
    if low > FLAME_ENDS - 0.01 {
        return vec![(*quad, 0, None)]; // the bottom
    }
    if high > FLAME_ENDS + 0.01 {
        // A side. Its corners come in pairs, one above the other.
        let cut = |top: bool| {
            let (mut to, mut picture) = (at, uv);
            for c in 0..4 {
                if (on[c][1] < FLAME_ENDS) == top {
                    continue;
                }
                let other = [(c + 1) % 4, (c + 3) % 4]
                    .into_iter()
                    .max_by(|a, b| {
                        let far = |i: usize| (on[i][1] - on[c][1]).abs();
                        far(*a).total_cmp(&far(*b))
                    })
                    .unwrap_or(c);
                let t = (FLAME_ENDS - on[c][1]) / (on[other][1] - on[c][1]);
                to[c] = [0, 1, 2].map(|i| at[c][i] + (at[other][i] - at[c][i]) * t);
                picture[c] = [0, 1].map(|i| uv[c][i] + (uv[other][i] - uv[c][i]) * t);
            }
            with(to, picture)
        };
        return vec![(cut(false), 0, None), (cut(true), PAINTED, None)];
    }
    // The top. Without the flame it is the wood below.
    let from = |i: usize| [0, 1, 2].map(|a| at[i][a] - at[0][a]);
    let (a, b) = (from(1), from(2));
    let n = [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ];
    let long = n.iter().map(|v| v * v).sum::<f32>().sqrt().max(1e-9);
    let up = n.map(|v| v / long * n[1].signum());
    let down = up.map(|v| -v * FLAME);
    let lower = at.map(|p| [0, 1, 2].map(|i| p[i] + down[i]));
    let size = (high - low).max(1e-6);
    let top = uv.iter().map(|p| p[1]).fold(f32::MAX, f32::min);
    let tall = uv.iter().map(|p| p[1]).fold(f32::MIN, f32::max) - top;
    let wood = uv.map(|p| [p[0], p[1] + tall * FLAME / size]);
    vec![
        (*quad, PAINTED, None),
        (with(lower, wood), BURNT, Some([middle(&lower), up])),
    ]
}

/// Turn one of the game's block meshes into the renderer's, by surface.
fn convert(tiles: &Tiles, layer: usize, data: &[u8], rays: bool) -> Vec<Made> {
    let mut made: Vec<Made> = Vec::new();
    let quads = data.as_chunks::<{ CORNER * 4 }>().0;
    let tile = |quad: &[u8; CORNER * 4]| {
        let num =
            |at: usize| f32::from_ne_bytes([quad[at], quad[at + 1], quad[at + 2], quad[at + 3]]);
        let mid = [16, 20].map(|i| (0..4).map(|c| num(c * CORNER + i)).sum::<f32>() / 4.);
        tiles.find(mid)
    };
    let of = |wanted: &[Kind]| -> Vec<Corners> {
        let some = quads.iter().filter(|q| wanted.contains(&tile(q).kind));
        some.map(corners_of).collect()
    };
    let slopes = slopes(&of(&[Kind::Water, Kind::Lava]));
    let fires = quads.iter().map(|q| (q, tile(q)));
    let fires = fires.filter(|(_, t)| t.kind == Kind::Fire);
    let fires: Vec<_> = fires
        .map(|(q, t)| (corners_of(q), tiles.soul(t.layer)))
        .collect();
    made.extend(flames(&fires, packed(240., 0.)));
    let torch = tiles.number("minecraft:blocks/torch_on");
    let pieces = quads.iter().flat_map(|quad| {
        let burns = torch.is_some_and(|t| {
            let uv = corners_uv(quad);
            let mid = [0, 1].map(|i| uv.iter().map(|p| p[i]).sum::<f32>() / 4.);
            tiles.find(mid).layer == t
        });
        if burns {
            head(tiles, quad)
        } else {
            vec![(*quad, 0, None)]
        }
    });
    for (quad, when, wick) in pieces {
        let quad = &quad;
        let num = |corner: usize, at: usize| {
            let i = corner * CORNER + at;
            f32::from_ne_bytes([quad[i], quad[i + 1], quad[i + 2], quad[i + 3]])
        };
        let uv = |c: usize| [num(c, 16), num(c, 20)];
        let mid = [0, 1].map(|i| (0..4).map(|c| uv(c)[i]).sum::<f32>() / 4.);
        let tile = tiles.find(mid);
        let surface = match (layer, tile.kind) {
            // Also what is in a cauldron.
            (_, Kind::Water) => Surface::Water,
            (3, _) => Surface::Ice,
            (_, Kind::Lava) => Surface::Lava,
            (_, Kind::Fire) => Surface::Fire,
            (_, Kind::Glass) => Surface::Glass,
            _ => Surface::Block,
        };
        let at = made.iter().position(|m| m.surface == surface);
        let at = at.unwrap_or_else(|| {
            made.push(Made {
                surface,
                bytes: Vec::with_capacity(data.len() * 3 / 2),
                quads: 0,
                list: Vec::new(),
                wicks: Vec::new(),
            });
            made.len() - 1
        });
        let part = &mut made[at];
        part.quads += 1;
        part.wicks.extend(wick);
        if rays && surface != Surface::Water {
            let shorts = |c: usize, at: usize| {
                let i = c * CORNER + at;
                f32::from(u16::from_ne_bytes([quad[i], quad[i + 1]])).min(240.) / 240.
            };
            let level = [26, 24].map(|at| (0..4).map(|c| shorts(c, at)).sum::<f32>() / 4.);
            let color = [12, 13, 14].map(|i| f32::from(quad[i]) / 255.);
            let at = [0, 1, 2, 3].map(|c| [0, 4, 8].map(|i| num(c, i)));
            let place = [0, 1, 2, 3].map(|c| tile.place(uv(c)));
            let lava = surface == Surface::Lava;
            let glow = if lava { 9. } else { tiles.glow(tile.layer) };
            let quad = traced(tile.layer, glow, at, color, level, place);
            let quad = match (surface, tile.kind) {
                (Surface::Ice | Surface::Glass, _) => quad.clear(),
                (_, Kind::Plant) => quad.swaying(along(at, place)),
                (_, Kind::Leaves) => quad.swaying(2 * along(at, place)),
                _ => quad,
            };
            part.list.push(quad);
        }
        let out = &mut part.bytes;
        for c in 0..4 {
            let start = c * CORNER;
            let color = [quad[start + 12], quad[start + 13], quad[start + 14]];
            let light = |at: usize| {
                let i = start + at;
                f32::from(u16::from_ne_bytes([quad[i], quad[i + 1]])).min(240.)
            };
            // Sixteen steps per level, so corners can blend smoothly.
            let (lamp, sky) = (light(24), light(26));
            out.extend_from_slice(&quad[start..start + 12]);
            for n in tile.place(uv(c)) {
                out.extend(n.to_ne_bytes());
            }
            out.extend((tile.layer | when).to_ne_bytes());
            if matches!(surface, Surface::Water | Surface::Lava) {
                out.extend([color[0], color[1], color[2], 255]);
                let level = (sky / 16.).round() as u32 * 16 + (lamp / 16.).round() as u32;
                out.extend((level | body(&corners_of(quad), c, &slopes)).to_ne_bytes());
            } else {
                for n in color {
                    out.extend((f32::from(n) / 255.).to_ne_bytes());
                }
                out.extend(packed(lamp, sky).to_ne_bytes());
            }
        }
    }
    made
}

pub fn corners(device: &g::Device, quads: u32) -> g::Buffer {
    let list: Vec<u32> = (0..quads)
        .flat_map(|q| [0, 1, 2, 0, 2, 3].map(|i| q * 4 + i))
        .collect();
    let bytes: Vec<u8> = list.iter().flat_map(|n| n.to_ne_bytes()).collect();
    device.create_buffer_init(&g::util::BufferInitDescriptor {
        label: Some("corners"),
        contents: &bytes,
        usage: g::BufferUsages::INDEX | traceable(device),
    })
}

/// Rays read the same buffers, on cards that trace them.
fn traceable(device: &g::Device) -> g::BufferUsages {
    if device.features().contains(kestrel_render::RAYS) {
        g::BufferUsages::BLAS_INPUT
    } else {
        g::BufferUsages::empty()
    }
}
fn forget(tracer: &mut Option<Tracer>, pages: &mut [Pages; 2], parts: &mut Vec<Part>) {
    for part in parts.drain(..) {
        pages[fluid(part.surface)].drop(part.slot);
        if let (Some(tracer), Some(id)) = (tracer.as_mut(), part.shape) {
            tracer.remove(id);
        }
    }
}

/// Whether any of a box could be in the sun's picture, where all lines are parallel.
fn casts(to_sun: &[[f32; 4]; 4], low: [f32; 3], high: [f32; 3]) -> bool {
    [(-1., 1.), (-1., 1.), (0., 1.)]
        .iter()
        .enumerate()
        .all(|(r, (from, to))| {
            let (mut least, mut most) = (to_sun[3][r], to_sun[3][r]);
            for c in 0..3 {
                let (a, b) = (to_sun[c][r] * low[c], to_sun[c][r] * high[c]);
                least += a.min(b);
                most += a.max(b);
            }
            most >= *from && least <= *to
        })
}
/// Whether any of a box could be in the picture.
pub fn seen(to_clip: &[[f32; 4]; 4], low: [f32; 3], high: [f32; 3]) -> bool {
    // Left, right, bottom, top and behind. A box is out if even its best corner is.
    let edges = to_clip.map(|[x, y, _, w]| [x + w, w - x, y + w, w - y, w]);
    (0..5).all(|e| {
        let best = |c: usize| (edges[c][e] * low[c]).max(edges[c][e] * high[c]);
        best(0) + best(1) + best(2) + edges[3][e] >= 0.
    })
}

/// The room that a section takes. Plants and fluids reach slightly past it.
pub fn around(corner: [f32; 3]) -> ([f32; 3], [f32; 3]) {
    (corner.map(|n| n - 1.), corner.map(|n| n + 17.))
}

pub fn count(n: i32) -> Result<u32, String> {
    u32::try_from(n).map_err(|_| "A size was negative.".into())
}

fn shape(tracer: &mut Option<Tracer>, pages: &[Pages; 2], at: [i32; 3], part: &mut Part) {
    // Rays hit the game's own shape of a fire.
    if let Some(tracer) = tracer.as_mut().filter(|_| part.surface != Surface::Flames) {
        let (kind, corner) = (fluid(part.surface), at.map(|n| n * 16));
        part.shape = tracer.add(
            corner,
            (pages[kind].buffer(part.slot.page), part.slot.start * 4),
            STRIDE[kind],
            &part.list,
            part.holes,
            match part.surface {
                Surface::Ice | Surface::Glass => Reached::Clear,
                Surface::Fire => Reached::Fire,
                _ => Reached::Solid,
            },
        );
    }
}

impl World {
    pub fn read_tiles(
        device: &g::Device,
        queue: &g::Queue,
        block: &mut Block,
        pixels: &[u8],
    ) -> Result<Tiles, String> {
        let sheet = [count(block.int()?)?, count(block.int()?)?];
        let mut sprites = Vec::new();
        for _ in 0..block.int()?.clamp(0, 65535) {
            sprites.push(Sprite {
                name: block.text()?,
                at: [count(block.int()?)?, count(block.int()?)?],
                size: [count(block.int()?)?, count(block.int()?)?],
            });
        }
        Tiles::new(device, queue, sheet, pixels, sprites)
    }

    /// Reads the block pictures and each block's average color.
    pub fn open(
        device: &g::Device,
        queue: &g::Queue,
        options: &Options,
        block: &mut Block,
        pixels: &[u8],
        clock: Clock,
    ) -> Result<Self, String> {
        let mut colors = Vec::with_capacity(256);
        for _ in 0..256 {
            let [solid, r, g, b] = block.int()?.to_be_bytes();
            colors.push(([r, g, b].map(|n| f32::from(n) / 255.), solid != 0));
        }
        let mut tiles = Self::read_tiles(device, queue, block, pixels)?;
        tiles.dress(queue, &options.pack().rules);
        let views = [(); 3].map(|()| tiles.view.clone());
        let pack = options.pack().clone();
        let own = pack.clone();
        let mut renderer =
            Renderer::sized(device, queue, FORMAT, own, views, colors, tiles.leafy, SIZE)?;
        renderer.set_maps(Some(tiles.maps()));
        renderer.set_sheet(tiles.cells(device, queue));
        renderer.fire(tiles.fire());
        renderer.time(clock.clone());
        let most = Far::QUADS;
        Ok(Self {
            pages: STRIDE.map(|s| Pages::new(device, queue, s * 4, traceable(device))),
            corners: corners(device, most),
            device: device.clone(),
            queue: queue.clone(),
            renderer,
            tiles,
            sections: Sections::default(),
            moving: Vec::new(),
            most,
            origin: [0; 2],
            pack,
            revision: None,
            tracer: None,
            sides: Sections::default(),
            walks: Default::default(),
            hides: true,
            counts: [0; 2],
            clock,
        })
    }

    /// Follow the player's choices. A pack that doesn't work is reported once.
    pub fn settle(&mut self, options: &Options) -> Option<String> {
        if self.revision == Some(options.revision) && self.pack == *options.pack() {
            return None;
        }
        self.revision = Some(options.revision);
        self.hides = options.on("skip_hidden");
        let mut problem = None;
        if self.pack != *options.pack() {
            let rules = &options.pack().rules;
            if self.pack.rules != *rules {
                self.tiles.dress(&self.queue, rules);
            }
            self.pack = options.pack().clone();
            problem = self.renderer.set_pack(self.pack.clone()).err();
        }
        self.renderer.set(options.look());
        let wanted = self.renderer.traces() && self.renderer.setting("rays") > 0.;
        if wanted != self.tracer.is_some() {
            self.tracer = None;
            if wanted {
                self.tracer = Tracer::new(&self.device, &self.queue);
            }
            for (_, mut parts) in self.moving.drain(..) {
                forget(&mut None, &mut self.pages, &mut parts);
            }
            for (at, parts) in &mut self.sections {
                for part in parts.iter_mut().flatten() {
                    part.shape = None;
                    shape(&mut self.tracer, &self.pages, *at, part);
                }
            }
        }
        problem
    }

    /// Read the options again even if they look unchanged.
    #[cfg(test)]
    pub fn again(&mut self) {
        self.revision = None;
        self.renderer.forget();
    }

    /// Sections drawn and hidden, and how much was drawn, in the last frame.
    pub fn counts(&self) -> ([u32; 2], Drawn) {
        (self.counts, self.renderer.drawn())
    }

    /// The middle of a picture on the sheet.
    #[cfg(test)]
    pub fn picture(&self, name: &str) -> Option<[f32; 2]> {
        self.tiles.middle(name)
    }

    /// Take in a list of changes to the world.
    pub fn feed(&mut self, block: &mut Block) -> Result<(), String> {
        loop {
            match block.int()? {
                0 => return Ok(()),
                kind @ (1 | 2) => {
                    let at = [block.int()?, block.int()?, block.int()?];
                    let cells = if kind == 1 {
                        let (ids, light) = block.bytes(12288)?.split_at(8192);
                        let (lamp, sky) = light.split_at(2048);
                        let half = |list: &[u8], i: usize| list[i / 2] >> (i % 2 * 4) & 15;
                        std::array::from_fn(|i| Cell {
                            id: (u16::from_ne_bytes([ids[i * 2], ids[i * 2 + 1]]) >> 4) as u8,
                            sky: half(sky, i),
                            lamp: half(lamp, i),
                        })
                    } else {
                        let sky = block.int()?.clamp(0, 15) as u8;
                        [Cell {
                            sky,
                            ..Default::default()
                        }; 4096]
                    };
                    let corner = [
                        at[0] * 16 - self.origin[0],
                        at[1] * 16,
                        at[2] * 16 - self.origin[1],
                    ];
                    if let [Ok(x), Ok(y), Ok(z)] = corner.map(u32::try_from) {
                        self.renderer.section([x, y, z], &cells);
                    }
                }
                3 => {
                    let name = block.text()?;
                    let size = [count(block.int()?)?, count(block.int()?)?];
                    let length = size[0].saturating_mul(size[1]).saturating_mul(4);
                    let pixels = block.bytes(length as usize)?;
                    self.tiles.animate(&self.queue, &name, size, pixels);
                }
                4 => {
                    let at = [block.int()?, block.int()?, block.int()?];
                    for mut parts in self.sections.remove(&at).into_iter().flatten() {
                        forget(&mut self.tracer, &mut self.pages, &mut parts);
                    }
                    self.sides.remove(&at);
                }
                5 => {
                    let at = [block.int()?, block.int()?, block.int()?];
                    let used = block.int()?;
                    if let Some(parts) = self.sections.get_mut(&at) {
                        for (i, part) in parts.iter_mut().enumerate() {
                            if used >> i & 1 == 0 {
                                forget(&mut self.tracer, &mut self.pages, part);
                            }
                        }
                        // Every frame goes through all sections, and most of a tall world is air.
                        if parts.iter().all(Vec::is_empty) {
                            self.sections.remove(&at);
                        }
                    }
                }
                6 => {
                    self.sides.clear();
                    for mut parts in self.sections.drain().flat_map(|s| s.1) {
                        forget(&mut self.tracer, &mut self.pages, &mut parts);
                    }
                }
                7 => {
                    let to = [block.int()? * 16, block.int()? * 16];
                    let by = [0, 1].map(|i| to[i].saturating_sub(self.origin[i]));
                    if by != [0; 2] {
                        self.renderer.shift(by);
                        self.origin = to;
                    }
                }
                8 => {
                    let name = block.text()?;
                    let shine = block.on()?;
                    let size = [count(block.int()?)?, count(block.int()?)?];
                    let length = size[0].saturating_mul(size[1]).saturating_mul(4);
                    let pixels = block.bytes(length as usize)?;
                    self.tiles.give(&self.queue, &name, shine, size, pixels);
                }
                9 => {
                    for (_, mut parts) in self.moving.drain(..) {
                        forget(&mut self.tracer, &mut self.pages, &mut parts);
                    }
                }
                // Older recordings don't have this one.
                10 => {
                    let at = [block.int()?, block.int()?, block.int()?];
                    let (low, high) = (block.int()? as u32, block.int()? as u32);
                    let sides = u64::from(high) << 32 | u64::from(low);
                    self.sides.insert(at, sides & OPEN);
                }
                other => return Err(format!("Unknown change {other}.")),
            }
        }
    }

    /// `layer` is one of the game's four, plus four for blocks on their way.
    pub fn mesh(&mut self, at: [i32; 3], layer: usize, data: &[u8]) {
        let (moves, layer) = (layer > 3, layer % 4);
        let made = convert(&self.tiles, layer, data, self.renderer.traces());
        let mut parts: Vec<_> = made
            .into_iter()
            .filter_map(|m| {
                Some(Part {
                    surface: m.surface,
                    slot: self.pages[fluid(m.surface)].put(&m.bytes)?,
                    list: m.list,
                    wicks: m.wicks,
                    // The first kind of mesh is whole blocks.
                    holes: layer > 0,
                    shape: None,
                })
            })
            .collect();
        let largest = parts.iter().map(|p| p.slot.quads).max().unwrap_or(0);
        if largest > self.most {
            self.most = largest.next_power_of_two();
            self.corners = corners(&self.device, self.most);
        }
        for part in &mut parts {
            shape(&mut self.tracer, &self.pages, at, part);
        }
        if moves {
            self.moving.push((at, parts));
            return;
        }
        // Until the game says what the new blocks hide, they hide nothing. Water
        // is also sorted again without any change.
        if layer < 3 {
            self.sides.remove(&at);
        }
        let section = self.sections.entry(at).or_default();
        if let Some(place) = section.get_mut(layer) {
            forget(&mut self.tracer, &mut self.pages, place);
            *place = parts;
        }
    }

    fn given(&self, look: &Look) -> Given {
        let cracks = look.cracks.iter().filter_map(|&([x, y, z], stage)| {
            let name = format!("minecraft:blocks/destroy_stage_{stage}");
            let cell = [x - self.origin[0], y, z - self.origin[1]];
            Some((cell, self.tiles.number(&name)?))
        });
        let lights = look.lights.iter().map(|(cell, light)| {
            let corner = [self.origin[0], 0, self.origin[1]];
            let at = [0, 1, 2].map(|i| (cell[i] - corner[i]) as f32 + light.at[i]);
            Light { at, ..*light }
        });
        let bolts = look.bolts.iter().map(|(cell, bolt)| {
            let corner = [self.origin[0], 0, self.origin[1]];
            let at = [0, 1, 2].map(|i| (cell[i] - corner[i]) as f32 + bolt.at[i]);
            Bolt { at, ..*bolt }
        });
        Given {
            storm: look.storm,
            bolts: bolts.collect(),
            drops: look.drops,
            lights: lights.collect(),
            camera: Some(look.camera(self.origin)),
            place: look.place,
            rain: look.rain,
            night_sight: look.night_sight,
            blind: look.blind,
            cracks: cracks.collect(),
            held: Some(matter::held(&self.pack.rules.of(short(&look.held)))),
            ..Default::default()
        }
    }
    /// How large the game's sheet of block pictures is.
    pub fn sheet(&self) -> [u32; 2] {
        self.tiles.sheet()
    }
    /// How the sun sees the game's things, for OpenGL and around the point the
    /// game draws from. Also how wide that picture should be.
    pub fn sun_view(&mut self, look: &Look) -> Option<([[f32; 4]; 4], u32)> {
        self.renderer.given(self.given(look));
        let (matrix, texels) = self.renderer.sun_view(look.toward_sun())?;
        let mut m = times(matrix, moved(look.from(self.origin)));
        for c in &mut m {
            // OpenGL's depth runs from -1 to 1.
            c[2] = 2. * c[2] - c[3];
        }
        Some((m, texels.min(4096)))
    }

    /// How high flames burn in front of the eyes, where 1 is usual.
    pub fn burns(&mut self, high: f32) {
        self.renderer.burns(high);
    }
    pub fn floor(&mut self, floor: i32) {
        self.renderer.floor(floor);
    }
    pub fn torch(&mut self, end: Option<[[f32; 3]; 2]>) {
        self.renderer.torch(end);
    }
    #[allow(clippy::too_many_arguments)]
    pub fn draw(
        &mut self,
        look: &Look,
        seconds: f64,
        size: [u32; 2],
        things: Things,
        hand: [f32; 2],
        far: &mut Far,
        output: &g::TextureView,
    ) {
        let camera = look.camera(self.origin);
        let mut encoder = self.device.create_command_encoder(&Default::default());
        self.clock.mark(&mut encoder, Work::Light);
        let mut given = self.given(look);
        if let Some(tracer) = &mut self.tracer {
            given.rays = Some(tracer.ready(&mut encoder, &self.corners, self.origin));
        }
        given.things = Some(things.world);
        given.hand = Some((things.hand, hand));
        given.parts = things.parts;
        given.casts = things.casts;
        let water = self.tiles.number("minecraft:blocks/water_still");
        far.drawn(self.sections.keys());
        far.prepare(look.feet, water);
        // The Nether has a roof, and the End nothing to see far away.
        given.reach = if look.place == Place::Overworld {
            far.reach()
        } else {
            0.
        };
        self.renderer.given(given);
        self.clock.mark(&mut encoder, Work::Terrain);
        let corner = [self.origin[0], 0, self.origin[1]];
        let corner_at = corner;
        let place =
            |cell: [i32; 3], at: [f32; 3]| [0, 1, 2].map(|i| (cell[i] - corner[i]) as f32 + at[i]);
        let births: Vec<_> = look
            .births
            .iter()
            .map(|b| Birth {
                at: place(b.cell, b.birth.at),
                tile: b.picture.map(|uv| self.tiles.find(uv).layer),
                ..b.birth
            })
            .collect();
        let from_sun = self.renderer.sun_view(look.toward_sun()).map(|s| s.0);
        self.walk(&camera, from_sun, look.fluid == 3);
        let (sections, [eyes, sun]) = (&self.sections, &self.walks);
        let origin = self.origin;
        let corner = |at: &[i32; 3]| {
            [
                (at[0] * 16 - origin[0]) as f32,
                (at[1] * 16) as f32,
                (at[2] * 16 - origin[1]) as f32,
            ]
        };
        let beyond = far.shown(|low, high| {
            let near = |at: [i32; 3]| [0, 1, 2].map(|i| (at[i] - corner_at[i]) as f32);
            seen(&camera.to_clip, near(low), near(high))
        });
        let edges = &self.corners;
        let beyond = beyond.iter().flat_map(|one| {
            let offset = [0, 1, 2].map(|i| (one.at[i] - corner_at[i]) as f32);
            let kinds = [(Surface::Far, one.land), (Surface::Water, one.water)];
            kinds.into_iter().filter_map(move |(surface, mesh)| {
                let mesh = mesh?;
                Some(Mesh {
                    surface,
                    vertices: &mesh.buffer,
                    base: 0,
                    indices: Some(edges),
                    count: mesh.quads * 6,
                    offset,
                })
            })
        });
        let mut beyond: Vec<Mesh<'_>> = beyond.collect();
        let away = |corner: &[f32; 3]| [0, 1, 2].map(|i| corner[i] + 8. - camera.at[i]);
        let far = |corner: &[f32; 3]| {
            let [x, y, z] = away(corner);
            x.hypot(z).hypot(y)
        };
        let mut shown: Vec<(f32, [f32; 3], &Part)> = Vec::new();
        let mut casters: Vec<Mesh<'_>> = Vec::new();
        let room = (&self.pages, &self.corners);
        let shades =
            |p: &&Part| matches!(p.surface, Surface::Block | Surface::Ice | Surface::Glass);
        // Flames burn near the player even where they can't be seen, since their
        // smoke and light may be.
        let reach = f32::from(u8::from(self.lens("shadows") > 0.)) * self.lens("shadow_range");
        let mut burning: Vec<Wick> = Vec::new();
        for (at, parts) in sections {
            let all = || parts.iter().flatten();
            let corner = corner(at);
            let (low, high) = around(corner);
            let mut wicks = all().flat_map(|p| &p.wicks).peekable();
            if wicks.peek().is_some() {
                let [x, _, z] = away(&corner);
                if x.hypot(z) < reach * 1.5 + 16. || seen(&camera.to_clip, low, high) {
                    burning.extend(wicks.map(|&[w, up]| Wick {
                        at: [0, 1, 2].map(|i| corner[i] + w[i]),
                        up,
                        around: false,
                    }));
                }
            }
            if from_sun.is_some() && sun.reached(*at) {
                casters.extend(all().filter(shades).map(|p| p.mesh(room, corner)));
            }
            if eyes.reached(*at) {
                shown.extend(all().map(|p| (far(&corner), corner, p)));
            } else if eyes.reached([at[0], at[1] + 1, at[2]]) {
                // Flames are taller than their block.
                let tall = |p: &&Part| matches!(p.surface, Surface::Fire | Surface::Flames);
                shown.extend(all().filter(tall).map(|p| (far(&corner), corner, p)));
            }
        }
        for (at, parts) in &self.moving {
            let corner = corner(at);
            let (low, high) = around(corner);
            if from_sun.is_some_and(|m| casts(&m, low, high)) {
                casters.extend(parts.iter().filter(shades).map(|p| p.mesh(room, corner)));
            }
            if seen(&camera.to_clip, low, high) {
                shown.extend(parts.iter().map(|p| (far(&corner), corner, p)));
            }
        }
        let mut wicks = burning;
        wicks.extend(look.torches.iter().map(|&[at, up]| {
            let at = [0, 1, 2].map(|i| look.rest[i] + at[i]);
            Wick {
                at: place(look.feet, at),
                up,
                around: false,
            }
        }));
        wicks.extend(look.burning.iter().map(|&(at, size)| {
            let at = [0, 1, 2].map(|i| look.rest[i] + at[i]);
            Wick {
                at: place(look.feet, at),
                up: [0., size, 0.],
                around: true,
            }
        }));
        #[cfg(test)]
        wicks.extend(look.wicks.iter().map(|&(cell, at)| Wick {
            at: place(cell, at),
            up: [0., 1., 0.],
            around: false,
        }));
        self.renderer.happened(&births, wicks);
        // Nearest first saves work. Clear surfaces need the opposite.
        let clear = |s| matches!(s, Surface::Water | Surface::Ice | Surface::Flames);
        shown.sort_by(|a, b| {
            let key = |p: &(f32, [f32; 3], &Part)| if clear(p.2.surface) { -p.0 } else { p.0 };
            key(a).total_cmp(&key(b))
        });
        let meshes: Vec<_> = shown
            .iter()
            .map(|(_, offset, part)| part.mesh(room, *offset))
            .collect();
        // Clear surfaces come farthest first, and nothing is farther.
        beyond.extend(meshes);
        let meshes = beyond;
        let scene = Scene {
            eye: Eye {
                at: camera.at,
                ..Default::default()
            },
            sun: look.toward_sun(),
            fluid: match look.fluid {
                1 => Some(Fluid {
                    color: [0.05, 0.10, 0.11],
                    density: 0.08,
                }),
                2 => Some(Fluid {
                    color: [0.6, 0.1, 0.],
                    density: 2.,
                }),
                _ => None,
            },
            origin: self.origin,
            seconds,
            meshes: &meshes,
            hand: None,
            solid: &|_| false,
        };
        let casters = from_sun.map(|_| &casters[..]);
        self.renderer.draw_with(&mut encoder, &scene, casters, size);
        self.renderer.present(&mut encoder, output);
        // The driver works through every draw here, and nearly all are terrain.
        self.clock.turn(Work::Terrain);
        self.queue.submit([encoder.finish()]);
        self.clock.turn(Work::Light);
    }
    /// Find what the eye and the sun can reach. Without that, it is everything in
    /// their pictures. An eye that is `buried` sees through everything.
    fn walk(&mut self, camera: &Camera, from_sun: Option<[[f32; 4]; 4]>, buried: bool) {
        let origin = self.origin;
        let bounds = |at: [i32; 3]| {
            around([
                (at[0] * 16 - origin[0]) as f32,
                (at[1] * 16) as f32,
                (at[2] * 16 - origin[1]) as f32,
            ])
        };
        // One more section on every side for lines that come from outside.
        let ends = |keep: &dyn Fn([i32; 3]) -> bool| {
            let mut ends: Option<[[i32; 3]; 2]> = None;
            for at in self.sections.keys().filter(|at| keep(**at)) {
                let [low, high] = ends.unwrap_or([*at; 2]);
                ends = Some([
                    [0, 1, 2].map(|i| low[i].min(at[i])),
                    [0, 1, 2].map(|i| high[i].max(at[i])),
                ]);
            }
            ends.map(|[low, high]| [low.map(|n| n - 1), high.map(|n| n + 1)])
        };
        let nothing = [[0; 3], [-1; 3]];
        let [eyes, sun] = &mut self.walks;
        let [x, y, z] = camera.at.map(|n| (n / 16.).floor() as i32);
        let eye = [x + origin[0] / 16, y, z + origin[1] / 16];
        let looks = |at: [i32; 3]| {
            let (low, high) = bounds(at);
            seen(&camera.to_clip, low, high)
        };
        let whole = ends(&|_| true).unwrap_or(nothing);
        if self.hides && !buried {
            eyes.look(whole, eye, &self.sides, looks);
        } else {
            eyes.all(whole, looks);
        }
        self.counts = [0; 2];
        for at in self
            .sections
            .iter()
            .filter(|s| s.1.iter().any(|p| !p.is_empty()))
        {
            if eyes.reached(*at.0) {
                self.counts[0] += 1;
            } else if looks(*at.0) {
                self.counts[1] += 1;
            }
        }
        if let Some(m) = from_sun {
            let toward = [0, 1, 2].map(|c| -m[c][2]);
            let size = toward.iter().map(|n| n * n).sum::<f32>().sqrt();
            let inside = |at: [i32; 3]| {
                let (low, high) = bounds(at);
                casts(&m, low, high)
            };
            let ends = ends(&inside).unwrap_or(nothing);
            if self.hides {
                sun.shine(ends, toward.map(|n| n / size), &self.sides, inside);
            } else {
                sun.all(ends, inside);
            }
        }
    }
    pub fn lens(&self, id: &str) -> f32 {
        self.renderer.setting(id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_box_is_seen_if_any_corner_could_be() {
        let mut seed = 7_u32;
        let mut random = move || {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 16) as f32 / 32768. - 1.
        };
        let mut seen_ones = 0;
        for _ in 0..2000 {
            let to_clip: [[f32; 4]; 4] =
                std::array::from_fn(|c| std::array::from_fn(|_| random() * [1., 20.][c / 3]));
            let low: [f32; 3] = std::array::from_fn(|_| random() * 40.);
            let high = low.map(|n| n + 18.);
            let mut out = [true; 5];
            for i in 0..8 {
                let p = [0, 1, 2].map(|a| [low, high][i >> a & 1][a]);
                let [x, y, _, w]: [f32; 4] = std::array::from_fn(|r| {
                    (0..3).map(|c| to_clip[c][r] * p[c]).sum::<f32>() + to_clip[3][r]
                });
                for (o, v) in out.iter_mut().zip([x + w, w - x, y + w, w - y, w]) {
                    *o &= v < 0.;
                }
            }
            let any = !out.contains(&true);
            assert_eq!(seen(&to_clip, low, high), any);
            seen_ones += usize::from(any);
        }
        assert!((200..1800).contains(&seen_ones), "{seen_ones}");
    }

    #[test]
    fn light_survives_packing() {
        for (lamp, sky) in [(0., 0.), (240., 240.), (232., 4.), (7., 233.)] {
            // The same steps as in the shader.
            let v = -packed(lamp, sky) - 1.;
            let block = (v / 16.).floor();
            let level = [(v - block * 16.) / 15., block / 16. / 15.];
            assert!((level[0] - sky / 240.).abs() < 1e-4, "{level:?}");
            assert!((level[1] - lamp / 240.).abs() < 1e-4, "{level:?}");
        }
    }

    #[test]
    fn only_boxes_in_view_are_kept() {
        let view = [
            [1., 0., 0., 0.],
            [0., 1., 0., 0.],
            [0., 0., 1., 0.],
            [0., 0., 0., 1.],
        ];
        let view: Vec<f32> = view.as_flattened().to_vec();
        let mut projection = [0.; 16];
        (projection[0], projection[5]) = (1., 1.);
        let look = Look {
            projection,
            view: std::array::from_fn(|i| view[i]),
            feet: [1_000_040, 70, -30],
            rest: [0.5, 0., 0.25],
            sun: 0.,
            fluid: 0,
            rain: 0.,
            place: Place::Overworld,
            blind: 0.,
            night_sight: 0.,
            cracks: Vec::new(),
            held: String::new(),
            drops: false,
            lights: Vec::new(),
            storm: 0.,
            bolts: Vec::new(),
            births: Vec::new(),
            torches: Vec::new(),
            burning: Vec::new(),
            wicks: Vec::new(),
        };
        let c = look.camera([1_000_000, -128]);
        assert_eq!(c.at, [40.5, 70., 98.25]);
        // This camera looks along -Z.
        assert!(seen(&c.to_clip, [36., 66., 60.], [44., 74., 68.]));
        assert!(!seen(&c.to_clip, [36., 66., 110.], [44., 74., 118.]));
        assert!(!seen(&c.to_clip, [90., 66., 80.], [98., 74., 88.]));
        assert!(seen(&c.to_clip, [0., 0., 0.], [256., 256., 256.]));
    }
}
