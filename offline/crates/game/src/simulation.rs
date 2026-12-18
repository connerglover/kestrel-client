//! One settled player on default flat terrain, with sparse local edits.
//! Assumes loaded dry ground, normal attributes, full hunger and no effects.
use crate::{
    camera, collision, flat,
    input::{self, Keys},
    look, motion, ray,
};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug)]
pub enum Action {
    Break,
    Place(u8),
}

#[derive(Debug)]
pub struct Simulation {
    pub feet: [f64; 3],
    pub velocity: [f64; 3],
    pub yaw: f32,
    pub pitch: f32,
    pub grounded: bool,
    pub wall: bool,
    keys: Keys,
    tap: u8,
    sprint: u16,
    jump_delay: u8,
    edits: BTreeMap<[i32; 3], u8>,
}

impl Default for Simulation {
    fn default() -> Self {
        let mut velocity = [0.; 3];
        motion::drag(&mut velocity, true, 0.6);
        Self {
            feet: [0.5, 4., 0.5],
            velocity,
            yaw: 0.,
            pitch: 0.,
            grounded: true,
            wall: false,
            keys: Keys::default(),
            tap: 0,
            sprint: 0,
            jump_delay: 0,
            edits: BTreeMap::new(),
        }
    }
}

impl Simulation {
    pub fn block(&self, p: [i32; 3]) -> u8 {
        self.edits
            .get(&p)
            .copied()
            .unwrap_or_else(|| flat::block(p[1]))
    }

    pub fn eye(&self) -> [f64; 3] {
        let [x, y, z] = self.feet;
        // PlayerEntity.java:1693–1704
        [
            x,
            y + f64::from(if self.keys.sneak {
                1.62_f32 - 0.08
            } else {
                1.62
            }),
            z,
        ]
    }

    pub fn turn(&mut self, dx: i32, dy: i32) {
        look::turn(&mut self.yaw, &mut self.pitch, dx, dy, 0.5, false);
    }

    pub fn trace(&self, direction: [f64; 3], reach: f64) -> Option<ray::Hit> {
        ray::cast(self.eye(), direction, reach, |x, y, z| {
            self.block([x, y, z]) != 0
        })
    }

    /// One fresh creative click. No held repeat, inventory, entities or network.
    /// GameRenderer:326–345, ClientPlayerInteractionManager:97–115,251–252,
    /// BlockItem:29–75 and World:2632–2644 in the supplied source.
    pub fn click(&mut self, action: Action) -> Option<[i32; 3]> {
        let hit = self.trace(camera::direction(self.yaw, self.pitch), 5.)?;
        let mut p = hit.block;
        let id = match action {
            Action::Break => 0,
            Action::Place(id @ (1 | 2 | 3 | 5 | 7)) => {
                for (coord, n) in p.iter_mut().zip(hit.normal) {
                    *coord += n;
                }
                if self.block(p) != 0 || self.overlaps(p) {
                    return None;
                }
                id
            }
            _ => return None,
        };
        if !(0..256).contains(&p[1]) {
            return None;
        }
        if flat::block(p[1]) == id {
            self.edits.remove(&p);
        } else {
            self.edits.insert(p, id);
        }
        Some(p)
    }

    fn overlaps(&self, p: [i32; 3]) -> bool {
        let [x, y, z] = self.feet;
        let r = f64::from(0.6_f32) / 2.;
        let [a, b, c] = p.map(f64::from);
        x + r > a
            && x - r < a + 1.
            && y + f64::from(1.8_f32) > b
            && y < b + 1.
            && z + r > c
            && z - r < c + 1.
    }

    pub fn sprinting(&self) -> bool {
        self.sprint > 0
    }

    // ClientPlayerEntity.java:502–590. Sprint key and rising forward taps.
    fn sample(&mut self, keys: Keys) -> [f32; 2] {
        self.tap = self.tap.saturating_sub(1);
        self.sprint = self.sprint.saturating_sub(1);
        let axes = input::axes(keys);
        let forward = axes[1] >= 0.8;
        let rising = self.grounded && !self.keys.sneak && input::axes(self.keys)[1] < 0.8;
        if forward && !self.sprinting() {
            if keys.sprint || (rising && self.tap > 0) {
                self.sprint = 600;
            } else if rising {
                self.tap = 7;
            }
        }
        if !forward || self.wall {
            self.sprint = 0;
        }
        self.keys = keys;
        axes
    }

    /// LivingEntity:1416–1481, PlayerEntity:459–470, Entity:408–619.
    pub fn tick(&mut self, keys: Keys) {
        let was_running = self.sprinting();
        let axes = self.sample(keys);
        let running = self.sprinting();
        let ground = self.grounded;
        for v in &mut self.velocity {
            if v.abs() < 0.005 {
                *v = 0.;
            }
        }
        self.jump_delay = self.jump_delay.saturating_sub(1);
        if !keys.jump {
            self.jump_delay = 0;
        } else if ground && self.jump_delay == 0 {
            motion::jump(&mut self.velocity, self.yaw, running);
            self.jump_delay = 10;
        }
        motion::accelerate(
            &mut self.velocity,
            axes,
            self.yaw,
            ground,
            if ground { running } else { was_running },
            0.6,
        );
        let solid = |x, y, z| self.block([x, y, z]) != 0;
        let requested = if ground && keys.sneak {
            collision::sneak(self.feet, self.velocity, solid)
        } else {
            self.velocity
        };
        let moved = collision::resolve(self.feet, requested, solid);
        self.grounded = requested[1] < 0. && requested[1] != moved[1];
        self.wall = requested[0] != moved[0] || requested[2] != moved[2];
        for axis in 0..3 {
            self.feet[axis] += moved[axis];
            if moved[axis] != requested[axis] {
                self.velocity[axis] = 0.;
            }
        }
        motion::drag(&mut self.velocity, ground, 0.6);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn close(x: f64, y: f64) {
        assert!((x - y).abs() < 1e-10, "{x} != {y}");
    }

    #[test]
    fn independent_ground_predictions() {
        for (sprint, first, last) in [
            (false, 0.09799998998641968, 4.0575807523492),
            (true, 0.1273999810218811, 5.274854731267547),
        ] {
            let mut sim = Simulation::default();
            for t in 1..=20 {
                sim.tick(Keys {
                    forward: true,
                    sprint,
                    ..Keys::default()
                });
                assert!(sim.grounded);
                if t == 1 {
                    close(sim.feet[2] - 0.5, first);
                }
            }
            close(sim.feet[2] - 0.5, last);
        }
    }

    #[test]
    fn airborne_threshold_landing_and_sprint() {
        let mut sim = Simulation::default();
        for t in 1..=12 {
            sim.tick(Keys {
                forward: true,
                sprint: true,
                jump: t == 1,
                ..Keys::default()
            });
            assert_eq!(sim.grounded, t == 12);
            match t {
                1 => close(sim.feet[1] - 4., 0.41999998688697815),
                5 | 6 => close(sim.feet[1] - 4., 1.2491870787446813),
                11 => close(sim.feet[1] - 4., 0.10408037809303733),
                12 => {
                    close(sim.feet[1], 4.);
                    close(sim.feet[2] - 0.5, 2.875829105211351);
                }
                _ => {}
            }
        }
    }

    #[test]
    fn double_tap_and_sneak_cancel() {
        let mut s = Simulation::default();
        let walk = Keys {
            forward: true,
            ..Keys::default()
        };
        s.tick(walk);
        assert!(!s.sprinting());
        s.tick(Keys::default());
        s.tick(walk);
        assert!(s.sprinting());
        s.tick(Keys {
            sneak: true,
            ..walk
        });
        assert!(!s.sprinting());
    }

    #[test]
    fn view_place_collide_break_and_unblock() {
        let mut s = Simulation::default();
        s.turn(0, -200);
        assert_eq!(s.click(Action::Place(5)), Some([0, 4, 3]));
        assert_eq!(s.click(Action::Break), Some([0, 4, 3]));
        assert_eq!(s.click(Action::Place(1)), Some([0, 4, 3]));
        for _ in 0..20 {
            s.tick(Keys {
                forward: true,
                ..Keys::default()
            });
        }
        assert!(s.wall);
        close(s.feet[2], 3. - f64::from(0.6_f32) / 2.);
        s.turn(0, -400);
        assert_eq!(s.click(Action::Place(5)), None);
        assert_eq!(s.click(Action::Break), Some([0, 3, 2]));
        for _ in 0..8 {
            s.tick(Keys::default());
        }
        close(s.feet[1], 3.);
    }
}
