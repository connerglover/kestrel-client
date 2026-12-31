//! What players do shows on their arms and legs, with no jump from one pose to the next, as in
//! Sparrow's `Limbs.java`. What they hold can lie in the hand as 1.7 had it, as in `Old.java`.
use super::{
    Mob,
    anim::{ArmPose, Hum, Poses, State},
};
use glam::Mat4;
use horizon_core::use_animation::UseAnimation;
use std::{
    collections::HashMap,
    mem::Discriminant,
    sync::{Mutex, RwLock},
    time::Instant,
};

pub const EAT: i32 = 1;
pub const MAP: i32 = 2;
pub const CLIMB: i32 = 4;
pub const HORSE: i32 = 8;
pub const BOAT: i32 = 16;
pub const LOOK: i32 = 32;
pub const TURN: i32 = 64;

/// What the game knows of a player in this frame, for the drawing.
#[derive(Clone, Copy, Debug, Default)]
pub struct Act {
    /// Which poses the player wants, one bit for each.
    pub kinds: i32,
    /// How many milliseconds a change of pose takes.
    pub glide: f32,
    pub climbs: bool,
    /// `HORSE`, `BOAT` or nothing of these.
    pub rides: i32,
    /// How far they came in the last tick.
    pub pace: f32,
    /// From how the game holds what is in the main hand to how 1.7 did.
    pub held: Option<Mat4>,
    /// 1.7 left the arm of someone who blocks with a sword straight.
    pub straight: bool,
}
static ACTS: RwLock<Option<HashMap<u32, Act>>> = RwLock::new(None);

/// What a player's limbs showed last, and how far that still is from where they belong.
struct Pose {
    kind: Option<(i32, [Discriminant<ArmPose>; 2], bool, bool)>,
    at: Instant,
    shown: [f32; 12],
    rest: [f32; 12],
}
static POSES: Mutex<Option<HashMap<u32, Pose>>> = Mutex::new(None);

/// Before a frame. Nothing if no plugin wants any of it.
pub fn set(all: Option<HashMap<u32, Act>>) {
    if let Ok(mut poses) = POSES.lock() {
        match (&all, &mut *poses) {
            (Some(all), Some(poses)) => poses.retain(|id, _| all.contains_key(id)),
            _ => *poses = None,
        }
    }
    if let Ok(mut acts) = ACTS.write() {
        *acts = all;
    }
}
fn act(m: &Mob) -> Option<Act> {
    ACTS.read().ok()?.as_ref()?.get(&m.id).copied()
}

fn arms(p: &mut Poses, right: f32, left: f32, inward: f32) {
    for (arm, x, y) in [("right_arm", right, -inward), ("left_arm", left, inward)] {
        p.xrot(arm, x);
        p.yrot(arm, y);
        p.zrot(arm, 0.);
    }
}
/// Set what this player does. Answers which it is, and 0 for what the game shows itself.
fn shape(m: &Mob, a: &Act, p: &mut Poses, s: &State) -> i32 {
    let on = |kind: i32| a.kinds & kind != 0;
    let (side, up) = (s.y_rot.to_radians(), s.x_rot.to_radians());
    let uses = m.extra.using_item > 0;
    let mut one = |off: bool, x: f32, y: f32, follows: f32| {
        // The left arm does the same the other way around.
        let (arm, y) = if off != m.main_arm_left() {
            ("left_arm", -y)
        } else {
            ("right_arm", y)
        };
        p.xrot(arm, x);
        p.yrot(arm, y + side * follows);
        p.zrot(arm, 0.);
    };
    let eats = m.extra.use_animation == UseAnimation::Eat;
    if uses && on(EAT) && (eats || m.extra.use_animation == UseAnimation::Drink) {
        let far = if eats { 0.1 } else { 0.03 };
        let x = -1.75 + up * 0.6 + (s.age * 1.5).cos() * far;
        one(m.extra.using_off_hand, x, -0.55, 0.7);
        return EAT;
    }
    if uses || s.swing > 0. {
        return 0;
    }
    if on(CLIMB) && a.climbs {
        let y = m.previous.y + (m.position.y - m.previous.y) * f64::from(s.partial);
        // Only its place in the wave counts, which a large number would blur.
        let reach = (y * 3.2).sin() as f32;
        arms(p, -2.3 + reach * 0.5, -2.3 - reach * 0.5, 0.);
        p.xrot("right_leg", -0.45 - reach * 0.4);
        p.xrot("left_leg", -0.45 + reach * 0.4);
        return CLIMB;
    }
    let held = m.extra.main_hand_id().unwrap_or_default();
    if held == "minecraft:filled_map" && on(MAP) {
        arms(p, -0.95, -0.95, 0.12);
        return MAP;
    }
    if a.rides == HORSE && on(HORSE) {
        let bob = (s.age * 0.6).cos() * (a.pace * 5.).min(1.) * 0.08;
        arms(p, -0.8 + bob, -0.8 + bob, 0.3);
        return HORSE;
    }
    if a.rides == BOAT && on(BOAT) {
        let (sin, cos) = (s.age * 0.35).sin_cos();
        let strong = (a.pace * 6.).min(1.);
        let row = sin * 0.35 * strong;
        arms(p, -1. + row, -1. + row, 0.1 + cos * 0.2 * strong);
        return BOAT;
    }
    let looks = [
        "minecraft:compass",
        "minecraft:recovery_compass",
        "minecraft:clock",
    ];
    if looks.contains(&held) && on(LOOK) {
        one(false, -1.15 + up.min(0.) * 0.5, -0.35, 0.5);
        return LOOK;
    }
    0
}
/// How much of the way is left after this many milliseconds.
fn left(passed: f32, glide: f32) -> f32 {
    if glide > 0. && passed < 500. {
        (-passed * 3. / glide).exp()
    } else {
        0.
    }
}
fn wrap(angle: f32) -> f32 {
    use std::f32::consts::PI;
    (angle + PI).rem_euclid(PI * 2.) - PI
}

/// The game set the angles of this player.
pub(super) fn pose(m: &Mob, p: &mut Poses, s: &State, h: &Hum) {
    let Some(a) = act(m) else { return };
    if a.straight {
        for (arm, how) in [("right_arm", h.right), ("left_arm", h.left)] {
            if how == ArmPose::Block {
                let x = p.get(arm)[3] - s.x_rot.to_radians().clamp(-1.396_263_4, 0.436_332_32);
                p.xrot(arm, x);
                p.yrot(arm, 0.);
            }
        }
    }
    // Swimming and gliding move the whole body.
    if a.kinds == 0 || h.swim > 0. || h.fall_flying {
        return;
    }
    let what = shape(m, &a, p, s);
    let kinds = [h.right, h.left].map(|pose| std::mem::discriminant(&pose));
    let kind = Some((what, kinds, h.crouching, h.passenger));
    let Ok(mut poses) = POSES.lock() else { return };
    let own = { poses.get_or_insert_default().entry(m.id) }.or_insert_with(|| Pose {
        kind: None,
        at: Instant::now(),
        shown: [0.; 12],
        rest: [0.; 12],
    });
    let keep = left(own.at.elapsed().as_secs_f32() * 1000., a.glide);
    let fresh = own.kind != kind;
    for i in 0..12 {
        let part = ["right_arm", "left_arm", "right_leg", "left_leg"][i / 3];
        let angle = &mut p.get(part)[3 + i % 3];
        if fresh {
            own.rest[i] = wrap(own.shown[i] - *angle);
        }
        own.rest[i] *= keep;
        *angle += own.rest[i];
        own.shown[i] = *angle;
    }
    own.kind = kind;
    own.at = Instant::now();
}
/// Where a hand is, and with it what it holds.
pub(super) fn held(m: &Mob, hand: Mat4, left: bool) -> Mat4 {
    let old = act(m).and_then(|a| a.held);
    // shortcut: 1.7 had only right hands, so left ones stay as they are.
    old.filter(|_| !left && !m.main_arm_left())
        .map_or(hand, |old| hand * old)
}

/// From the game's hand to that of 1.7, for an item whose own model puts it at `usual`. 1 is a
/// tool, 4 a rod, 2 a bow and all others are held flat.
pub fn old(kind: i32, blocks: bool, usual: Mat4) -> Option<Mat4> {
    let turn = |x: f32, y: f32, z: f32| {
        let [x, y, z] = [x, y, z].map(f32::to_radians);
        Mat4::from_rotation_x(x) * Mat4::from_rotation_y(y) * Mat4::from_rotation_z(z)
    };
    let to = |x, y, z| Mat4::from_translation(glam::Vec3::new(x, y, z));
    let size = |n| Mat4::from_scale(glam::Vec3::splat(n));
    let arm = turn(-90., 180., 0.) * to(1. / 16., 2. / 16., -10. / 16.);
    let mut t = to(-0.0625, 0.4375, 0.0625);
    match kind {
        2 => t *= to(0., 0.125, 0.3125) * turn(0., -20., 0.),
        1 | 4 => {
            if kind == 4 {
                t *= turn(0., 0., 180.) * to(0., -0.125, 0.);
            }
            if blocks {
                t *= to(0.05, 0., -0.1) * turn(0., -50., 0.) * turn(-10., 0., -60.);
            }
            t *= to(0., 0.1875, 0.);
        }
        _ => {
            t *= to(0.25, 0.1875, -0.1875) * size(0.375);
            t *= turn(0., 0., 60.) * turn(-90., 0., 20.);
        }
    }
    if [1, 2, 4].contains(&kind) {
        t *= Mat4::from_scale(glam::Vec3::new(0.625, -0.625, 0.625)) * turn(-100., 45., 0.);
    }
    // 1.7 drew items from their other side, with the corner instead of the middle at 0.
    t *= to(0., -0.3, 0.) * size(1.5) * turn(0., 50., 335.) * to(-0.9375, -0.0625, 0.);
    t *= to(1., 0., 0.5 - 0.03125) * turn(0., 180., 0.);
    let all = arm.inverse() * t * usual.inverse();
    all.is_finite().then_some(all)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pose_glides_and_then_rests() {
        assert_eq!(left(0., 100.), 1.);
        assert!(left(100., 100.) < 0.06);
        assert_eq!(left(600., 1000.), 0.);
        assert_eq!(left(1., 0.), 0.);
        assert!((wrap(6.) + 0.283_185_3).abs() < 1e-5);
    }
    #[test]
    fn an_old_sword_points_ahead_of_the_arm() {
        let usual = Mat4::from_translation(glam::Vec3::splat(-0.5));
        let arm = Mat4::from_rotation_x(-90f32.to_radians())
            * Mat4::from_rotation_y(180f32.to_radians())
            * Mat4::from_translation(glam::Vec3::new(1., 2., -10.) / 16.);
        let all = arm * old(1, false, usual).unwrap() * usual;
        let at = |x, y| all.transform_point3(glam::Vec3::new(x, y, 0.5));
        // The arm hangs down, and down is +y. The grip is by the hand and the tip in front.
        let (grip, tip) = (at(0.1, 0.1), at(1., 1.));
        assert!(
            (grip.y - 0.55).abs() < 0.25 && grip.z.abs() < 0.35,
            "{grip}"
        );
        assert!(tip.z < grip.z - 0.6, "{grip} {tip}");
    }
}
