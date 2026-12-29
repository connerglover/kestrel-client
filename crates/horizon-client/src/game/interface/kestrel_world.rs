//! For a world that Kestrel draws: the client hands it the pictures of the blocks, the blocks
//! and light around the player, and in every frame how the player sees them.
use super::{BlockStateId, Dim, Fluid, Game};
use horizon_client::{blocks::map_color_rgba, chunk::Section};
use kestrel_seam as seam;
use std::{
    cell::RefCell,
    collections::HashMap,
    sync::Weak,
    time::{Duration, Instant},
};

/// How many sections Kestrel knows along x and z, and how many it has room for upward.
const WIDE: i32 = 16;
const HIGH: i32 = 24;
/// Light may lag behind for a few frames, but the game may not.
const BUDGET: Duration = Duration::from_micros(1500);

#[derive(Default)]
struct Known {
    /// From which pictures the sheet was made.
    names: Weak<HashMap<u32, String>>,
    /// Which picture each animation shows.
    frames: Vec<usize>,
    clock: u64,
    dimension: String,
    corner: [i32; 2],
    /// The sections as Kestrel has them. One without blocks is `Weak::new()`.
    sections: Vec<Option<Weak<Section>>>,
}
thread_local! {
    static KNOWN: RefCell<Known> = RefCell::default();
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
            // Kestrel can't take merged sides.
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
            .resize(self.pack.render.animations.len(), usize::MAX);
        for (a, shown) in self.pack.render.animations.iter().zip(&mut known.frames) {
            let frame = a.frame(clock);
            if std::mem::replace(shown, frame) != frame {
                let pixels = a.frame_at(frame, edge);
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
        };
        seam::with(|k| k.eye(eye));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
