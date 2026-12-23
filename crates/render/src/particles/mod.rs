//! Smoke, dust, splinters, sparks and drops that move like the real ones.
//!
//! A game only says that something happened: a block broke, a foot came down, a
//! torch smokes. `births.rs` decides what that looks like, this file moves it,
//! and `shapes.rs` turns it into what `particles.wgsl` and the usual surfaces
//! draw. Particles bounce off the same blocks that light is traced through.
mod births;
mod ground;
mod shapes;

pub(crate) use ground::Ground;
pub(crate) use shapes::{Piece, clouds};

use crate::draw::Light;
use crate::storm::Dice;

type V = [f32; 3];

/// What happened. Each is what a game's own particle stands for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    /// A cloud, as when a creature disappears.
    Poof,
    Blast,
    GreatBlast,
    FireworkStar,
    FireworkFlash,
    Bubble,
    Splash,
    Wake,
    /// Something tiny that floats in air or water.
    Speck,
    Hit,
    /// A hit with an enchanted weapon.
    MagicHit,
    Smoke,
    LargeSmoke,
    Potion,
    /// The faint one around a creature under an effect.
    Effect,
    Witch,
    WaterDrip,
    LavaDrip,
    Anger,
    Joy,
    Portal,
    Enchanting,
    Flame,
    LavaPop,
    Steam,
    Redstone,
    Snow,
    Slime,
    /// Pieces of a block or an item.
    Crumb,
    RainDrop,
    Footstep,
    /// Someone walks through water.
    Wade,
}
/// What breaks or is walked on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Stuff {
    #[default]
    Stone,
    Earth,
    Sand,
    Snow,
    Wood,
    Metal,
    Glass,
    Plant,
    Cloth,
    Water,
}
#[derive(Clone, Copy, Debug)]
pub struct Wick {
    pub at: V,
    /// Which way it points, as long as its fire is large. A torch in the world
    /// has a length of 1.
    pub up: V,
    /// A fire around a creature, which should still be seen through it.
    pub around: bool,
}
/// Something that happened.
#[derive(Clone, Copy, Debug)]
pub struct Birth {
    pub event: Event,
    pub stuff: Stuff,
    /// From the loaded corner of the world.
    pub at: [f32; 3],
    /// Blocks per second. For what flies along a set path, how far it goes.
    pub speed: [f32; 3],
    pub color: [f32; 3],
    /// Picture of what it is a piece of.
    pub tile: Option<u32>,
}
/// What a look asks for.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Taste {
    /// 1 is usual.
    pub amount: f32,
    pub rain: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Form {
    /// Smoke, dust, steam and burning gas.
    Puff,
    /// A solid piece. Its sides, compared to its size.
    Chip(V),
    Drop,
    Bubble,
    /// Something that glows and leaves a streak.
    Spark,
    /// A soft point of light.
    Mote,
    /// The flame of a candle.
    Flame,
}
#[derive(Clone, Copy, Debug)]
pub(crate) struct Bit {
    form: Form,
    at: V,
    speed: V,
    age: f32,
    /// Seconds.
    life: f32,
    size: f32,
    /// How many times larger it is in the end.
    grow: f32,
    color: V,
    /// How dense a puff is, or how bright a light.
    power: f32,
    /// Above 0, how hot it is, which gives it its color. Below, how much of its
    /// own color it shines.
    heat: f32,
    /// How quickly it cools, in each second.
    cool: f32,
    /// How much of its speed the air takes, in each second.
    drag: f32,
    /// 1 falls like a stone, less than 0 rises.
    weight: f32,
    bounce: f32,
    /// How much moving air carries it.
    light: f32,
    seed: f32,
    tile: Option<u32>,
    turn: V,
    spin: V,
    /// Flies from here plus `speed` to here.
    path: Option<V>,
    /// What it leaves behind.
    trail: Trail,
    owed: f32,
    rests: bool,
}
#[derive(Clone, Copy, Debug, PartialEq)]
enum Trail {
    None,
    Glitter,
    Smoke,
    Embers,
}
impl Default for Bit {
    fn default() -> Self {
        Self {
            form: Form::Puff,
            at: [0.; 3],
            speed: [0.; 3],
            age: 0.,
            life: 1.,
            size: 0.1,
            grow: 1.,
            color: [1.; 3],
            power: 1.,
            heat: 0.,
            cool: 0.,
            drag: 0.,
            weight: 0.,
            bounce: 0.,
            light: 0.,
            seed: 0.,
            tile: None,
            turn: [0.; 3],
            spin: [0.; 3],
            path: None,
            trail: Trail::None,
            owed: 0.,
            rests: false,
        }
    }
}
/// Light that goes out by itself.
struct Flash {
    light: Light,
    age: f32,
    life: f32,
}

const GRAVITY: f32 = 16.;
/// Most of each kind: soft ones cost the most to draw.
const PUFFS: usize = 1400;
const CHIPS: usize = 1500;
const OTHERS: usize = 9000;

pub(crate) struct Particles {
    all: Vec<Bit>,
    flashes: Vec<Flash>,
    /// They burn for as long as the host lists them.
    wicks: Vec<Wick>,
    dice: Dice,
    seconds: f32,
}
impl Default for Particles {
    fn default() -> Self {
        Self {
            all: Vec::new(),
            flashes: Vec::new(),
            wicks: Vec::new(),
            dice: Dice(0x1234_5678),
            seconds: 0.,
        }
    }
}

fn plus(a: V, b: V, by: f32) -> V {
    [0, 1, 2].map(|i| a[i] + b[i] * by)
}
fn length(v: V) -> f32 {
    v.iter().map(|n| n * n).sum::<f32>().sqrt()
}

impl Particles {
    #[cfg(test)]
    fn is_empty(&self) -> bool {
        self.all.is_empty() && self.wicks.is_empty()
    }
    pub fn clear(&mut self) {
        self.all.clear();
        self.flashes.clear();
        self.wicks.clear();
    }
    pub fn wicks(&mut self, wicks: Vec<Wick>) {
        self.wicks = wicks;
    }
    /// The loaded part of the world moved.
    pub fn shift(&mut self, by: V) {
        for b in &mut self.all {
            b.at = plus(b.at, by, -1.);
            b.path = b.path.map(|p| plus(p, by, -1.));
        }
        for f in &mut self.flashes {
            f.light.at = plus(f.light.at, by, -1.);
        }
        for w in &mut self.wicks {
            w.at = plus(w.at, by, -1.);
        }
    }
    fn add(&mut self, mut bit: Bit) {
        bit.seed = self.dice.roll();
        self.all.push(bit);
    }
    fn flash(&mut self, at: V, reach: f32, color: V, life: f32) {
        let light = Light {
            at,
            reach,
            color,
            ..Default::default()
        };
        let age = 0.;
        self.flashes.push(Flash { light, age, life });
    }
    /// Lights that belong to particles, brightest first.
    pub fn lights(&self) -> Vec<Light> {
        let now = self.flashes.iter().map(|f| {
            let left = (1. - f.age / f.life).max(0.);
            let color = f.light.color.map(|c| c * left * left);
            Light { color, ..f.light }
        });
        let mut all: Vec<Light> = now.collect();
        let bright = |l: &Light| l.color.iter().sum::<f32>();
        all.sort_by(|a, b| bright(b).total_cmp(&bright(a)));
        all
    }

    pub fn step(&mut self, passed: f32, ground: &Ground, taste: Taste) {
        // A long pause isn't made up for.
        let passed = passed.min(0.25);
        let steps = (passed * 60.).ceil().max(1.);
        for _ in 0..steps as u32 {
            self.little(passed / steps, ground, taste);
        }
        self.fit();
    }
    /// Leave out the oldest when there are too many of a kind.
    fn fit(&mut self) {
        let mut left = [PUFFS, CHIPS, OTHERS];
        let kind = |b: &Bit| match b.form {
            Form::Puff => 0,
            Form::Chip(_) => 1,
            _ => 2,
        };
        for (i, left) in left.iter_mut().enumerate() {
            let count = self.all.iter().filter(|b| kind(b) == i).count();
            *left = count.saturating_sub(*left);
        }
        if left != [0; 3] {
            self.all.retain(|b| {
                let extra = &mut left[kind(b)];
                let stays = *extra == 0;
                *extra = extra.saturating_sub(1);
                stays
            });
        }
    }
    fn little(&mut self, dt: f32, ground: &Ground, taste: Taste) {
        self.seconds += dt;
        let t = self.seconds;
        for f in &mut self.flashes {
            f.age += dt;
        }
        self.flashes.retain(|f| f.age < f.life);
        let mut left = Vec::new();
        let gust = 0.10 + 0.55 * taste.rain;
        for b in &mut self.all {
            b.age += dt;
            b.heat = if b.heat > 0. {
                (b.heat - b.cool * dt).max(0.)
            } else {
                b.heat
            };
            if let Some(home) = b.path {
                // The way that the game's own ones take.
                let way = (b.age / b.life).min(1.);
                let k = 1. - way;
                b.at = if b.weight > 0. {
                    let mut p = plus(home, b.speed, k);
                    p[1] -= way.powi(4) * 1.2;
                    p
                } else {
                    let mut p = plus(home, b.speed, 1. + way - 2. * way * way);
                    p[1] += k;
                    p
                };
                continue;
            }
            let wet = ground.wet(b.at);
            if wet && matches!(b.form, Form::Spark | Form::Flame) {
                b.age = b.life;
                left.push((Trail::Smoke, *b));
                continue;
            }
            if b.rests {
                // Whatever it lay on may be gone.
                b.rests = ground.solid(plus(b.at, [0., 1., 0.], -0.03 - b.size));
                continue;
            }
            let mut wind = [0.; 3];
            if b.light > 0. {
                let [x, y, z] = b.at;
                let s = b.seed * 6.;
                wind = [
                    (t * 0.5 + z * 0.3).sin() * gust + (y * 2.3 + t * 1.1 + s).sin() * 0.16,
                    (x * 1.9 + t * 0.9 + s).sin() * 0.07,
                    (t * 0.37 + x * 0.3).cos() * gust + (y * 2.1 - t * 1.3 + s).cos() * 0.16,
                ]
                .map(|v| v * b.light);
            }
            let (drag, weight) = match (wet, b.form) {
                (true, Form::Bubble) => (b.drag, b.weight),
                (true, _) => (b.drag + 5., b.weight * 0.25),
                _ => (b.drag, b.weight),
            };
            b.speed[1] -= GRAVITY * weight * dt;
            let slows = 1. - (-drag * dt).exp();
            for (speed, wind) in b.speed.iter_mut().zip(wind) {
                *speed += (wind - *speed) * slows;
            }
            for (turn, spin) in b.turn.iter_mut().zip(b.spin) {
                *turn += spin * dt;
            }
            // Something that starts inside a block may leave it.
            let inside = ground.solid(b.at);
            let before = length(b.speed);
            let mut hit = None;
            for i in 0..3 {
                let mut next = b.at;
                next[i] += b.speed[i] * dt;
                let mut edge = next;
                if matches!(b.form, Form::Chip(_)) {
                    edge[i] += b.size * 0.6 * b.speed[i].signum();
                }
                if !inside && ground.solid(edge) {
                    hit = Some(i);
                    b.speed[i] *= -b.bounce;
                    for k in (0..3).filter(|k| *k != i) {
                        let rough = if b.form == Form::Puff { 0.98 } else { 0.72 };
                        b.speed[k] *= rough;
                    }
                } else {
                    b.at = next;
                }
            }
            if let Some(axis) = hit {
                match b.form {
                    Form::Chip(_) => {
                        b.spin = b.spin.map(|s| s * 0.5);
                        if axis == 1 && length(b.speed) < 0.5 {
                            b.rests = true;
                            b.speed = [0.; 3];
                        }
                    }
                    Form::Drop => {
                        if before > 2.5 && b.size > 0.012 {
                            left.push((Trail::None, *b));
                        }
                        b.age = b.life;
                    }
                    Form::Spark if b.trail == Trail::Embers => {
                        left.push((Trail::Embers, *b));
                        b.age = b.life;
                    }
                    _ => {}
                }
            }
            if wet && b.form == Form::Drop && b.weight > 0. || !wet && b.form == Form::Bubble {
                b.age = b.life;
            }
            let every = match b.trail {
                Trail::None => continue,
                Trail::Glitter => 0.035,
                Trail::Smoke => 0.05,
                Trail::Embers => 0.045,
            };
            b.owed += dt;
            if b.owed > every {
                b.owed -= every;
                left.push((b.trail, *b));
            }
        }
        self.all.retain(|b| b.age < b.life);
        for (what, from) in left {
            self.leave(what, &from);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const EVENTS: [Event; 32] = [
        Event::Poof,
        Event::Blast,
        Event::GreatBlast,
        Event::FireworkStar,
        Event::FireworkFlash,
        Event::Bubble,
        Event::Splash,
        Event::Wake,
        Event::Speck,
        Event::Hit,
        Event::MagicHit,
        Event::Smoke,
        Event::LargeSmoke,
        Event::Potion,
        Event::Effect,
        Event::Witch,
        Event::WaterDrip,
        Event::LavaDrip,
        Event::Anger,
        Event::Joy,
        Event::Portal,
        Event::Enchanting,
        Event::Flame,
        Event::LavaPop,
        Event::Steam,
        Event::Redstone,
        Event::Snow,
        Event::Slime,
        Event::Crumb,
        Event::RainDrop,
        Event::Footstep,
        Event::Wade,
    ];
    const TASTE: Taste = Taste {
        amount: 1.,
        rain: 0.,
    };
    /// Stone up to a height of 16, and 4 blocks of water in one half.
    fn ground() -> Ground {
        let mut g = Ground::new([32, 48, 32]);
        g.put([0, 0, 0], &[1; 4096]);
        g.put([16, 0, 0], &[1; 4096]);
        g.put(
            [0, 16, 0],
            &std::array::from_fn(|i| if i < 1024 { 9 } else { 0 }),
        );
        g.full(&[false, true]);
        g
    }
    fn birth(event: Event, at: V) -> Birth {
        Birth {
            event,
            stuff: Stuff::Stone,
            at,
            speed: [1., 2., 0.5],
            color: [0.8, 0.4, 0.2],
            tile: Some(3),
        }
    }

    #[test]
    fn everything_shows_and_ends() {
        let g = ground();
        for event in EVENTS {
            let mut p = Particles::default();
            // Some of them only leave something behind now and then.
            for _ in 0..12 {
                p.born(&birth(event, [20., 18., 8.]), TASTE);
            }
            assert!(!p.is_empty(), "{event:?} shows nothing");
            for i in 0..60 * 14 {
                p.step(1. / 60., &g, TASTE);
                let whole = p.all.iter().all(|b| {
                    b.at.iter().chain(&b.speed).all(|n| n.is_finite()) && b.size.is_finite()
                });
                assert!(whole, "{event:?} at {i}");
            }
            assert!(p.is_empty(), "{event:?} never ends");
        }
    }

    #[test]
    fn pieces_come_to_rest_on_the_ground() {
        let g = ground();
        let mut p = Particles::default();
        for _ in 0..40 {
            p.born(&birth(Event::Crumb, [20., 18., 8.]), TASTE);
        }
        for _ in 0..100 {
            p.step(1. / 60., &g, TASTE);
        }
        let chips: Vec<_> = p
            .all
            .iter()
            .filter(|b| matches!(b.form, Form::Chip(_)))
            .collect();
        let resting = chips.iter().filter(|b| b.rests).count();
        assert!(
            resting * 10 > chips.len() * 8,
            "{resting} of {}",
            chips.len()
        );
        for b in chips {
            assert!(b.at[1] > 16. && b.at[1] < 16.2, "{}", b.at[1]);
        }
    }

    #[test]
    fn water_stops_drops_and_sparks_but_not_bubbles() {
        let g = ground();
        let mut p = Particles::default();
        for event in [Event::Splash, Event::Hit] {
            p.born(&birth(event, [8., 18.5, 8.]), TASTE);
        }
        p.step(0.05, &g, TASTE);
        let dry = |b: &&Bit| matches!(b.form, Form::Drop | Form::Spark);
        assert_eq!(p.all.iter().filter(dry).count(), 0);
        let mut p = Particles::default();
        p.born(&birth(Event::Bubble, [8., 17., 8.]), TASTE);
        p.step(0.05, &g, TASTE);
        assert!(!p.is_empty());
        for _ in 0..600 {
            p.step(1. / 60., &g, TASTE);
            assert!(p.all.iter().all(|b| b.at[1] < 20.1), "a bubble in the air");
        }
    }

    #[test]
    fn moving_the_world_keeps_them_in_place() {
        let mut p = Particles::default();
        p.born(&birth(Event::Portal, [20., 18., 8.]), TASTE);
        p.born(&birth(Event::Smoke, [20., 18., 8.]), TASTE);
        p.shift([16., 0., -16.]);
        let smoke = p.all.iter().find(|b| b.path.is_none()).unwrap();
        assert!((smoke.at[0] - 4.).abs() < 0.5 && (smoke.at[2] - 24.).abs() < 0.5);
        let home = p.all.iter().find_map(|b| b.path).unwrap();
        assert_eq!(home, [4., 18., 24.]);
    }

    #[test]
    fn a_crowd_stays_within_its_limits() {
        let g = ground();
        let mut p = Particles::default();
        for _ in 0..100 {
            p.born(&birth(Event::GreatBlast, [20., 24., 8.]), TASTE);
        }
        let start = std::time::Instant::now();
        for _ in 0..60 {
            p.step(1. / 60., &g, TASTE);
        }
        println!("{:.2} ms each", start.elapsed().as_secs_f32() * 1000. / 60.);
        assert!(p.all.len() <= PUFFS + CHIPS + OTHERS);
        let pieces = p.shapes([20., 20., 20.], [0.; 3], false, &g);
        assert!(!pieces.soft.is_empty());
    }
}
