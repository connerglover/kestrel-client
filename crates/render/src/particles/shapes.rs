//! From particles to what the graphics card draws.
use super::{Bit, Form, Ground, Particles, V, Wick, plus};
use crate::storm::Dice;
use wgpu::{self as g, util::DeviceExt};

/// One particle for `particles.wgsl`: its place and size, the streak it leaves
/// or its next place, its color and density, and its kind, age and heat.
#[repr(C)]
#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable)]
pub(crate) struct Piece {
    at: V,
    size: f32,
    streak: V,
    seed: f32,
    color: V,
    power: f32,
    /// 0 puff, 1 drop, 2 bubble, 3 spark, 4 mote, 5 flame, 6 the fire around
    /// the end of a stick, whose streak is the way that points, and 16 more if it is
    /// drawn over a picture that no longer shakes.
    kind: f32,
    age: f32,
    heat: f32,
    /// The tile whose color it has, plus one.
    tile: f32,
}
/// Corners of solid pieces, like those of any other model.
type Corner = [f32; 10];
#[derive(Default)]
pub(crate) struct Shapes {
    /// Seen through the surface of water, so they come before it.
    pub beyond: Vec<Piece>,
    pub soft: Vec<Piece>,
    pub sharp: Vec<Piece>,
    pub solid: Vec<Corner>,
}

/// How long the shutter of a camera is open.
const SHUTTER: f32 = 1. / 50.;
/// Two triangles for each side of a box, by corner.
const SIDES: [[usize; 4]; 6] = [
    [0, 1, 3, 2],
    [4, 6, 7, 5],
    [0, 4, 5, 1],
    [2, 3, 7, 6],
    [0, 2, 6, 4],
    [1, 5, 7, 3],
];

fn turned(p: V, [a, b, c]: V) -> V {
    let around = |[x, y]: [f32; 2], by: f32| {
        let (s, k) = by.sin_cos();
        [x * k - y * s, x * s + y * k]
    };
    let [x, y] = around([p[0], p[1]], c);
    let [y, z] = around([y, p[2]], a);
    let [z, x] = around([z, x], b);
    [x, y, z]
}
fn chip(bit: &Bit, sides: V, out: &mut Vec<Corner>) {
    // They shrink away at the end instead of vanishing at once.
    let left = ((bit.life - bit.age) / 0.35).clamp(0., 1.);
    let size = bit.size * left;
    // Every piece has its own crooked shape.
    let mut dice = Dice((bit.seed * 1e6) as u32);
    let corners: [V; 8] = std::array::from_fn(|i| {
        let p = [0, 1, 2].map(|k| {
            let side = if i >> k & 1 == 0 { -1. } else { 1. };
            side * sides[k] * size * (0.55 + 0.45 * dice.roll())
        });
        plus(bit.at, turned(p, bit.turn), 1.)
    });
    let [r, g, b] = bit.color;
    let tile = f32::from_bits(bit.tile.unwrap_or(0));
    let across = 0.10 + 0.12 * dice.roll();
    for side in SIDES {
        let (u, v) = (dice.roll() * (1. - across), dice.roll() * (1. - across));
        let place = |i: usize| {
            let [x, y, z] = corners[side[i]];
            let (s, t) = [(0., 0.), (1., 0.), (1., 1.), (0., 1.)][i];
            [x, y, z, u + s * across, v + t * across, tile, r, g, b, 0.]
        };
        out.extend([0, 1, 2, 0, 2, 3].map(place));
    }
}

impl Particles {
    /// `look` is where the camera points. `shakes` says that sharp things are
    /// drawn after the frames were put together.
    pub fn shapes(&self, eye: V, look: V, shakes: bool, ground: &Ground) -> Shapes {
        let mut out = Shapes::default();
        let late = if shakes { 16. } else { 0. };
        let swims = ground.wet(eye);
        let ahead = |at: V, by: f32| (0..3).map(|i| (at[i] - eye[i]) * look[i]).sum::<f32>() > -by;
        for bit in &self.all {
            if !ahead(bit.at, 1.5) {
                continue;
            }
            // It waits first, and grows meanwhile.
            let waits = if bit.age < 0. {
                (1. + bit.age * 0.7).clamp(0.2, 1.)
            } else {
                1.
            };
            let age = (bit.age / bit.life).clamp(0., 1.);
            let kind = match bit.form {
                Form::Chip(sides) => {
                    chip(bit, sides, &mut out.solid);
                    continue;
                }
                Form::Puff => 0.,
                Form::Drop => 1.,
                Form::Bubble => 2.,
                Form::Spark => 3.,
                Form::Mote => 4.,
                Form::Flame => 5.,
            };
            let soft = bit.form == Form::Puff;
            // Puffs spread quickly at first and slowly later.
            let size = bit.size * (1. + (bit.grow - 1.) * (1. - (1. - age).powi(2))) * waits;
            let streak = if bit.path.is_some() || soft {
                [0.; 3]
            } else {
                bit.speed.map(|v| v * SHUTTER)
            };
            let piece = Piece {
                at: bit.at,
                size,
                streak,
                seed: bit.seed,
                color: bit.color,
                power: bit.power,
                kind,
                age,
                heat: bit.heat,
                tile: bit.tile.map_or(0., |t| t as f32 + 1.),
            };
            if ground.wet(bit.at) != swims {
                out.beyond.push(piece);
            } else if soft {
                out.soft.push(Piece {
                    kind: kind + late,
                    ..piece
                });
            } else {
                out.sharp.push(Piece {
                    kind: kind + late,
                    ..piece
                });
            }
        }
        for &Wick { at, up, around } in self.wicks.iter().filter(|w| ahead(w.at, 2.)) {
            let size = up.iter().map(|n| n * n).sum::<f32>().sqrt();
            // Torches in the world keep their size and place. Others move.
            let still = (size - 1.).abs() < 1e-3;
            let place = at[0] * 12.9898 + at[1] * 4.17 + at[2] * 78.233;
            let seed = if still { place.sin().abs() } else { 0.37 };
            // The middle of its life, for as long as it burns.
            out.soft.push(Piece {
                at,
                size,
                streak: up,
                seed,
                color: [1.; 3],
                power: 1.,
                kind: 6. + late,
                age: 0.4,
                heat: f32::from(u8::from(around)),
                tile: 0.,
            });
        }
        // The farthest come first, since those in front cover them.
        let far = |p: &Piece| (0..3).map(|i| (p.at[i] - eye[i]).powi(2)).sum::<f32>();
        for list in [&mut out.beyond, &mut out.soft] {
            list.sort_by(|a, b| far(b).total_cmp(&far(a)));
        }
        out
    }
}

/// Edge of the picture that gives smoke its shape. It repeats.
const EDGE: usize = 64;
/// Round heaps of different sizes: how dense they are, and which way that rises.
fn heaps() -> Vec<[u8; 4]> {
    let layers = [(5, 0.55), (10, 0.29), (20, 0.16)].map(|(cells, much): (usize, f32)| {
        let mut dice = Dice(cells as u32 * 7919);
        let points: Vec<V> = (0..cells.pow(3))
            .map(|_| [dice.roll(), dice.roll(), dice.roll()])
            .collect();
        (cells, much, points)
    });
    let dense = |i: usize| {
        let p = [i % EDGE, i / EDGE % EDGE, i / EDGE / EDGE].map(|n| n as f32 / EDGE as f32);
        let one = |(cells, much, points): &(usize, f32, Vec<V>)| {
            let q = p.map(|n| n * *cells as f32);
            let cell = q.map(|n| n as usize);
            let mut near = 9_f32;
            for k in 0..27 {
                let step = [k % 3, k / 3 % 3, k / 9];
                let of = [0, 1, 2].map(|a| (cell[a] + cells + step[a] - 1) % cells);
                let point = points[of[0] + cells * (of[1] + cells * of[2])];
                let away = [0, 1, 2]
                    .map(|a| (cell[a] + step[a]) as f32 - 1. + point[a] - q[a])
                    .iter()
                    .map(|n| n * n)
                    .sum::<f32>();
                near = near.min(away);
            }
            much * (1. - near.sqrt()).max(0.)
        };
        layers.iter().map(one).sum::<f32>()
    };
    let count = EDGE.pow(3);
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get().min(8));
    let share = count.div_ceil(threads);
    let all: Vec<f32> = std::thread::scope(|scope| {
        let parts: Vec<_> = (0..count)
            .step_by(share)
            .map(|from| {
                let dense = &dense;
                let to = (from + share).min(count);
                scope.spawn(move || (from..to).map(dense).collect::<Vec<_>>())
            })
            .collect();
        parts.into_iter().flat_map(|p| p.join().unwrap()).collect()
    });
    // Spread evenly around the middle.
    let mean = all.iter().sum::<f32>() / count as f32;
    let far = all.iter().map(|v| (v - mean).powi(2)).sum::<f32>() / count as f32;
    let spread = 1. / (4.5 * far.sqrt());
    let at = |x: usize, y: usize, z: usize| all[x % EDGE + EDGE * (y % EDGE + EDGE * (z % EDGE))];
    (0..count)
        .map(|i| {
            let (x, y, z) = (i % EDGE, i / EDGE % EDGE, i / EDGE / EDGE);
            let e = EDGE - 1;
            let rise = [
                at(x + 1, y, z) - at(x + e, y, z),
                at(x, y + 1, z) - at(x, y + e, z),
                at(x, y, z + 1) - at(x, y, z + e),
            ];
            let byte = |v: f32| (v.clamp(0., 1.) * 255.).round() as u8;
            let [a, b, c] = rise.map(|v| byte(v * 3. + 0.5));
            [byte(0.5 + (all[i] - mean) * spread), a, b, c]
        })
        .collect()
}
pub(crate) fn clouds(device: &g::Device, queue: &g::Queue) -> g::TextureView {
    let edge = EDGE as u32;
    let about = g::TextureDescriptor {
        label: Some("shape of smoke"),
        size: g::Extent3d {
            width: edge,
            height: edge,
            depth_or_array_layers: edge,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: g::TextureDimension::D3,
        format: g::TextureFormat::Rgba8Unorm,
        usage: g::TextureUsages::TEXTURE_BINDING,
        texture_binding_view_dimension: None,
        view_formats: &[],
    };
    let pixels = heaps();
    let bytes = bytemuck::cast_slice(&pixels);
    let made = device.create_texture_with_data(queue, &about, Default::default(), bytes);
    made.create_view(&Default::default())
}
