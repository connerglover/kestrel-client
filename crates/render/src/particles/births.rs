//! What every event turns into. Sizes are in blocks, which are a meter, and
//! speeds in blocks per second.
use super::{Birth, Bit, Event, Form, Particles, Stuff, Taste, Trail, V, plus};

const LUMP: V = [1., 0.8, 0.9];
const SPLINTER: V = [0.3, 0.35, 2.1];
const SHARD: V = [1.5, 0.14, 1.1];
const FLAKE: V = [1.3, 0.05, 0.9];

/// How a kind of ground breaks up: shape and size of its pieces, how many
/// smaller ones come along, and how dense its dust is.
fn breaks(stuff: Stuff) -> (V, f32, usize, f32) {
    match stuff {
        Stuff::Stone => (LUMP, 0.034, 2, 0.34),
        Stuff::Earth => (LUMP, 0.030, 2, 0.30),
        Stuff::Sand => (LUMP, 0.014, 3, 0.42),
        Stuff::Snow => (LUMP, 0.026, 2, 0.40),
        Stuff::Wood => (SPLINTER, 0.026, 1, 0.16),
        Stuff::Metal => (SHARD, 0.024, 1, 0.05),
        Stuff::Glass => (SHARD, 0.034, 2, 0.03),
        Stuff::Plant => (FLAKE, 0.040, 1, 0.),
        Stuff::Cloth => (LUMP, 0.022, 1, 0.12),
        Stuff::Water => (LUMP, 0., 0, 0.),
    }
}

impl Particles {
    /// A direction, evenly spread.
    fn any_way(&mut self) -> V {
        let up = self.dice.both();
        let turn = self.dice.roll() * std::f32::consts::TAU;
        let flat = (1. - up * up).sqrt();
        [flat * turn.cos(), up, flat * turn.sin()]
    }
    /// Somewhere between two numbers.
    fn within(&mut self, low: f32, high: f32) -> f32 {
        low + (high - low) * self.dice.roll()
    }
    fn chance(&mut self, of: f32) -> bool {
        self.dice.roll() < of
    }
    /// A whole number that is right on average.
    fn some(&mut self, count: f32) -> usize {
        (count + self.dice.roll()) as usize
    }
    fn near(&mut self, at: V, by: f32) -> V {
        let way = self.any_way();
        let far = by * self.dice.roll();
        plus(at, way, far)
    }
    #[allow(clippy::too_many_arguments)]
    fn puff(&mut self, at: V, speed: V, size: f32, grow: f32, life: f32, power: f32, color: V) {
        let (size, life) = (size * self.within(0.75, 1.3), life * self.within(0.75, 1.3));
        self.add(Bit {
            at,
            speed,
            life,
            size,
            grow,
            color,
            power,
            drag: 2.2,
            weight: -0.03,
            light: 1.,
            ..Default::default()
        });
    }
    fn chip(&mut self, from: &Birth, speed: V, shape: V, size: f32) {
        let spin = self.any_way();
        let turn = self.any_way();
        let fast = self.within(4., 16.);
        // Leaves and petals sail down.
        let thin = shape[1] < 0.1;
        let life = self.within(2.2, 4.5);
        self.add(Bit {
            form: Form::Chip(shape),
            at: from.at,
            speed,
            life,
            size,
            color: from.color,
            tile: from.tile,
            weight: if thin { 0.35 } else { 1. },
            drag: if thin { 2.6 } else { 0.35 },
            light: if thin { 0.8 } else { 0. },
            bounce: if thin { 0.05 } else { 0.32 },
            turn: turn.map(|t| t * 3.),
            spin: spin.map(|s| s * fast),
            ..Default::default()
        });
    }
    fn drop(&mut self, at: V, speed: V, size: f32) {
        self.add(Bit {
            form: Form::Drop,
            at,
            speed,
            life: 4.,
            size,
            weight: 1.,
            drag: 0.25,
            ..Default::default()
        });
    }
    /// Hot metal, embers and the like.
    #[allow(clippy::too_many_arguments)]
    fn spark(
        &mut self,
        at: V,
        speed: V,
        size: f32,
        life: f32,
        heat: f32,
        weight: f32,
        trail: Trail,
    ) {
        self.add(Bit {
            form: Form::Spark,
            at,
            speed,
            life,
            size,
            heat,
            cool: heat * 0.75 / life,
            weight,
            drag: 0.9,
            bounce: 0.45,
            trail,
            ..Default::default()
        });
    }
    /// A light that floats.
    fn mote(&mut self, at: V, speed: V, size: f32, life: f32, color: V, power: f32) {
        self.add(Bit {
            form: Form::Mote,
            at,
            speed,
            life,
            size,
            color,
            power,
            heat: -1.,
            drag: 1.4,
            light: 1.,
            ..Default::default()
        });
    }
    /// Dust in the color of what it comes from.
    fn dust(&mut self, from: &Birth, speed: V, size: f32, life: f32, power: f32) {
        let at = self.near(from.at, 0.08);
        // Fine powder looks paler than what it was.
        self.puff(
            at,
            speed,
            size,
            3.6,
            life,
            power,
            from.color.map(|c| c * 0.9 + 0.1),
        );
        let last = self.all.last_mut().unwrap();
        last.tile = from.tile;
        last.weight = 0.012;
        last.drag = 3.2;
    }

    pub fn born(&mut self, b: &Birth, taste: Taste) {
        let amount = taste.amount;
        let up = |v: f32| [0., v, 0.];
        match b.event {
            Event::Poof => {
                for _ in 0..self.some(1.4 * amount) {
                    let way = self.any_way();
                    let at = self.near(b.at, 0.12);
                    let speed = plus(b.speed.map(|v| v * 0.6), way, 0.4);
                    let gray = self.within(0.45, 0.62);
                    self.puff(at, speed, 0.17, 3., 1.3, 0.42, [gray; 3]);
                }
            }
            Event::Blast => self.blast(b.at, 0.45, amount),
            Event::GreatBlast => self.blast(b.at, 1., amount),
            Event::FireworkStar => {
                let life = self.within(2.2, 2.9);
                let size = self.within(0.022, 0.032);
                self.add(Bit {
                    form: Form::Spark,
                    at: b.at,
                    speed: b.speed,
                    life,
                    size,
                    color: b.color,
                    power: 9.,
                    heat: -1.,
                    drag: 1.75,
                    weight: 0.1,
                    bounce: 0.3,
                    trail: Trail::Glitter,
                    ..Default::default()
                });
            }
            Event::FireworkFlash => {
                self.flash(b.at, 34., b.color.map(|c| 2. + c * 14.), 0.55);
                self.mote(
                    b.at,
                    [0.; 3],
                    1.1,
                    0.16,
                    b.color.map(|c| 0.5 + c * 0.5),
                    16.,
                );
                for _ in 0..self.some(7. * amount) {
                    let way = self.any_way();
                    let at = plus(b.at, way, 0.5);
                    self.puff(at, way.map(|v| v * 2.2), 0.45, 3.4, 3.4, 0.12, [0.5; 3]);
                }
            }
            Event::Bubble => {
                let life = self.within(1.5, 4.);
                let size = self.within(0.012, 0.045);
                self.add(Bit {
                    form: Form::Bubble,
                    at: b.at,
                    speed: b.speed.map(|v| v * 0.5),
                    life,
                    size,
                    weight: -0.14,
                    drag: 4.,
                    light: 0.6,
                    ..Default::default()
                });
            }
            Event::Splash => {
                for _ in 0..self.some(2.4 * amount) {
                    let way = self.any_way();
                    let mut speed = plus(b.speed, way, 0.9);
                    speed[1] = speed[1].abs() + self.within(0.4, 2.6);
                    let size = self.within(0.007, 0.02);
                    let at = self.near(b.at, 0.05);
                    self.drop(at, speed, size);
                }
                if self.chance(0.22 * amount) {
                    self.puff(b.at, up(0.7), 0.09, 3.2, 0.7, 0.13, [0.85; 3]);
                }
            }
            Event::Wake => {
                let size = self.within(0.006, 0.012);
                let mut speed = b.speed.map(|v| v * 0.8);
                speed[1] = self.within(0.5, 1.4);
                self.drop(b.at, speed, size);
            }
            Event::RainDrop => {
                for _ in 0..self.some(2.2 * amount) {
                    let mut speed = self.any_way().map(|v| v * 0.9);
                    speed[1] = self.within(0.6, 1.7);
                    self.drop(b.at, speed, 0.006);
                }
            }
            Event::Speck => {
                let speed = self.any_way().map(|v| v * 0.05);
                let color = b.color.map(|c| c * 0.8 + 0.12);
                self.puff(b.at, speed, 0.011, 1., 4., 0.75, color);
                self.all.last_mut().unwrap().weight = 0.;
            }
            Event::Hit => {
                for _ in 0..self.some(1.3 * amount) {
                    let way = self.any_way();
                    let fast = self.within(1.5, 5.);
                    let mut speed = plus(b.speed, way, fast);
                    speed[1] += 1.6;
                    let (size, life) = (self.within(0.005, 0.011), self.within(0.2, 0.65));
                    let hot = self.within(0.85, 1.25);
                    self.spark(b.at, speed, size, life, hot, 0.8, Trail::None);
                }
            }
            Event::MagicHit => {
                for _ in 0..self.some(1.2 * amount) {
                    let way = self.any_way();
                    let fast = self.within(1., 3.5);
                    let life = self.within(0.35, 0.9);
                    let size = self.within(0.005, 0.010);
                    self.add(Bit {
                        form: Form::Spark,
                        at: b.at,
                        speed: plus(b.speed, way, fast),
                        life,
                        size,
                        color: [0.22, 0.62, 1.],
                        power: 9.,
                        heat: -1.,
                        drag: 3.4,
                        weight: -0.02,
                        light: 1.,
                        ..Default::default()
                    });
                }
            }
            Event::Smoke => {
                let speed = plus(b.speed.map(|v| v * 0.5), up(0.42), 1.);
                let gray = self.within(0.16, 0.30);
                self.puff(b.at, speed, 0.045, 4.2, 2.1, 0.20, [gray; 3]);
            }
            Event::LargeSmoke => {
                let speed = plus(b.speed.map(|v| v * 0.5), up(0.85), 1.);
                let gray = self.within(0.07, 0.17);
                let at = self.near(b.at, 0.1);
                self.puff(at, speed, 0.16, 4.6, 3.2, 0.30, [gray; 3]);
                if self.chance(0.35 * amount) {
                    self.ember(b.at);
                }
            }
            Event::Potion | Event::Effect | Event::Witch => {
                let faint = if b.event == Event::Potion { 1. } else { 0.55 };
                let speed = b.speed.map(|v| v * 0.55);
                self.puff(b.at, speed, 0.085, 3.6, 1.5, 0.10 * faint, b.color);
                self.all.last_mut().unwrap().heat = -0.15;
                if self.chance(0.55 * amount * faint) {
                    let at = self.near(b.at, 0.1);
                    let (way, size) = (self.any_way(), self.within(0.004, 0.008));
                    let life = self.within(0.7, 1.6);
                    let speed = plus(speed, way, 0.25);
                    self.mote(at, speed, size, life, b.color, 5.);
                }
            }
            Event::WaterDrip => {
                // It gathers under the ceiling before it falls.
                let wait = self.within(0.5, 1.4);
                self.drop(b.at, [0.; 3], 0.016);
                self.all.last_mut().unwrap().age = -wait;
            }
            Event::LavaDrip => {
                let wait = self.within(0.6, 1.6);
                self.spark(b.at, [0.; 3], 0.024, 3., 1.05, 1., Trail::Embers);
                let last = self.all.last_mut().unwrap();
                (last.age, last.cool, last.bounce) = (-wait, 0.12, 0.);
            }
            Event::Anger => {
                // Steam and heat, as from something about to boil over.
                for _ in 0..self.some(7. * amount) {
                    let way = self.any_way();
                    let at = plus(b.at, way, 0.16);
                    let speed = [way[0] * 0.55, self.within(0.7, 1.6), way[2] * 0.55];
                    self.puff(at, speed, 0.065, 4.4, 1.2, 0.42, [0.085, 0.06, 0.055]);
                    let last = self.all.last_mut().unwrap();
                    (last.heat, last.cool) = (0.62, 1.5);
                }
                for _ in 0..self.some(9. * amount) {
                    let at = self.near(b.at, 0.2);
                    self.ember(at);
                }
            }
            Event::Joy => {
                // Pollen in the sun.
                for _ in 0..self.some(3. * amount) {
                    let at = self.near(b.at, 0.16);
                    let mut speed = self.any_way().map(|v| v * 0.22);
                    speed[1] += 0.16;
                    let (size, life) = (self.within(0.005, 0.012), self.within(1.4, 3.2));
                    let gold = self.within(0.35, 1.);
                    self.mote(at, speed, size, life, [gold, 0.95, 0.22], 2.6);
                }
            }
            Event::Portal | Event::Enchanting => {
                let portal = b.event == Event::Portal;
                let life = if portal {
                    self.within(2., 2.5)
                } else {
                    self.within(1.5, 2.)
                };
                let count = self.some(if portal { 1.6 } else { 2.6 } * amount).max(1);
                for i in 0..count {
                    // A few follow each other closely, like a wisp.
                    let off = self.any_way().map(|v| v * 0.05 * i as f32);
                    let late = life * (1. + 0.035 * i as f32);
                    let size = self.within(0.006, 0.013) * if portal { 1.25 } else { 1. };
                    let mix = self.dice.roll();
                    let color = if portal {
                        [0.42 + 0.3 * mix, 0.10 + 0.08 * mix, 1.]
                    } else {
                        [0.62 + 0.38 * mix, 0.62, 1. - 0.62 * mix]
                    };
                    self.mote(plus(b.at, off, 1.), b.speed, size, late, color, 4.5);
                    let last = self.all.last_mut().unwrap();
                    last.path = Some(plus(b.at, off, 1.));
                    last.weight = if portal { 0. } else { 1. };
                }
            }
            Event::Flame => {
                let life = self.within(0.4, 0.8);
                let size = self.within(0.04, 0.065);
                self.add(Bit {
                    form: Form::Flame,
                    at: b.at,
                    speed: plus(b.speed.map(|v| v * 0.8), up(0.15), 1.),
                    life,
                    size,
                    drag: 1.5,
                    weight: -0.02,
                    ..Default::default()
                });
                if self.chance(0.12 * amount) {
                    self.ember(b.at);
                }
            }
            Event::LavaPop => {
                let mut speed = b.speed;
                speed[1] = speed[1].max(3.);
                for i in 0..self.some(1. + 1.4 * amount) {
                    let way = self.any_way();
                    let own = plus(speed, way, 0.9 * i as f32);
                    let size = if i == 0 {
                        0.045
                    } else {
                        self.within(0.012, 0.024)
                    };
                    self.spark(b.at, own, size, 2.6, 1.2, 0.8, Trail::Embers);
                }
            }
            Event::Steam => {
                let speed = plus(b.speed.map(|v| v * 0.7), up(0.4), 1.);
                self.puff(b.at, speed, 0.13, 4., 1.8, 0.26, [0.86; 3]);
            }
            Event::Redstone => {
                let at = self.near(b.at, 0.03);
                self.puff(at, b.speed.map(|v| v * 0.6), 0.024, 4., 1.4, 0.32, b.color);
                self.all.last_mut().unwrap().heat = -0.4;
                if self.chance(0.6 * amount) {
                    let speed = self.any_way().map(|v| v * 0.15);
                    let life = self.within(0.5, 1.1);
                    self.mote(at, speed, 0.006, life, b.color, 5.);
                }
            }
            Event::Snow => {
                for _ in 0..self.some(1.6 * amount) {
                    let way = self.any_way();
                    let speed = plus(b.speed, way, 0.7);
                    let size = self.within(0.008, 0.02);
                    let snow = Birth {
                        color: [1.; 3],
                        ..*b
                    };
                    self.chip(&snow, speed, LUMP, size);
                }
                if self.chance(0.5 * amount) {
                    self.puff(
                        b.at,
                        b.speed.map(|v| v * 0.4),
                        0.07,
                        3.6,
                        1.2,
                        0.24,
                        [0.92; 3],
                    );
                }
            }
            Event::Slime => {
                for _ in 0..self.some(1.4 * amount) {
                    let way = self.any_way();
                    let size = self.within(0.012, 0.034);
                    self.chip(b, plus(b.speed, way, 0.8), LUMP, size);
                    self.all.last_mut().unwrap().bounce = 0.1;
                }
            }
            Event::Crumb => {
                let (shape, size, small, dusty) = breaks(b.stuff);
                let way = self.any_way();
                let own = size * self.within(0.65, 1.5);
                self.chip(b, plus(b.speed, way, 0.5), shape, own);
                for _ in 0..self.some(small as f32 * amount) {
                    let way = self.any_way();
                    let tiny = size * self.within(0.18, 0.45);
                    let fast = self.within(0.6, 1.8);
                    self.chip(b, plus(b.speed.map(|v| v * 1.2), way, fast), shape, tiny);
                }
                if dusty > 0. && self.chance(0.26 * amount) {
                    self.dust(b, b.speed.map(|v| v * 0.45), 0.13, 1.9, dusty);
                }
            }
            Event::Footstep => self.step_on(b, amount),
            Event::Wade => {
                for _ in 0..self.some(5. * amount) {
                    let mut speed = plus(b.speed.map(|v| v * 0.5), self.any_way(), 1.1);
                    speed[1] = self.within(0.9, 2.4);
                    let (size, at) = (self.within(0.006, 0.016), self.near(b.at, 0.22));
                    self.drop([at[0], b.at[1], at[2]], speed, size);
                }
            }
        }
    }
    fn step_on(&mut self, b: &Birth, amount: f32) {
        // Dust, little pieces, and how high they get.
        let (dusty, pieces, high) = match b.stuff {
            Stuff::Sand => (0.46, 4., 1.3),
            Stuff::Snow => (0.36, 5., 1.5),
            Stuff::Earth => (0.28, 2.2, 1.3),
            Stuff::Stone => (0.11, 0.5, 0.9),
            Stuff::Wood => (0.05, 0.3, 0.7),
            Stuff::Plant => (0., 1.2, 1.2),
            Stuff::Cloth => (0.03, 0., 0.6),
            Stuff::Metal | Stuff::Glass => (0., 0., 0.),
            Stuff::Water => {
                for _ in 0..self.some(7. * amount) {
                    let mut speed = plus(b.speed.map(|v| v * 0.4), self.any_way(), 1.2);
                    speed[1] = self.within(0.5, 1.7);
                    let (size, at) = (self.within(0.005, 0.012), self.near(b.at, 0.12));
                    self.drop([at[0], b.at[1] + 0.02, at[2]], speed, size);
                }
                return;
            }
        };
        let (shape, size, ..) = breaks(b.stuff);
        // Feet push back against the way they go.
        let back = b.speed.map(|v| v * -0.18);
        if dusty > 0. {
            for _ in 0..self.some(1.8 * amount) {
                let way = self.any_way();
                let speed = [back[0] + way[0] * 0.4, 0.16, back[2] + way[2] * 0.4];
                self.dust(b, speed, 0.075, 1.5, dusty);
            }
        }
        for _ in 0..self.some(pieces * amount) {
            let way = self.any_way();
            let lift = self.within(0.4, 1.) * high;
            let speed = [
                back[0] * 1.6 + way[0] * 0.6,
                lift,
                back[2] * 1.6 + way[2] * 0.6,
            ];
            let tiny = size * self.within(0.25, 0.6);
            self.chip(b, speed, shape, tiny);
        }
    }
    fn ember(&mut self, at: V) {
        let way = self.any_way();
        let speed = [way[0] * 0.5, self.within(0.7, 1.9), way[2] * 0.5];
        let (size, life) = (self.within(0.0035, 0.0075), self.within(0.8, 2.4));
        let hot = self.within(0.75, 1.05);
        self.spark(at, speed, size, life, hot, -0.03, Trail::None);
        let last = self.all.last_mut().unwrap();
        (last.light, last.drag) = (1.6, 1.8);
    }
    fn blast(&mut self, at: V, scale: f32, amount: f32) {
        self.flash(
            at,
            12. + 20. * scale,
            [30., 13., 4.].map(|c| c * scale),
            0.5,
        );
        // Burning gas that turns into dark smoke as it cools.
        for _ in 0..self.some(26. * scale * amount) {
            let mut way = self.any_way();
            way[1] = way[1] * 0.75 + 0.25;
            let fast = self.within(1., 9.) * scale.sqrt();
            let start = self.within(0., 0.7) * scale;
            let gray = self.within(0.05, 0.13);
            let place = plus(at, way, start);
            let speed = way.map(|v| v * fast);
            self.puff(place, speed, 0.62 * scale.sqrt(), 2.7, 2.9, 0.62, [gray; 3]);
            let hot = self.within(0.95, 1.4);
            let cool = self.within(1.5, 3.2);
            let last = self.all.last_mut().unwrap();
            (last.heat, last.cool, last.drag, last.weight) = (hot, cool, 4., -0.05);
        }
        // Dust that runs along the ground.
        for _ in 0..self.some(12. * scale * amount) {
            let turn = self.dice.roll() * std::f32::consts::TAU;
            let fast = self.within(4., 9.) * scale;
            let speed = [turn.cos() * fast, 0.6, turn.sin() * fast];
            self.puff(
                at,
                speed,
                0.45 * scale.sqrt(),
                3.4,
                3.2,
                0.24,
                [0.36, 0.33, 0.30],
            );
            self.all.last_mut().unwrap().drag = 3.;
        }
        for i in 0..self.some(120. * scale * amount) {
            let mut way = self.any_way();
            way[1] = way[1] * 0.8 + 0.2;
            let fast = self.within(5., 19.) * scale.sqrt();
            let (size, life) = (self.within(0.006, 0.016), self.within(0.5, 1.7));
            let trail = if i % 13 == 0 {
                Trail::Smoke
            } else {
                Trail::None
            };
            self.spark(at, way.map(|v| v * fast), size, life, 1.25, 0.75, trail);
        }
    }
    /// What something in motion leaves behind, or turns into when it lands.
    pub(super) fn leave(&mut self, what: Trail, from: &Bit) {
        let gone = from.age >= from.life;
        match what {
            Trail::Glitter => {
                // Burning metal that crackles as it falls behind.
                if from.age > from.life * 0.72 {
                    return;
                }
                let speed = plus(from.speed.map(|v| v * 0.12), self.any_way(), 0.22);
                let size = from.size * self.within(0.22, 0.5);
                let life = self.within(0.35, 1.05);
                let [r, g, b] = from.color.map(|c| c * 0.6 + 0.4);
                let color = [r, g * 0.92, b * 0.8];
                self.mote(from.at, speed, size, life, color, 4.);
                let last = self.all.last_mut().unwrap();
                (last.weight, last.light) = (0.05, 0.3);
            }
            Trail::Smoke if gone => {
                self.puff(from.at, [0., 0.6, 0.], 0.04, 3.5, 0.8, 0.12, [0.8; 3]);
            }
            Trail::Smoke => {
                self.puff(from.at, [0., 0.2, 0.], 0.05, 4., 1.6, 0.14, [0.2; 3]);
            }
            Trail::Embers if gone => {
                // Molten rock splashes and smokes where it lands.
                for _ in 0..3 {
                    let mut speed = self.any_way().map(|v| v * 1.3);
                    speed[1] = speed[1].abs() + 0.8;
                    let (size, life) = (from.size * 0.32, self.within(0.3, 0.8));
                    let hot = from.heat.max(0.5);
                    self.spark(from.at, speed, size, life, hot, 0.8, Trail::None);
                }
                self.puff(from.at, [0., 0.35, 0.], 0.05, 4., 1.8, 0.2, [0.15; 3]);
            }
            Trail::Embers => {
                if from.age > 0. && self.chance(0.6) {
                    let speed = plus(from.speed.map(|v| v * 0.3), self.any_way(), 0.4);
                    let life = self.within(0.3, 0.8);
                    self.spark(
                        from.at,
                        speed,
                        from.size * 0.16,
                        life,
                        0.95,
                        0.2,
                        Trail::None,
                    );
                }
            }
            // A drop breaks into smaller ones.
            Trail::None => {
                for _ in 0..3 {
                    let mut speed = self.any_way().map(|v| v * 0.8);
                    speed[1] = self.within(0.5, 1.4);
                    let at = [from.at[0], from.at[1] + 0.02, from.at[2]];
                    self.drop(at, speed, from.size * 0.42);
                }
            }
        }
    }
}
