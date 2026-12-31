//! What Sparrow's plugins change in the game. Each comes by name with a number, see `CHANGES` in
//! Sparrow's `about.rs`, and is there for as long as the plugin wants it.
use super::{Game, Screen, control::ControlCamera};
use horizon_client::{
    actions::Action,
    camera::{FovPlayer, UseItem},
    hud::{self, HudAtlas, HudBatch, HudVertex},
    particles::{ParticleOptions, ParticleType, TrackingBody, TrackingTarget},
    sprint::Keys,
};
use horizon_core::geometry::{Aabb, Vec3};
use horizon_hooks::look::Look;
use kestrel_seam as seam;
use mod_api::CameraType;
use std::{cell::RefCell, time::Instant};

pub(in crate::game) fn change(name: &str) -> Option<f32> {
    seam::answer(|a| a.change(name))
}
pub(super) fn on(name: &str) -> bool {
    change(name).is_some_and(|n| n > 0.)
}
pub(super) fn has(name: &str, bit: i32) -> bool {
    change(name).is_some_and(|n| n as i32 & bit != 0)
}

// Bits of `free_set`, as in `Free.java`.
const PLAYER: i32 = 1;
const HAND: i32 = 2;
const BRIGHT: i32 = 4;
const HURT: i32 = 8;
const FREEZE: i32 = 16;
const TOUCH: i32 = 32;
const TRIPODS: i32 = 64;
/// Blocks a second, sideways and up.
const FAST: [f64; 2] = [10.9, 7.5];
/// How far the camera stays away from what it can't pass.
const WIDE: f64 = 0.15;

/// A camera that flies while the player stays.
struct Free {
    at: [f64; 3],
    turn: [f32; 2],
    pace: [f64; 3],
    /// The player walks again and the camera stays.
    steers: bool,
    before: CameraType,
    /// Which of the nine cameras it is.
    tripod: Option<usize>,
}
/// The camera's own turn while the player looks around.
struct Around {
    turn: [f32; 2],
    before: CameraType,
}
#[derive(Default)]
struct State {
    free: Option<Free>,
    around: Option<Around>,
    /// Whether the free camera's two keys are down.
    keys: [bool; 2],
    /// The nine cameras of this world, and the one that a number just asked for.
    tripods: [Option<([f64; 3], [f32; 2])>; 9],
    asked_tripod: Option<usize>,
    /// The key was for one of them, so letting go of it does nothing.
    picked: bool,
    hurt: bool,
    last: f64,
    rang: i32,
    cross: Option<(Cross, Vec<Bar>)>,
    springs: [Spring; 9],
    /// The player is in a world, and for how many frames plugins may still have to answer.
    here: bool,
    fresh: u8,
    debug: bool,
    asked: Option<Instant>,
    /// Where the pointer was as the last screen closed, and when.
    left: Option<([f32; 2], Instant)>,
    chosen: usize,
}
thread_local! {
    static STATE: RefCell<State> = RefCell::default();
}
fn state<T>(work: impl FnOnce(&mut State) -> T) -> T {
    STATE.with_borrow_mut(work)
}

fn argb(color: f32, strength: f32) -> u32 {
    ((strength.clamp(0., 1.) * 255.) as u32) << 24 | color as u32 & 0xff_ffff
}
/// Whether it is time to ask for the player's statistics again.
pub(super) fn asks_stats() -> bool {
    state(|s| {
        let now = s.asked.is_none_or(|at| at.elapsed().as_secs() >= 30);
        if now {
            s.asked = Some(Instant::now());
        }
        now
    })
}
pub(super) fn leave_pointer(at: [f32; 2]) {
    state(|s| s.left = Some((at, Instant::now())));
}
/// Where the pointer goes back to if one screen follows another.
pub(super) fn left_pointer() -> Option<[f32; 2]> {
    let left = state(|s| s.left).filter(|_| on("keep_cursor") || super::kestrel_skyblock::still());
    left.filter(|l| l.1.elapsed().as_secs_f32() < 1.).map(|l| l.0)
}
/// How much each cause widens the view, as `Extras.widen` does it.
fn widen(p: &FovPlayer, usual: f32, by: [f32; 4], effect: f32, sprints: bool) -> f32 {
    let [sprint, speed, bow, fly] = by;
    if by == [1.; 4] || p.walking_speed == 0. || matches!(p.using, Some((UseItem::Spyglass, _))) {
        return usual;
    }
    let all = p.movement_speed as f32 / p.walking_speed;
    let run = if sprints { 1.3 } else { 1. };
    let wide = (1. + (run - 1.) * sprint) * (1. + (all / run - 1.) * speed);
    let mut now = (if p.flying { 1. + 0.1 * fly } else { 1. }) * (wide + 1.) / 2.;
    if let Some((UseItem::Bow, ticks)) = p.using {
        let drawn = (ticks as f32 / 20.).min(1.);
        now *= 1. - drawn * drawn * 0.15 * bow;
    }
    1. + (now - 1.) * effect
}

impl Game<'_> {
    fn kestrel_plays_now(&self) -> bool {
        self.screen == Screen::Playing
            && self.title.is_none()
            && self.player.is_some()
            && !super::kestrel_stage::staged()
    }
    /// With every frame, after the game's own look was set.
    pub(in crate::game) fn kestrel_look(&self) {
        if !seam::on() {
            return;
        }
        self.set_look(|look: &mut Look| {
            if let Some(time) = super::kestrel_stage::hour() {
                look.time_of_day = Some(time);
            } else if let Some(time) = change("time") {
                look.time_of_day = Some(time as i64);
            }
            match change("rain") {
                Some(n) if n < 1. => look.weather = Some((0., 0.)),
                Some(n) if n >= 3. => look.weather = Some((1., 1.)),
                Some(n) if n >= 2. => look.weather = Some((1., 0.)),
                _ => {}
            }
            if let Some(high) = change("fire_height") {
                look.fire_lower = 1. - high;
            }
            if let Some(color) = change("outline_color") {
                let strength = change("outline_strength").unwrap_or(0.4);
                let wide = change("outline_width").unwrap_or(2.);
                look.frame.outline = Some((argb(color, strength), wide / 2.));
            }
            if let Some(color) = change("hurt_color") {
                let [_, r, g, b] = (color as u32).to_be_bytes();
                let left = 1. - change("hurt_strength").unwrap_or(0.3);
                look.frame.hurt_texel = u32::from_le_bytes([r, g, b, (left * 255.) as u8]);
            }
            if let Some(color) = change("shine_color") {
                let [_, r, g, b] = (color as u32).to_be_bytes();
                look.frame.glint = u32::from_le_bytes([r, g, b, 255]);
            }
            if on("old_pose") || on("old_swing") {
                look.legacy_pose = true;
            }
        });
    }
    pub(in crate::game) fn kestrel_fill(&self) -> Option<u32> {
        let strength = change("outline_fill").filter(|s| *s > 0.)?;
        Some(argb(change("outline_color")?, strength))
    }
    /// How far the view is zoomed in, and how much of a turn is left then.
    pub(in crate::game) fn kestrel_zoom(&self) -> Option<(f32, f64)> {
        let by = change("zoom").filter(|z| *z > 1. && self.kestrel_plays_now())?;
        let slower = 1. + (by - 1.) * change("zoom_slow").unwrap_or(1.);
        Some((by, 1. / f64::from(slower)))
    }
    pub(in crate::game) fn kestrel_widens(&self, p: &FovPlayer, usual: f32, effect: f32) -> f32 {
        let by = ["fov_sprint", "fov_speed", "fov_bow", "fov_fly"].map(|n| change(n).unwrap_or(1.));
        let sprints = self.player.as_ref().is_some_and(|p| p.sprinting);
        widen(p, usual, by, effect, sprints)
    }
    pub(in crate::game) fn kestrel_bright(&self) -> f32 {
        let free = state(|s| s.free.is_some()) && has("free_set", BRIGHT);
        if free {
            1.
        } else {
            change("bright").unwrap_or(0.).max(super::kestrel_stage::lit() * 0.4)
        }
    }
    /// The player only watches through a camera that is somewhere else.
    pub(in crate::game) fn kestrel_idle(&self) -> bool {
        state(|s| s.free.as_ref().is_some_and(|f| !f.steers))
    }
    pub(in crate::game) fn kestrel_keys(&self, mut keys: Keys) -> Keys {
        if self.kestrel_watching() {
            return Keys::default();
        }
        if self.kestrel_idle() {
            // Someone who flies would sink with it.
            let shift = keys.shift && !self.player.as_ref().is_some_and(|p| p.flying);
            return Keys {
                shift,
                ..Keys::default()
            };
        }
        if self.kestrel_plays_now() {
            keys.sprint |= on("sprint");
            keys.shift |= on("sneak");
        }
        keys
    }
    /// The mouse turned the view by this much. True if that was for another camera than the player.
    pub(in crate::game) fn kestrel_turns(&self, x: f64, y: f64) -> bool {
        if self.kestrel_replay_turns(x, y) {
            return true;
        }
        let turn = |turn: &mut [f32; 2]| {
            turn[0] += x as f32 * 0.15;
            turn[1] = (turn[1] + y as f32 * 0.15).clamp(-90., 90.);
            true
        };
        state(|s| match (&mut s.free, &mut s.around) {
            (Some(f), _) if !f.steers => turn(&mut f.turn),
            (_, Some(a)) => turn(&mut a.turn),
            _ => false,
        })
    }
    pub(in crate::game) fn kestrel_around(&self) -> Option<[f32; 2]> {
        state(|s| s.around.as_ref().map(|a| a.turn))
    }

    /// With every frame, before the camera is placed.
    pub(in crate::game) fn kestrel_changes(&mut self) {
        let now = self.started.elapsed().as_secs_f64();
        let passed = (now - state(|s| std::mem::replace(&mut s.last, now))).clamp(0., 0.1);
        let plays = self.kestrel_plays_now();

        let want = change("look_around").filter(|n| *n > 0. && plays);
        let looks = state(|s| s.around.is_some());
        if let Some(how) = want.filter(|_| !looks) {
            let (turn, before) = ([self.yaw, self.pitch], self.camera_type);
            state(|s| s.around = Some(Around { turn, before }));
            // From behind, from the front, or through the player's own eyes.
            self.apply_camera_type(match how.round() as i32 % 3 {
                1 => CameraType::ThirdPersonBack,
                2 => CameraType::ThirdPersonFront,
                _ => CameraType::FirstPerson,
            });
        } else if want.is_none()
            && let Some(around) = state(|s| s.around.take())
        {
            self.apply_camera_type(around.before);
        }
        if !self.kestrel_watches(passed) {
            self.kestrel_flies(plays, passed);
        }
        self.kestrel_leaves_out();
        self.kestrel_limbs();
        self.kestrel_cuts();
        self.kestrel_facts();

        let ring = change("ring").unwrap_or(0.).round() as i32;
        if ring != state(|s| std::mem::replace(&mut s.rang, ring)) {
            let sound = match ring {
                1 => "minecraft:block.note_block.bell",
                2 => "minecraft:entity.experience_orb.pickup",
                3 => "minecraft:block.note_block.bass",
                4 => "minecraft:block.anvil.land",
                5 => "minecraft:ui.button.click",
                _ => return,
            };
            self.audio.play_ui(sound, 1., 1.);
        }
    }

    /// F3 opens by itself in a new world, and its charts with it.
    fn kestrel_facts(&mut self) {
        let here = self.title.is_none()
            && self.player.is_some()
            && !super::kestrel_stage::staged();
        let opens = state(|s| {
            if here && !std::mem::replace(&mut s.here, here) {
                (s.fresh, s.asked, s.tripods) = (60, None, Default::default());
            }
            s.here = here;
            let opens = s.fresh > 0 && on("debug_open");
            s.fresh = if opens { 0 } else { s.fresh.saturating_sub(1) };
            opens
        });
        if opens {
            self.set_debug_overlay(true);
        }
        let shows = self.debug;
        if shows && !state(|s| std::mem::replace(&mut s.debug, shows)) {
            self.debug_charts.fps |= has("debug_graphs", 1);
            self.debug_charts.profiler.shown |= has("debug_graphs", 2);
        }
        state(|s| s.debug = shows);
    }

    /// The free camera shows the player's hand.
    pub(super) fn kestrel_handed(&self) -> bool {
        state(|s| s.free.is_some()) && has("free_set", HAND)
    }
    /// The free camera leaves the player out. From inside the own head there is nothing to see
    /// but its back.
    pub(super) fn kestrel_bodiless(&self) -> bool {
        if super::kestrel_stage::hidden() {
            return true;
        }
        let Some([x, y, z]) = state(|s| s.free.as_ref().map(|f| f.at)) else {
            return false;
        };
        let inside = self.player.as_ref().is_some_and(|p| {
            let feet = p.position;
            let side = (x - feet.x).abs().max((z - feet.z).abs());
            side < 0.7 && (-0.4..2.2).contains(&(y - feet.y))
        });
        inside || !has("free_set", PLAYER)
    }
    /// A number while the camera's key is down is for one of the nine cameras, and not the hotbar.
    pub(in crate::game) fn kestrel_tripod(&self, slot: usize) -> bool {
        state(|s| {
            let takes = s.keys[0] && has("free_set", TRIPODS);
            if takes {
                s.asked_tripod = Some(slot);
            }
            takes
        })
    }
    /// Whether the camera can't be here. 1 stops at walls only, and 2 at everything.
    fn kestrel_blocked(&self, at: [f64; 3], stops: i32) -> bool {
        let [low, high] = [-WIDE, WIDE].map(|n| at.map(|a| a + n));
        let corner = |[x, y, z]: [f64; 3]| Vec3::new(x, y, z);
        // Fences are higher than their block.
        let around = Aabb::new(corner([low[0], low[1] - 1., low[2]]), corner(high));
        let binding = self.res.collision();
        let mut world = horizon_client::collisions::SceneCollisions {
            world: &self.world,
            binding,
            subject: None,
        };
        horizon_client::cushion::blocks_in(around).any(|p| {
            let state = self.world.block(p[0], p[1], p[2]);
            let name = &self.res.facts().get(state).name;
            if stops == 1 && opens(name) {
                return false;
            }
            let inside = |a: [f64; 3]| corner([0, 1, 2].map(|i| a[i] - f64::from(p[i])));
            let shape = binding.collision_shape(&mut world, state, p);
            shape.is_ok_and(|s| {
                let own = Aabb::new(inside(low), inside(high));
                s.boxes().iter().any(|b| b.intersects(own))
            })
        })
    }
    fn kestrel_flies(&mut self, plays: bool, passed: f64) {
        let hurt = self
            .player
            .as_ref()
            .is_some_and(|p| p.health.hurt.cooldown > 0);
        let struck = hurt && !state(|s| std::mem::replace(&mut s.hurt, hurt));
        let may = change("free_set").is_some()
            && self.title.is_none()
            && self
                .player
                .as_ref()
                .is_some_and(|p| !p.health.dead_or_dying());
        let down = ["free_camera", "free_steer"].map(|n| plays && on(n));
        let was = state(|s| std::mem::replace(&mut s.keys, down));
        let mut pressed = [0, 1].map(|i| down[i] && !was[i]);
        if pressed[0] {
            state(|s| s.picked = false);
        }
        let asked = state(|s| s.asked_tripod.take()).filter(|_| may);
        if asked.is_some() {
            state(|s| s.picked = true);
        }
        if has("free_set", TRIPODS) {
            // A number can still follow, so it waits until the key is let go.
            pressed[0] = was[0] && !down[0] && plays && !state(|s| s.picked);
        }
        let flies = state(|s| s.free.is_some());
        if flies && (!may || pressed[0] || asked.is_some() || struck && has("free_set", HURT)) {
            self.control_camera = None;
            let free = state(|s| {
                let free = s.free.take()?;
                if let Some(which) = free.tripod {
                    s.tripods[which] = Some((free.at, free.turn));
                }
                Some(free)
            });
            let Some(free) = free else { return };
            self.apply_camera_type(free.before);
            if asked.is_none() || asked == free.tripod {
                return;
            }
        }
        if may && (pressed[0] || asked.is_some()) {
            // Where the game's own camera would be, from the eyes, behind or in front.
            let before = self.camera_type;
            self.camera_type = match change("free_view").unwrap_or(0.).round() as i32 {
                0 => CameraType::FirstPerson,
                1 => CameraType::ThirdPersonBack,
                _ => CameraType::ThirdPersonFront,
            };
            let from = self.camera_view(1.);
            self.camera_type = before;
            let Some((at, yaw, pitch)) = from else {
                return;
            };
            let stood = asked.and_then(|which| state(|s| s.tripods[which]));
            let (at, turn) = stood.unwrap_or((at.to_array(), [yaw, pitch]));
            if let Some(which) = asked {
                self.send_overlay_message(format!("Camera {}", which + 1).as_str().into());
            }
            let free = Free {
                at,
                turn,
                tripod: asked,
                pace: [0.; 3],
                steers: false,
                before: self.camera_type,
            };
            state(|s| s.free = Some(free));
            // The player's own body shows from out there, and no hand does.
            self.apply_camera_type(CameraType::ThirdPersonBack);
        }
        // The server of others would see someone hang in the air.
        if self.integrated.is_some()
            && has("free_set", FREEZE)
            && self.kestrel_idle()
            && let Some(p) = &mut self.player
        {
            (p.velocity, p.fall_distance) = (Vec3::new(0., 0., 0.), 0.);
        }
        let held = |a: Action| f64::from(u8::from(plays && self.keys.held(a)));
        let way = |more: Action, less: Action| held(more) - held(less);
        let ahead = way(Action::Forward, Action::Back);
        let side = way(Action::Right, Action::Left);
        let up = way(Action::Jump, Action::Sneak);
        let quick = 1. + held(Action::Sprint);
        let stops = change("free_through").unwrap_or(0.).round() as i32;
        let camera = state(|s| {
            let f = s.free.as_mut()?;
            if pressed[1] {
                (f.steers, f.pace) = (!f.steers, [0.; 3]);
            }
            if !f.steers {
                let speed = |name: &str| f64::from(change(name).unwrap_or(1.)) * quick;
                let fast = FAST[0] * speed("free_speed") / ahead.hypot(side).max(1.);
                let (sin, cos) = f64::from(f.turn[0]).to_radians().sin_cos();
                let want = [
                    (-sin * ahead - cos * side) * fast,
                    up * FAST[1] * speed("free_rise"),
                    (cos * ahead - sin * side) * fast,
                ];
                let soft = if on("free_style") { 3.5 } else { 40. };
                let near = 1. - (-passed * soft).exp();
                for (pace, want) in f.pace.iter_mut().zip(want) {
                    *pace += (want - *pace) * near;
                }
                let far = f.pace[1].abs().max(f.pace[0].hypot(f.pace[2])) * passed;
                let steps = if stops == 0 { 1 } else { 1 + (far / 0.2) as i32 };
                // Out of a block that it is in already, it may go anywhere.
                let stuck = stops == 0 || self.kestrel_blocked(f.at, stops);
                for _ in 0..steps {
                    for i in 0..3 {
                        let before = f.at[i];
                        f.at[i] += f.pace[i] * passed / f64::from(steps);
                        if !stuck && f.pace[i] != 0. && self.kestrel_blocked(f.at, stops) {
                            (f.at[i], f.pace[i]) = (before, 0.);
                        }
                    }
                }
            }
            let [x, y, z] = f.at;
            Some(ControlCamera {
                position: Vec3::new(x, y, z),
                yaw: f.turn[0],
                pitch: f.turn[1],
                roll: None,
                fov: None,
            })
        });
        if camera.is_some() {
            self.control_camera = camera;
        }
    }
    /// Sparks around something that was hit, as many times as the player wants.
    pub(in crate::game) fn kestrel_sparks(
        &mut self,
        kind: ParticleType,
        target: TrackingTarget,
        body: TrackingBody,
    ) {
        for _ in 0..change("particles").unwrap_or(1.).round() as i32 {
            let kind = ParticleOptions::simple(kind);
            self.particles.tracking_emitter(kind, target, body);
        }
    }
    /// The player hits a creature. Some want the sparks of a strong hit every time.
    pub(in crate::game) fn kestrel_hits(&mut self, id: u32) {
        if !seam::on() {
            return;
        }
        let Some(m) = self.mobs.iter().find(|m| m.id == id && m.alive()) else {
            return;
        };
        let body = super::render_tick::mob_tracking_body(m);
        for (bit, kind) in [(1, ParticleType::Crit), (2, ParticleType::EnchantedHit)] {
            if has("always_hits", bit) {
                self.kestrel_sparks(kind, TrackingTarget::Entity(id as i32), body);
            }
        }
    }
    /// Red corners.
    pub(in crate::game) fn kestrel_edge(&self, batch: &mut HudBatch, w: i32, h: i32) {
        if let Some(red) = change("edge_red").filter(|n| *n > 0.) {
            let draw = horizon_client::hud_overlays::vignette(w, h, 0., red);
            horizon_client::hud_layout::paint(batch, &self.gui.atlas, &[draw]);
        }
    }
    /// Moves an item of the hotbar that was just drawn, as `Bar.java` does it.
    pub(in crate::game) fn kestrel_springs(&self, slot: usize, at: [f32; 2], all: &mut [HudVertex]) {
        let large = f64::from(change("hotbar_chosen").unwrap_or(1.)) - 1.;
        let moves = change("hotbar_moves").unwrap_or(0.);
        let to = if slot == self.selected { large } else { 0. };
        let (larger, tilt) = if moves > 0. {
            let stack = self.inventory[slot].as_ref();
            let held = stack.map(|s| (s.item.clone(), s.count, s.damage));
            let strong = f64::from(change("hotbar_much").unwrap_or(1.));
            let tilts = change("hotbar_tilt").is_none_or(|n| n > 0.);
            state(|s| {
                let now = Instant::now();
                if s.chosen != self.selected {
                    let new = &mut s.springs[self.selected];
                    if tilts {
                        // From the last place to the first is one step on, as with the wheel.
                        let way = self.selected as i32 - s.chosen as i32;
                        let way = if way.abs() > 4 { -way } else { way };
                        new.turning += f64::from(way.signum()) * 260. * strong;
                    }
                    new.growing += 3.5 * strong;
                    s.chosen = self.selected;
                }
                s.springs[slot].step(held, now, to, strong, moves > 1.)
            })
        } else {
            (to, 0.)
        };
        if larger == 0. && tilt == 0. {
            return;
        }
        // It grows upwards, as if it stood on the bar.
        let foot = [at[0] + 8., at[1] + 12.];
        let (sin, cos) = (tilt as f32).to_radians().sin_cos();
        for v in all {
            let [x, y] = [0, 1].map(|i| (v.pos[i] - foot[i]) * (1. + larger as f32));
            v.pos = [foot[0] + x * cos - y * sin, foot[1] + x * sin + y * cos];
        }
    }

    /// Clicks do nothing while the player only watches.
    pub(in crate::game) fn kestrel_untouched(&self) -> bool {
        self.kestrel_idle() && !has("free_set", TOUCH)
    }

    /// The hand's place and size, with what is in it held where it rests.
    pub(in crate::game) fn kestrel_hand(
        &self,
        sword: bool,
        other: bool,
        left: bool,
    ) -> Option<([f32; 3], f32)> {
        // The other hand has its own places, if something asks for them.
        let own = other && change("other_size").is_some();
        let names = if own {
            ["other_size", "other_x", "other_y"]
        } else {
            ["hand_size", "hand_x", "hand_y"]
        };
        let size = change(names[0]).unwrap_or(1.);
        let [x, y] = [names[1], names[2]].map(|n| change(n).unwrap_or(0.) / 100.);
        if (size, x, y) == (1., 0., 0.) || !own && on("hand_swords") && !sword {
            return None;
        }
        let rest = |n: f32| n * (1. - size);
        // The left hand is the right one in a mirror.
        let side = if left { -1. } else { 1. };
        Some(([side * (x + rest(0.56)), y + rest(-0.52), rest(-0.72)], size))
    }

    /// Draw the player's own crosshair. False if the game's stays.
    pub(in crate::game) fn kestrel_crosshair(&self, batch: &mut HudBatch) -> bool {
        let Some(cross) = Cross::now(batch.scale) else {
            return false;
        };
        let Some([w, h]) = self
            .renderer
            .as_ref()
            .map(|r| [r.config.width, r.config.height])
        else {
            return false;
        };
        let middle = [(w / 2) as f32, (h / 2) as f32];
        state(|s| {
            if s.cross.as_ref().is_none_or(|c| c.0 != cross) {
                let bars = cross.bars();
                s.cross = Some((cross, bars));
            }
            if let Some((_, bars)) = &s.cross {
                for bar in bars {
                    bar.draw(batch, &self.gui.atlas, middle);
                }
            }
        });
        true
    }
}

/// How an item of the hotbar grows and tilts.
#[derive(Default)]
struct Spring {
    size: f64,
    growing: f64,
    tilt: f64,
    turning: f64,
    /// What was there when it was last drawn: its name, how many and how worn.
    held: Option<(std::sync::Arc<str>, u32, u32)>,
    seen: Option<Instant>,
}
impl Spring {
    fn step(
        &mut self,
        held: Option<(std::sync::Arc<str>, u32, u32)>,
        now: Instant,
        to: f64,
        strong: f64,
        bouncy: bool,
    ) -> (f64, f64) {
        let passed = self.seen.map(|s| (now - s).as_secs_f64()).filter(|p| *p < 1.);
        let last = std::mem::replace(&mut self.held, held);
        self.seen = Some(now);
        let Some(mut left) = passed else {
            // It wasn't on the screen, so there is nothing to follow.
            (self.size, self.growing, self.tilt, self.turning) = (to, 0., 0., 0.);
            return (to, 0.);
        };
        self.growing += strong
            * match (&last, &self.held) {
                (Some(a), Some(b)) if a.0 != b.0 => 7.,
                (None, Some(_)) => 7.,
                (Some(a), Some(b)) if a.1 != b.1 => if b.1 > a.1 { 6. } else { -5. },
                (Some(a), Some(b)) if a.2 < b.2 => -3.,
                _ => 0.,
            };
        // Bouncy ones swing past their place a few times, and smooth ones don't.
        let (stiff, brake) = (420., if bouncy { 13. } else { 41. });
        while left > 0. {
            let step = left.min(0.004);
            self.growing += (-stiff * (self.size - to) - brake * self.growing) * step;
            self.size += self.growing * step;
            self.turning += (-stiff * self.tilt - brake * self.turning) * step;
            self.tilt += self.turning * step;
            left -= 0.004;
        }
        self.size = self.size.clamp(-0.6, 1.);
        self.tilt = self.tilt.clamp(-45., 45.);
        (self.size, self.tilt)
    }
}

/// A part of a crosshair around the window's middle, in the window's pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Bar {
    at: [i32; 4],
    color: u32,
    invert: bool,
}
impl Bar {
    fn draw(&self, batch: &mut HudBatch, atlas: &HudAtlas, middle: [f32; 2]) {
        let [x0, y0, x1, y1] = self.at.map(|n| n as f32);
        let scale = batch.scale;
        let at = [middle[0] + x0, middle[1] + y0, x1 - x0, y1 - y0].map(|n| n / scale);
        let [a, r, g, b] = self.color.to_be_bytes();
        let color = hud::rgba(r, g, b, a);
        if self.invert {
            batch.fill_native(atlas, at, color, hud::Blend::Invert);
        } else {
            batch.fill(atlas, at[0], at[1], at[2], at[3], color);
        }
    }
}

/// Whether the camera passes it even where walls stop it: what can be seen through or opened.
fn opens(name: &str) -> bool {
    ["glass", "leaves", "ice", "door", "fence_gate", "barrier", "slime_block", "honey_block"]
        .iter()
        .any(|n| name.contains(n))
        && !name.contains("packed_ice")
        && !name.contains("blue_ice")
}

/// The player's own crosshair, as in `Plugins.crosshair`.
// shortcut: one in black or white inverts what is behind it, until someone misses the real one.
#[derive(Clone, Debug, PartialEq)]
struct Cross {
    shape: i32,
    size: f32,
    gap: f32,
    wide: f32,
    outline: f32,
    strength: f32,
    color: f32,
    invert: bool,
    dot: bool,
    mark: f32,
    spread: f32,
    /// Pixels to one of the game's own.
    unit: f32,
    /// What the player drew, as Sparrow's `sketch.rs` writes it.
    drawing: String,
}
impl Cross {
    fn now(unit: f32) -> Option<Self> {
        let shape = change("crosshair")?.round() as i32;
        let get = |name: &str, usual: f32| change(name).unwrap_or(usual);
        let tint = change("crosshair_tint");
        let spread = get("crosshair_spread", 0.);
        let one = Self {
            shape,
            drawing: if shape == 7 {
                seam::answer(|a| a.cross.clone())
            } else {
                String::new()
            },
            size: get("crosshair_size", 5.)
                * get("crosshair_grow", 1.)
                * if shape == 0 { 0.9 } else { 1. },
            gap: if shape == 0 {
                0.
            } else {
                get("crosshair_gap", 2.)
            } + spread,
            wide: if shape == 0 {
                1.
            } else {
                get("crosshair_width", 1.)
            },
            outline: get("crosshair_outline", 0.),
            strength: get("crosshair_strength", 1.),
            color: tint.unwrap_or(get("crosshair_color", 16777215.)),
            invert: on("crosshair_blend")
                || on("crosshair_contrast") && tint.is_none()
                || shape == 0 && tint.is_none(),
            dot: on("crosshair_dot"),
            mark: get("crosshair_mark", 0.),
            spread,
            unit,
        };
        // Minecraft's own shape keeps Minecraft's own look until something changes it.
        let plain = one.shape == 0
            && !on("crosshair_contrast")
            && tint.is_none()
            && (one.size, one.gap, one.outline, one.strength) == (4.5, 0., 0., 1.)
            && one.color == 16777215.
            && !one.dot
            && one.mark <= 0.;
        (!plain).then_some(one)
    }
    fn bars(&self) -> Vec<Bar> {
        let mut all = Vec::new();
        if self.shape == 6 {
            return all;
        }
        let zoom = if self.shape == 0 {
            self.unit
        } else {
            (self.unit / 2.).max(1.)
        };
        if self.outline > 0. {
            let edge = (self.outline * zoom).round().max(1.) as i32;
            self.one(&mut all, zoom, edge, 0., self.strength * 0.8, false);
        }
        self.one(&mut all, zoom, 0, self.color, self.strength, self.invert);
        if self.mark > 0. {
            // Four slanted lines after a hit.
            let zoom = (self.unit / 2.).max(1.);
            let [from, to] = [6. + self.spread, 10. + self.spread].map(|n| n * zoom);
            let inside = |x: f32, y: f32| {
                let along = (x.abs() + y.abs()) * std::f32::consts::FRAC_1_SQRT_2;
                let across = (x.abs() - y.abs()).abs() * std::f32::consts::FRAC_1_SQRT_2;
                (from..to).contains(&along) && across <= zoom / 2.
            };
            smooth(&mut all, to, argb(16777215., self.mark), false, inside);
        }
        all
    }
    fn one(
        &self,
        all: &mut Vec<Bar>,
        zoom: f32,
        more: i32,
        color: f32,
        strength: f32,
        invert: bool,
    ) {
        let color = argb(color, strength);
        let size = self.size * zoom;
        let thick = self.wide * zoom;
        let grown = more as f32;
        match self.shape {
            2 => {
                let r = (size / 2.).max(1.) + grown;
                return smooth(all, r, color, invert, |x, y| x.hypot(y) <= r);
            }
            3 => {
                let (r, half) = (size + thick / 2., thick / 2. + grown);
                let dot = self.dot.then_some(half);
                return smooth(all, r + half, color, invert, |x, y| {
                    let d = x.hypot(y);
                    (d - r).abs() <= half || dot.is_some_and(|n| d <= n)
                });
            }
            5 => {
                // An arrow with its tip in the middle.
                let low = size * 1.2;
                let far = low.max(size) + grown;
                let slope = low / size.max(0.1);
                let steep = slope.hypot(1.);
                return smooth(all, far, color, invert, |x, y| {
                    let below = (y - x.abs() * slope) / steep;
                    (-grown..=thick * 1.2 + grown).contains(&below) && y <= low + grown
                });
            }
            7 if self.drawing.starts_with('v') => {
                let wide = thick.round().max(1.);
                let marks = marks(&self.drawing, size / 5., self.spread * zoom);
                // As sharp as the plain cross: an odd width has a pixel in its middle.
                let half = if wide % 2. == 0. { 0. } else { 0.5 };
                let pen = wide / 2. + grown;
                let far = size / 5. * 7.5 * 1.42 + wide * 2. + self.spread * zoom + grown * 2.;
                return smooth(all, far, color, invert, |x, y| {
                    marks.iter().any(|m| m.inks(x - half, y - half, pen, wide < 3.))
                });
            }
            7 => {
                let cell = (size / 5. * self.wide).round().max(1.) as i32;
                let spread = (self.spread * zoom).round() as i32;
                for (x, y) in points(&self.drawing) {
                    let aside = |a: i32, b: i32| if a.abs() >= b.abs() { a.signum() * spread } else { 0 };
                    let [x0, y0] = [(x, y), (y, x)].map(|(a, b)| a * cell - cell / 2 + aside(a, b));
                    let at = [x0 - more, y0 - more, x0 + cell + more, y0 + cell + more];
                    all.push(Bar { at, color, invert });
                }
                return;
            }
            _ => {}
        }
        // Straight ones in whole pixels. An odd width has a pixel in its middle, so everything
        // right of it and below starts one later.
        let wide = (thick.round() as i32).max(1);
        let odd = wide % 2;
        let from = -(wide / 2);
        let to = from + wide;
        let gap = (self.gap * zoom).round() as i32;
        let far = size.round() as i32;
        let mut edge = |x0: i32, y0: i32, x1: i32, y1: i32| {
            let at = [x0 - more, y0 - more, x1 + more, y1 + more];
            if at[0] < at[2] && at[1] < at[3] {
                all.push(Bar { at, color, invert });
            }
        };
        match self.shape {
            0 => {
                let far = (size - odd as f32 / 2.).round() as i32;
                // Without the middle twice, which would invert it back.
                edge(-far, from, far + odd, to);
                edge(from, -far, to, from);
                edge(from, to, to, far + odd);
            }
            4 => {
                let out = far + odd;
                edge(-far - wide, -far - wide, out + wide, -far);
                edge(-far - wide, out, out + wide, out + wide);
                edge(-far - wide, -far, -far, out);
                edge(out, -far, out + wide, out);
            }
            _ => {
                edge(from, -gap - far, to, -gap);
                edge(from, gap + odd, to, gap + far + odd);
                edge(-gap - far, from, -gap, to);
                edge(gap + odd, from, gap + far + odd, to);
            }
        }
        if self.dot && self.shape != 0 {
            edge(from, from, to, to);
        }
    }
}
/// A mark of a drawing, in pixels around the middle.
enum Ink {
    Line([f32; 4]),
    /// Its middle, how far it reaches, where it begins and how much of it there is, in turns.
    Ring([f32; 3], f32, f32),
}
impl Ink {
    fn inks(&self, x: f32, y: f32, pen: f32, sharp: bool) -> bool {
        match *self {
            // Straight ones end in corners, so that they cover whole pixels.
            Self::Line([a, b, c, d]) if sharp && (a == c || b == d) => {
                (a.min(c) - pen..=a.max(c) + pen).contains(&x)
                    && (b.min(d) - pen..=b.max(d) + pen).contains(&y)
            }
            Self::Line([a, b, c, d]) => {
                let (dx, dy) = (c - a, d - b);
                let long = (dx * dx + dy * dy).max(1e-6);
                let along = (((x - a) * dx + (y - b) * dy) / long).clamp(0., 1.);
                (x - a - along * dx).hypot(y - b - along * dy) <= pen
            }
            Self::Ring([a, b, r], from, long) => {
                let (x, y) = (x - a, y - b);
                let turn = (y.atan2(x) / std::f32::consts::TAU - from).rem_euclid(1.);
                if turn <= long {
                    return (x.hypot(y) - r).abs() <= pen;
                }
                [from, from + long].iter().any(|t| {
                    let (sin, cos) = (t * std::f32::consts::TAU).sin_cos();
                    (x - cos * r).hypot(y - sin * r) <= pen
                })
            }
        }
    }
}
/// The marks of a drawing whose 15 places are `cell` pixels wide each.
fn marks(code: &str, cell: f32, spread: f32) -> Vec<Ink> {
    let snap = |at: i32| ((at - 15) as f32 * cell / 2.).round();
    // A mark moves the way that it lies in more than in the other.
    let away = |a: i32, b: i32| if a.abs() >= b.abs() { a.signum() as f32 * spread } else { 0. };
    let mut all = Vec::new();
    let mut left = code.chars().skip(1);
    while let Some(kind) = left.next() {
        let mut n = || left.next().and_then(|c| c.to_digit(36)).unwrap_or(0) as i32;
        all.push(match kind {
            'l' => {
                let [a, b, c, d] = [n(), n(), n(), n()];
                let (x, y) = (a + c - 30, b + d - 30);
                let (x, y) = (away(x, y), away(y, x));
                Ink::Line([snap(a) + x, snap(b) + y, snap(c) + x, snap(d) + y])
            }
            'o' => {
                let [a, b, r] = [n(), n(), n()];
                let (x, y) = (a * 2 - 30, b * 2 - 30);
                // One around the middle grows instead.
                let more = if (x, y) == (0, 0) { spread } else { 0. };
                let r = r as f32 * cell / 2. + more;
                Ink::Ring([snap(a) + away(x, y), snap(b) + away(y, x), r], 0., 1.)
            }
            _ => {
                let [r, from, long] = [n(), n(), n()].map(|n| n as f32);
                Ink::Ring([0., 0., r * cell / 2. + spread], from / 16., long / 16.)
            }
        });
    }
    all
}
/// The points of an older drawing, around its middle.
fn points(code: &str) -> Vec<(i32, i32)> {
    let digits: Vec<u32> = code.chars().filter_map(|c| c.to_digit(16)).collect();
    let on = |at: usize| digits.get(at / 4).is_some_and(|d| d >> (3 - at % 4) & 1 != 0);
    let all = (0..15 * 15).filter(|at| on(*at));
    all.map(|at| (at as i32 % 15 - 7, at as i32 / 15 - 7)).collect()
}
/// A shape with smooth edges, as bars of pixels that are covered as much.
fn smooth(
    all: &mut Vec<Bar>,
    far: f32,
    color: u32,
    invert: bool,
    inside: impl Fn(f32, f32) -> bool,
) {
    let side = far.ceil().clamp(1., 256.) as i32 + 1;
    let [alpha, rest] = [color >> 24, color & 0xff_ffff];
    for y in -side..side {
        let mut run: Option<Bar> = None;
        for x in -side..side {
            let hits = (0..16).filter(|i| {
                let [dx, dy] = [i % 4, i / 4].map(|n| (n as f32 + 0.5) / 4.);
                inside(x as f32 + dx, y as f32 + dy)
            });
            let color = (alpha * hits.count() as u32 / 16) << 24 | rest;
            match &mut run {
                Some(bar) if bar.color == color => bar.at[2] = x + 1,
                _ => {
                    all.extend(run.replace(Bar {
                        at: [x, y, x + 1, y + 1],
                        color,
                        invert,
                    }));
                }
            }
        }
        all.extend(run);
    }
    all.retain(|b| b.color >> 24 != 0);
}

#[cfg(test)]
mod tests {
    use super::*;

    const PLUS: Cross = Cross {
        shape: 1,
        size: 5.,
        gap: 2.,
        wide: 1.,
        outline: 0.,
        strength: 1.,
        color: 255.,
        invert: false,
        dot: false,
        mark: 0.,
        spread: 0.,
        unit: 4.,
        drawing: String::new(),
    };

    #[test]
    fn a_drawing_shows_as_it_was_drawn() {
        let drawn = |code: &str| Cross {
            shape: 7,
            drawing: code.into(),
            ..PLUS
        };
        // A line along the middle, from one side to the other, two pixels wide.
        let all = drawn("v").bars();
        assert!(all.is_empty());
        let all = drawn("vl0fuf").bars();
        assert!(!all.is_empty() && all.iter().all(|b| b.at[1] >= -1 && b.at[3] <= 1));
        let [left, right] = [
            all.iter().map(|b| b.at[0]).min().unwrap(),
            all.iter().map(|b| b.at[2]).max().unwrap(),
        ];
        assert_eq!(left, -right);
        // The upper right quarter of a circle.
        let all = drawn("vaac4").bars();
        assert!(!all.is_empty() && all.iter().all(|b| b.at[3] <= 1 && b.at[0] >= -1));
        // One point in the middle of the older kind.
        let mut code = "0".repeat(57);
        code.replace_range(28..29, "8");
        assert_eq!(points(&code), [(0, 0)]);
        assert_eq!(drawn(&code).bars().len(), 1);
    }

    #[test]
    fn crosshairs_are_even_on_all_sides() {
        let bars = PLUS.bars();
        assert_eq!(bars.len(), 4);
        assert_eq!(bars[0].at, [-1, -14, 1, -4]);
        assert_eq!(bars[1].at, [-1, 4, 1, 14]);
        assert!(bars.iter().all(|b| b.color == 0xff00_00ff));
        let both = Cross {
            outline: 1.,
            dot: true,
            ..PLUS
        }
        .bars();
        assert_eq!((both.len(), both[0].at), (10, [-3, -16, 3, -2]));
        for shape in [2, 3] {
            let round = Cross { shape, ..PLUS }.bars();
            let area = |keep: fn(&Bar) -> bool| -> i32 {
                let all = round.iter().filter(|b| keep(b));
                all.map(|b| (b.at[2] - b.at[0]) * (b.color >> 24) as i32)
                    .sum()
            };
            assert!(area(|_| true) > 0);
            assert_eq!(area(|b| b.at[1] < 0), area(|b| b.at[1] >= 0));
        }
        assert!(Cross { shape: 6, ..PLUS }.bars().is_empty());
    }

    #[test]
    fn an_item_that_arrives_jumps_and_settles() {
        let mut spring = Spring::default();
        let sword = || Some(("minecraft:stone_sword".into(), 1, 0));
        let start = Instant::now();
        let at = |ms| start + std::time::Duration::from_millis(ms);
        assert_eq!(spring.step(None, at(0), 0., 1., true), (0., 0.));
        assert!(spring.step(sword(), at(20), 0., 1., true).0 > 0.05);
        let most = (1..60).map(|i| spring.step(sword(), at(20 + i * 16), 0., 1., true).0);
        assert!(most.fold(1., f64::min) < 0., "It swings back too far.");
        for i in 60..200 {
            spring.step(sword(), at(20 + i * 16), 0., 1., true);
        }
        assert!(spring.size.abs() < 1e-3);
    }

    #[test]
    fn each_cause_widens_the_view_by_itself() {
        let runs = FovPlayer {
            flying: true,
            walking_speed: 0.1,
            movement_speed: 0.13,
            using: None,
        };
        let usual = horizon_client::camera::field_of_view_modifier(&runs, true, 1.);
        let near = |by, to: f32| {
            let now = widen(&runs, usual, by, 1., true);
            assert!((now - to).abs() < 1e-4, "{now} instead of {to}");
        };
        near([1.; 4], usual);
        near([1., 0., 0., 1.], usual);
        near([0., 1., 1., 0.], 1.);
    }
}
