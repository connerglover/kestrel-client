//! The kestrel on the player's shoulder in the main menu, as `Bird.java` has it. No world ever
//! has one.
use glam::{DMat4, DVec3};
use super::Vertex;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) enum Mode {
    #[default]
    Perch,
    /// In one spot, as kestrels do before they dive.
    Hover,
    /// In front of the camera, on the way to another place.
    Lead,
    Land,
}
use Mode::{Hover, Lead, Perch};

#[derive(Clone, Copy, Debug)]
pub(super) struct Bird {
    pub at: DVec3,
    mode: Mode,
    /// Seconds in this mode, and how long to sit still.
    pub since: f64,
    pub wait: f64,
    clock: f64,
    /// From 0, wings spread, to 1.
    fold: f64,
    lean: f64,
    /// Turned around itself, then to the side and down.
    turn: f64,
    roll: f64,
    dip: f64,
    look: [f64; 2],
}
impl Default for Bird {
    fn default() -> Self {
        Self {
            at: DVec3::ZERO,
            mode: Perch,
            since: 0.,
            wait: 7.,
            clock: 0.,
            fold: 1.,
            lean: -0.5,
            turn: 0.,
            roll: 0.,
            dip: 0.,
            look: [0.; 2],
        }
    }
}

/// One step of the boxes, which are half as fine as they are written here.
const STEP: f64 = 1. / 26.;
const TAIL: usize = 6;
/// Color, color of its spots, and how many out of 100 are spots.
const PAINT: [(u32, u32, u32); 9] = [
    (0xb9643a, 0x3a2a26, 16),
    (0xecd0a4, 0x6b4a36, 13),
    (0x8792a5, 0x707b8f, 16),
    (0x2b2c33, 0x3a3b44, 16),
    (0xf0e2c8, 0xe4d2b2, 16),
    (0xf2be3f, 0xd9a22e, 16),
    (0x8d98aa, 0x24252c, 0),
    (0xb9643a, 0x33272a, 22),
    (0x33323a, 0x4a4650, 16),
];
const BACK: usize = 0;
const BREAST: usize = 1;
const SLATE: usize = 2;
const DARK: usize = 3;
const PALE: usize = 4;
const YELLOW: usize = 5;
const WING: usize = 7;
const TIP: usize = 8;

fn color(paint: usize, bar: bool, u: u32, v: u32) -> [u8; 3] {
    let (plain, spot, many) = PAINT[paint];
    // The same spots each time.
    let mut n = (u * 7919 + v * 104_729 + plain).wrapping_mul(0x9E37_79B9);
    n ^= n >> 15;
    n = n.wrapping_mul(0x85EB_CA6B);
    n ^= n >> 13;
    let from = if bar || n % 100 < many { spot } else { plain };
    let shade = 1. - f64::from(n >> 16 & 255) / 255. * 0.13;
    let [_, r, g, b] = from.to_be_bytes();
    [r, g, b].map(|c| (f64::from(c) * shade) as u8)
}

struct Out<'a> {
    to: &'a mut Vec<Vertex>,
    uv: [f32; 2],
    light: u32,
}
impl Out<'_> {
    /// A box around its middle, in squares of one color each.
    fn cuboid(&mut self, by: DMat4, size: [f64; 3], middle: [f64; 3], paint: usize) {
        let size = DVec3::from(size.map(|n| (n * 2.).round() / 2.));
        let middle = DVec3::from(middle);
        for side in 0..6 {
            let (axis, up) = (side / 2, side % 2 == 1);
            let mut out = DVec3::ZERO;
            out[axis] = if up { 1. } else { -1. };
            let (a, b) = ((axis + 1) % 3, (axis + 2) % 3);
            let normal = by.transform_vector3(out).normalize();
            let snorm = normal.to_array().map(|n| (n * 127.) as i8);
            let [across, along] = [a, b].map(|i| size[i].ceil().max(1.) as u32);
            for u in 0..across {
                for v in 0..along {
                    let cell = |axis: usize, n: u32| f64::from(n).min(size[axis]);
                    let corner = |du: u32, dv: u32| {
                        let mut p = out * size / 2.;
                        p[a] = cell(a, u + du) - size[a] / 2.;
                        p[b] = cell(b, v + dv) - size[b] / 2.;
                        by.transform_point3(middle + p).as_vec3().to_array()
                    };
                    let mut all = [corner(0, 0), corner(1, 0), corner(1, 1), corner(0, 1)];
                    if !up {
                        all.reverse();
                    }
                    // Bars near the end of the tail.
                    let back = if a == 2 { u } else { v };
                    let bar = paint == TAIL && axis == 1 && back == 1;
                    let [r, g, b] = color(paint, bar, u + side as u32 * 31, v);
                    self.to.extend(all.map(|pos| Vertex {
                        pos,
                        uv: self.uv,
                        layer: 2,
                        color: u32::from_le_bytes([r, g, b, 255]),
                        light: self.light,
                        normal: [snorm[0], snorm[1], snorm[2], 0],
                        glint_uv: [0.; 2],
                    }));
                }
            }
        }
    }
}
/// A part around its joint, turned the way the game does that.
fn part(from: DMat4, at: [f64; 3], [x, y, z]: [f64; 3]) -> DMat4 {
    let turn = DMat4::from_rotation_z(z) * DMat4::from_rotation_y(y) * DMat4::from_rotation_x(x);
    from * DMat4::from_translation(at.into()) * turn
}

impl Bird {
    pub fn mode(&self) -> Mode {
        self.mode
    }
    pub fn set(&mut self, to: Mode) {
        (self.mode, self.since) = (to, 0.);
    }
    /// Move on toward a spot. `facing` is where somebody's shoulder points.
    pub fn step(&mut self, dt: f64, spot: DVec3, facing: f64, look: [f64; 2]) {
        self.clock += dt;
        self.since += dt;
        self.look = look;
        let air = self.mode != Perch;
        let pace = if self.mode == Lead { 30. } else { 5. };
        let near = if air { 1. - (-dt * pace).exp() } else { 1. };
        let by = (spot - self.at) * near;
        self.at += by;
        self.fold += (if air { 0. } else { 1. } - self.fold) * (dt * 9.).min(1.);
        let lean = match self.mode {
            Hover => -0.55,
            Perch => -0.5,
            _ => 0.05,
        };
        self.lean += (lean - self.lean) * (dt * 6.).min(1.);
        let flat = by.x.hypot(by.z);
        if !air {
            (self.turn, self.roll, self.dip) = (facing + 0.5, 0., 0.);
        } else if self.mode == Lead && flat > 1e-4 {
            let off = by.x.atan2(by.z) - self.turn;
            let off = off.sin().atan2(off.cos());
            self.turn += off * (dt * 7.).min(1.);
            self.roll = -off * 0.8;
            self.dip = -by.y.atan2(flat) * 0.7;
        } else {
            self.roll *= 0.9;
            self.dip *= 0.9;
        }
    }

    pub fn draw(&self, camera: DVec3, uv: [f32; 2], light: u32, to: &mut Vec<Vertex>) {
        let mut out = Out { to, uv, light };
        let t = self.clock;
        let air = self.mode != Perch;
        // Short glides between bursts, as kestrels fly.
        let burst = if self.mode == Lead {
            (((t * 2.7).sin() + 0.5) / 0.6).clamp(0., 1.)
        } else {
            1.
        };
        let pace = if self.mode == Hover { 26. } else { 19. };
        let flap = (t * pace).sin() * (0.15 + 0.6 * burst);
        let (fold, open) = (self.fold, 1. - self.fold);
        let whole = DMat4::from_translation(self.at - camera)
            * DMat4::from_rotation_y(self.turn)
            * DMat4::from_rotation_x(self.dip)
            * DMat4::from_rotation_z(self.roll)
            * DMat4::from_scale(DVec3::splat(STEP));
        let body = part(whole, [0.; 3], [self.lean, 0., 0.]);
        out.cuboid(body, [4.4, 4.6, 7.], [0.; 3], BACK);
        out.cuboid(body, [4., 2.6, 6.6], [0., -1.3, 0.5], BREAST);

        // Birds turn their heads in jumps.
        let jumps = |pace: f64, seed: f64| ((t * pace).floor() * seed).sin();
        let head = if air {
            [-self.lean, 0., 0.]
        } else {
            let side = (self.look[0] * 3.).round() / 3. + jumps(0.7, 9.) * 0.45;
            [-self.lean + self.look[1] * 0.5, side, jumps(0.5, 5.) * 0.14]
        };
        let head = part(body, [0., 2.2, 3.4], head);
        out.cuboid(head, [3.6, 3.4, 3.6], [0., 1.3, 0.4], SLATE);
        out.cuboid(head, [3., 1.2, 3.2], [0., -0.2, 0.7], PALE);
        out.cuboid(head, [1., 0.5, 0.5], [0., 1.3, 2.4], YELLOW);
        out.cuboid(head, [1., 1., 1.], [0., 0.8, 2.8], DARK);
        for i in [-1., 0., 1.] {
            let spread = i * -0.28 * open * if self.mode == Hover { 1.3 } else { 0.5 };
            let low = if i == 0. { -0.3 } else { -0.35 };
            let tail = part(body, [i * 0.9, low, -3.2], [0., spread, 0.]);
            out.cuboid(tail, [1.5, 0.5, 6.5], [0., 0., -3.], TAIL);
        }
        for s in [-1., 1.] {
            out.cuboid(head, [0.5, 1., 1.], [s * 1.7, 1.7, 1.1], DARK);
            out.cuboid(head, [0.5, 1.5, 0.5], [s * 1.6, 0.3, 1.5], DARK);
            let wing = part(body, [s * 2., 1.3, 1.6], [0., s * 1.38 * fold, 0.]);
            let raised = s * (open * (flap + 0.12) - fold * 0.35);
            let wing = part(wing, [0.; 3], [0., 0., raised]);
            out.cuboid(wing, [6., 0.5, 5.], [s * 3., 0., -1.4], WING);
            // A folded wing hides its end below the rest.
            if fold < 0.6 {
                let raised = s * open * (flap * 0.7 - 0.05);
                let end = part(wing, [s * 6., 0., 0.], [0., s * 0.34 * fold, raised]);
                out.cuboid(end, [5.5, 0.5, 4.], [s * 2.6, 0., -1.6], WING);
                out.cuboid(end, [3.5, 0.5, 2.5], [s * 6.4, 0., -2.], TIP);
            }
            if !air {
                out.cuboid(body, [0.5, 2., 0.5], [s * 1.1, -3.4, 0.6], YELLOW);
            }
        }
    }
}
