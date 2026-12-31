//! For a world that Sparrow draws: the client hands it the pictures of the blocks, the blocks
//! and light around the player, and in every frame how the player sees them.
use super::{BlockStateId, Dim, Fluid, Game};
use horizon_client::{blocks::map_color_rgba, chunk::Section, sprites::FrameBlend};
use kestrel_seam as seam;
use std::{
    cell::RefCell,
    collections::HashMap,
    sync::Weak,
    time::{Duration, Instant},
};

/// How many sections Sparrow knows along x and z, and how many it has room for upward.
const WIDE: i32 = 16;
const HIGH: i32 = 24;
/// Light may lag behind for a few frames, but the game may not.
const BUDGET: Duration = Duration::from_micros(1500);

#[derive(Default)]
struct Known {
    /// From which pictures the sheet was made.
    names: Weak<HashMap<u32, String>>,
    /// Which picture each animation shows.
    frames: Vec<Option<FrameBlend>>,
    clock: u64,
    dimension: String,
    corner: [i32; 2],
    /// The sections as Sparrow has them. One without blocks is `Weak::new()`.
    sections: Vec<Option<Weak<Section>>>,
}
thread_local! {
    static KNOWN: RefCell<Known> = RefCell::default();
    /// Where lightning struck, and when. No two do so in the same place at once.
    static STRUCK: RefCell<Vec<([f64; 3], Instant)>> = RefCell::default();
}
fn place(x: i32, z: i32) -> usize {
    ((z * WIDE + x) * HIGH) as usize
}

/// The sections that are still right after the corner moved to `to`.
fn moved(known: &mut Known, to: [i32; 2]) {
    let by = [to[0] - known.corner[0], to[1] - known.corner[1]];
    let mut new = vec![None; place(0, WIDE)];
    for (z, x) in (0..WIDE).flat_map(|z| (0..WIDE).map(move |x| (z, x))) {
        let from = [x + by[0], z + by[1]];
        if known.sections.len() == new.len() && from.iter().all(|n| (0..WIDE).contains(n)) {
            for y in 0..HIGH as usize {
                new[place(x, z) + y] = known.sections[place(from[0], from[1]) + y].take();
            }
        }
    }
    (known.sections, known.corner) = (new, to);
}

impl Game<'_> {
    /// Once a frame, before anything of the world is made ready.
    pub(super) fn kestrel_blocks(&mut self) {
        let hdr = self.renderer.as_ref().is_some_and(|r| r.hdr_on());
        let on = seam::on() && seam::answer(|a| a.world) && !hdr;
        let same = KNOWN.with_borrow(|k| {
            std::ptr::eq(
                k.names.as_ptr(),
                std::sync::Arc::as_ptr(&self.pack.layer_names),
            )
        });
        if on != seam::world() || on && !same {
            seam::set_world(on);
            KNOWN.set(Known::default());
            if on {
                self.kestrel_sheet();
            }
            // Sparrow can't take merged sides.
            self.apply_settings();
            self.all_sections_changed();
        }
        if on && self.title.is_none() {
            KNOWN.with_borrow_mut(|known| {
                self.kestrel_moving(known);
                self.kestrel_cells(known);
            });
        }
    }

    fn kestrel_sheet(&self) {
        let render = &self.pack.render;
        let facts = self.res.facts();
        let kinds = (0..self.pack.assets.registry.len() as u32).map(|i| {
            let f = facts.get(BlockStateId(i));
            let wet = f.fluid == Fluid::Water && !f.solid_render;
            let [r, g, b, _] = map_color_rgba(f.map_color << 2 | 2);
            seam::Kind {
                name: if wet {
                    "minecraft:water".into()
                } else {
                    f.name.to_string()
                },
                solid: f.solid_render,
                light: f.emission,
                color: [r, g, b],
            }
        });
        let names = (0..render.texture_layers)
            .map(|i| self.pack.layer_names.get(&i).cloned().unwrap_or_default());
        let sheet = seam::Sheet {
            edge: render.sprite_size,
            pixels: &render.pixels.get(),
            names: names.collect(),
            kinds: kinds.collect(),
        };
        seam::with(|k| k.sheet(sheet));
        KNOWN.with_borrow_mut(|k| k.names = std::sync::Arc::downgrade(&self.pack.layer_names));
    }

    fn kestrel_moving(&self, known: &mut Known) {
        let clock = self.texture_clock();
        if std::mem::replace(&mut known.clock, clock) == clock {
            return;
        }
        let edge = self.pack.render.sprite_size;
        known
            .frames
            .resize(self.pack.render.animations.len(), None);
        for (a, shown) in self.pack.render.animations.iter().zip(&mut known.frames) {
            let now = a.blend(clock);
            if shown.replace(now) != Some(now) {
                let mut pixels = a.frame_at(now.frame, edge);
                if now.millis > 0 {
                    mix(&mut pixels, &a.frame_at(now.next, edge), now.millis);
                }
                seam::with(|k| k.moving(a.layer as usize, edge, &pixels));
            }
        }
    }

    fn kestrel_cells(&self, known: &mut Known) {
        let Some(p) = &self.player else { return };
        let dimension = self.dim.id();
        if known.dimension != *dimension {
            known.dimension = dimension.to_string();
            known.sections.clear();
        }
        let here = [p.position.x, p.position.z].map(|n| (n / 16.).floor() as i32 - WIDE / 2);
        let far = (0..2).any(|i| (here[i] - known.corner[i]).abs() > 1);
        if known.sections.is_empty() || far {
            moved(known, here);
            seam::with(|k| k.grid(here));
        }
        let start = Instant::now();
        let mut kinds = Box::new([0; 4096]);
        for (z, x) in (0..WIDE).flat_map(|z| (0..WIDE).map(move |x| (z, x))) {
            let column = [known.corner[0] + x, known.corner[1] + z];
            let chunk = self.world.chunks.get_chunk(column[0], column[1]);
            for y in 0..HIGH {
                let section = chunk.and_then(|c| c.sections.get(y as usize));
                let now = section.map_or_else(Weak::new, std::sync::Arc::downgrade);
                let had = &mut known.sections[place(x, z) + y as usize];
                if had.as_ref().is_some_and(|h| h.ptr_eq(&now)) {
                    continue;
                }
                let at = [column[0], y, column[1]];
                match section {
                    Some(s) => {
                        s.unpack(&mut kinds);
                        let light = std::array::from_fn(|i| s.light(i));
                        seam::with(|k| k.cells(at, Ok((&kinds, &light))));
                    }
                    None => {
                        let sky = if self.dim == Dim::Overworld { 15 } else { 0 };
                        seam::with(|k| k.cells(at, Err(sky)));
                    }
                }
                *had = Some(now);
                if start.elapsed() > BUDGET {
                    return;
                }
            }
        }
    }

    /// Just before the frame is drawn.
    pub(in crate::game) fn kestrel_eye(&self, camera: glam::DVec3, sun: f32, partial: f32) {
        use mod_api::client::fog::FogType;
        if !seam::world() || self.title.is_some() {
            return;
        }
        let floor = self.world.bottom_y();
        let cell = camera.floor().as_ivec3();
        let block = self.world.block(cell.x, cell.y, cell.z);
        let (rain, storm) = self.view_weather(partial);
        let cracks = self.crack_stages(camera).into_iter();
        let effect = |name| self.potions.effects.get(name).is_some();
        let eye = seam::Eye {
            at: [camera.x, camera.y - f64::from(floor), camera.z],
            floor,
            sun: (sun / 360.).rem_euclid(1.),
            fluid: match self.camera_submersion(camera.to_array()) {
                FogType::Water => 1,
                FogType::Lava => 2,
                _ if self.res.facts().get(block).solid_render => 3,
                _ => 0,
            },
            rain,
            storm,
            place: match self.dim {
                Dim::Nether => -1,
                Dim::End => 1,
                _ => 0,
            },
            blind: match () {
                () if effect("blindness") => 5.,
                () if effect("darkness") => 15.,
                () => 0.,
            },
            night_sight: self
                .night_vision_intensity(partial)
                .max(self.kestrel_bright()),
            cracks: cracks
                .map(|([x, y, z], stage)| ([x, y - floor, z], stage as i32))
                .collect(),
            lights: self.kestrel_lights(camera, partial, f64::from(floor)),
            bolts: self.kestrel_bolts(f64::from(floor)),
        };
        seam::with(|k| k.eye(eye));
    }

    /// The game forgets a bolt after a few ticks. Its light takes a little longer to fade.
    fn kestrel_bolts(&self, floor: f64) -> Vec<([f64; 3], f32)> {
        STRUCK.with_borrow_mut(|struck| {
            let there = |at: &[f64; 3]| self.bolts.iter().any(|b| b.at == *at);
            struck.retain(|(at, when)| there(at) || when.elapsed().as_secs_f32() < 1.2);
            for b in &self.bolts {
                if struck.iter().all(|(at, _)| *at != b.at) {
                    struck.push((b.at, Instant::now()));
                }
            }
            let shown = struck.iter().map(|&([x, y, z], when)| {
                ([x, y - floor, z], when.elapsed().as_secs_f32())
            });
            shown.filter(|(_, age)| *age < 1.2).collect()
        })
    }

    /// What lights up its surroundings, nearest first, as `lights` in `World.java`.
    fn kestrel_lights(&self, camera: glam::DVec3, partial: f32, floor: f64) -> Vec<seam::Shine> {
        let mut all = Vec::new();
        let mut add = |at: glam::DVec3, toward: glam::Vec3, item, (reach, color): Glow| {
            let far = at.distance_squared(camera);
            if far < 64. * 64. {
                let at = [at.x, at.y - floor, at.z];
                let toward = toward.to_array();
                all.push((
                    far,
                    seam::Shine {
                        at,
                        toward,
                        reach,
                        color,
                        item,
                    },
                ));
            }
        };
        let part = f64::from(partial);
        let shining = self.luminance();
        let aside = |yaw: f32, ahead: f64, side: f64| {
            let (sin, cos) = f64::from(yaw).to_radians().sin_cos();
            glam::DVec3::new(-sin * ahead - cos * side, 0., cos * ahead - sin * side)
        };
        let turned = |yaw: f32, pitch: f32| {
            let ([ys, yc], [ps, pc]) = (
                [yaw.to_radians().sin(), yaw.to_radians().cos()],
                [pitch.to_radians().sin(), pitch.to_radians().cos()],
            );
            glam::Vec3::new(-ys * pc, -ps, yc * pc)
        };
        let none = glam::Vec3::ZERO;
        const FIRE: Glow = (11., [4., 1.7, 0.4]);
        if let Some(p) = self.player.as_ref().filter(|p| !p.spectator) {
            let feet = self
                .previous_position
                .lerp(p.position, self.clock.camera_fraction());
            let feet = glam::DVec3::new(feet.x, feet.y, feet.z);
            if p.fire_ticks > 0 {
                add(feet + glam::DVec3::Y * 0.9, none, false, FIRE);
            }
            let hands = [(self.selected, 1.), (super::shield::OFFHAND_SLOT, -1.)];
            for (slot, side) in hands {
                let glow = { self.stack_in(slot) }.and_then(|s| glow(&s.item, shining.of(&s.item)));
                if let Some(glow) = glow {
                    // Nearer than the hand looks, or the light would end up behind a wall
                    // that the player stands at.
                    let at = match self.own_body_in_view() {
                        true => feet + glam::DVec3::Y * 1.17 + aside(self.yaw, 0.45, side * 0.4),
                        false => camera - glam::DVec3::Y * 0.2 + aside(self.yaw, 0.15, side * 0.2),
                    };
                    add(at, none, true, glow);
                }
            }
        }
        for m in self.mobs.iter().filter(|m| !m.removed) {
            let at = m.previous.lerp(m.position, part);
            let at = glam::DVec3::new(at.x, at.y, at.z);
            let high = f64::from(m.height());
            let up = |by: f64| at + glam::DVec3::Y * by;
            let eyes = |up: f64, out: f32, glow: Glow| {
                let yaw = m.previous_head_yaw + (m.head_yaw - m.previous_head_yaw) * partial;
                let pitch =
                    m.previous_head_pitch + (m.head_pitch - m.previous_head_pitch) * partial;
                let toward = turned(yaw, pitch);
                (
                    at + glam::DVec3::Y * up + (toward * out).as_dvec3(),
                    toward,
                    false,
                    glow,
                )
            };
            let size = m.width();
            let own = match m.kind.id.trim_start_matches("minecraft:") {
                "blaze" => Some((up(high / 2.), none, false, (13., [5., 2.6, 0.7]))),
                "magma_cube" => {
                    let color = [1.4, 0.45, 0.08].map(|n: f32| n * size);
                    Some((up(high / 2.), none, false, (5. + 2. * size, color)))
                }
                _ if m.is_on_fire_by_type() => Some((up(high / 2.), none, false, FIRE)),
                "enderman" => Some(eyes(2.55, 0.3, (8., [1.5, 0.45, 2.2]))),
                "spider" | "cave_spider" => {
                    Some(eyes(high * 0.6, size * 0.7, (7., [2.2, 0.12, 0.08])))
                }
                "glow_squid" => Some((up(high / 2.), none, false, (6., [0.3, 1.6, 1.4]))),
                _ => None,
            };
            if let Some((at, toward, item, glow)) = own {
                add(at, toward, item, glow);
            }
            let yaw = m.previous_yaw + (m.yaw - m.previous_yaw) * partial;
            for (item, side) in [(m.extra.main_hand_id(), 0.4), (m.extra.off_hand_id(), -0.4)] {
                if let Some(glow) = item.and_then(|i| glow(i, shining.of(i))) {
                    add(up(high * 0.65) + aside(yaw, 0.45, side), none, true, glow);
                }
            }
        }
        for one in &self.dropped {
            if let Some(glow) = glow(&one.stack.item, shining.of(&one.stack.item)) {
                let at = one.previous.lerp(one.position, part);
                add(glam::DVec3::new(at.x, at.y + 0.4, at.z), none, true, glow);
            }
        }
        all.sort_by(|a, b| a.0.total_cmp(&b.0));
        all.truncate(24);
        all.into_iter().map(|(_, shine)| shine).collect()
    }
}
/// A picture on its way to the next one, by so many thousandths.
fn mix(from: &mut [u8], to: &[u8], millis: u32) {
    for (a, b) in from.iter_mut().zip(to) {
        *a = ((u32::from(*a) * (1000 - millis) + u32::from(*b) * millis) / 1000) as u8;
    }
}
/// How far something lights up its surroundings, and its color.
type Glow = (f32, [f32; 3]);
fn glow(item: &str, level: u8) -> Option<Glow> {
    Some(match item.trim_start_matches("minecraft:") {
        "lava_bucket" => (14., [8., 3., 0.6]),
        "blaze_rod" => (8., [3., 1.5, 0.4]),
        "nether_star" => (9., [2., 2.3, 2.6]),
        "torch" => (15., [6.5, 3.7, 1.45]),
        "redstone_torch" => (8., [4., 0.4, 0.2]),
        "sea_lantern" | "beacon" => (15., [5., 7., 7.4]),
        soul if soul.starts_with("soul_") && level > 0 => (11., [0.8, 3.4, 4.2]),
        // Brown mushrooms and the like glow too faintly to light up a room.
        _ if level < 7 => return None,
        _ => {
            let level = f32::from(level);
            (level, [level * 0.55, level * 0.36, level * 0.16])
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pictures_fade_into_the_next() {
        let mut one = [0, 200];
        mix(&mut one, &[100, 100], 250);
        assert_eq!(one, [25, 175]);
    }
    #[test]
    fn only_what_glows_lights_up_a_room() {
        assert_eq!(glow("minecraft:torch", 14).map(|g| g.0), Some(15.));
        assert_eq!(glow("minecraft:brown_mushroom", 1), None);
        assert_eq!(glow("minecraft:soul_sand", 0), None);
        assert_eq!(glow("minecraft:glowstone", 15).map(|g| g.0), Some(15.));
    }
    #[test]
    fn sections_keep_their_place_when_the_corner_moves() {
        let mut known = Known::default();
        moved(&mut known, [3, -5]);
        known.sections[place(4, 7) + 2] = Some(Weak::new());
        moved(&mut known, [5, -6]);
        let there = known.sections.iter().position(Option::is_some);
        assert_eq!(there, Some(place(2, 8) + 2));
    }
}
