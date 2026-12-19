//! Resolve a single manual press against the center of the displayed view.
mod actor;
mod block;
mod direction;
mod face;
mod obstacle;
mod slab;
mod terrain;

use kestrel_scene::gpu::{Actor, Camera};
use slab::box_entry;

// Provisional client limit. The server still decides the result.
const REACH: f64 = 3.;
// Allow for single-precision projection and depth rounding. Never break a
// near tie by iteration order or entity ID.
const DEPTH_MARGIN: f64 = 0.000_05;

/// None blocks use. A confirmed miss through known air is the only case
/// where using the held item without a target is allowed.
pub(super) fn secondary(
    camera: Camera,
    actors: impl Iterator<Item = Actor>,
    obstacles: impl Iterator<Item = [i32; 3]>,
    mut unknown_mobs: impl Iterator<Item = [i32; 3]>,
    state: impl Fn([i32; 3]) -> Option<u16>,
) -> Option<Option<kestrel_protocol::framing::BlockHit>> {
    let ray = direction::direction(camera)?;
    let surface = block::trace(
        camera.eye,
        ray,
        camera.near.into(),
        camera.far.into(),
        state,
    )?;
    let limit = surface.map_or(block::REACH, |(_, distance)| distance);
    if obstacle::obstructed(camera.eye, ray, limit, actors, obstacles)
        || unknown_mobs.any(|pos| uncertain_actor(camera.eye, ray, limit, pos))
    {
        return None;
    }
    Some(surface.map(|(hit, _)| hit))
}

// With no supported silhouette, conservatively withhold use in a two-block
// envelope. This estimate can only veto a request, never select an entity.
fn uncertain_actor(eye: [f64; 3], ray: [f64; 3], limit: f64, position: [i32; 3]) -> bool {
    let center = position.map(|v| f64::from(v) / 32.);
    box_entry(eye, ray, center.map(|v| v - 2.), center.map(|v| v + 2.))
        .is_some_and(|distance| distance <= limit + DEPTH_MARGIN)
}

pub(super) fn target(
    camera: Camera,
    actors: impl Iterator<Item = (i32, Actor)>,
    mut obstacles: impl Iterator<Item = [i32; 3]>,
    state: impl Fn([i32; 3]) -> Option<u16>,
) -> Option<i32> {
    let eye = camera.eye;
    let ray = direction::direction(camera)?;
    let mut nearest = f64::INFINITY;
    let mut second = f64::INFINITY;
    let mut target = None;
    for (id, actor) in actors {
        // All displayed parts stay within two blocks of the base on every
        // axis. Reject distant instances before transforming eight cuboids.
        if (0..3).any(|i| (f64::from(actor.position[i]) / 32. - eye[i]).abs() > REACH + 2.) {
            continue;
        }
        if let Some(distance) = actor::distance(actor, eye, ray) {
            if distance < nearest {
                second = nearest;
                nearest = distance;
                target = Some(id);
            } else {
                second = second.min(distance);
            }
        }
    }
    let id = target?;
    // A clipped foreground actor must not expose another actor behind it.
    if nearest <= f64::from(camera.near)
        || nearest >= f64::from(camera.far)
        || nearest > REACH
        || second <= nearest + DEPTH_MARGIN
    {
        return None;
    }
    // Falling blocks use fixed-point bottom centers, as in vs_falling.
    if obstacles.any(|position| {
        let [x, y, z] = position.map(|v| f64::from(v) / 32.);
        let min = [x - 0.5, y, z - 0.5];
        box_entry(eye, ray, min, min.map(|v| v + 1.)).is_some_and(|t| t <= nearest + DEPTH_MARGIN)
    }) {
        return None;
    }
    terrain::clear(eye, ray, nearest, state).then_some(id)
}

#[cfg(test)]
mod tests {
    use super::*;

    const CAMERA: Camera = Camera {
        eye: [0., 1., 0.],
        yaw: 0.,
        pitch: 0.,
        fov_y: 1.,
        near: 0.05,
        far: 128.,
    };

    fn pilot(z: i32) -> Actor {
        Actor {
            position: [0, 0, z],
            style: 0,
            yaw: 0,
            head_yaw: 0,
            pitch: 0,
        }
    }

    fn pick(camera: Camera, actors: &[(i32, Actor)]) -> Option<i32> {
        target(camera, actors.iter().copied(), std::iter::empty(), |_| {
            Some(0)
        })
    }

    #[test]
    fn only_a_unique_front_surface_counts_in_any_order() {
        let front = (7, pilot(-64));
        let back = (1, pilot(-80));
        let twin = (3, pilot(-80));
        assert_eq!(pick(CAMERA, &[back, twin]), None);
        assert_eq!(pick(CAMERA, &[back, twin, front]), Some(7));
        assert_eq!(pick(CAMERA, &[front, back, twin]), Some(7));
        assert_eq!(pick(CAMERA, &[front, (4, front.1), back]), None);
        let mut outside = pilot(-32);
        outside.position[0] = 16;
        assert_eq!(pick(CAMERA, &[(9, outside), back]), Some(1));
        assert_eq!(pick(CAMERA, &[(9, outside)]), None);
    }

    #[test]
    fn check_surface_reach_and_clipping_before_returning_a_hit() {
        // Torso front at 101/32 - 0.16, just inside reach.
        assert_eq!(pick(CAMERA, &[(1, pilot(-101))]), Some(1));
        assert_eq!(pick(CAMERA, &[(1, pilot(-102))]), None);
        let short = Camera { far: 1., ..CAMERA };
        assert_eq!(pick(short, &[(1, pilot(-64))]), None);
        for z in [0, -6] {
            assert_eq!(pick(CAMERA, &[(1, pilot(-64)), (2, pilot(z))]), None);
        }
    }

    #[test]
    fn foreground_obstacles_and_unreceived_terrain_block_the_click() {
        let actors = [(1, pilot(-64))];
        let click = |position| {
            target(CAMERA, actors.into_iter(), [position].into_iter(), |_| {
                Some(0)
            })
        };
        assert_eq!(click([0, 8, -32]), None);
        assert_eq!(click([16, 0, -32]), None);
        assert_eq!(click([17, 0, -32]), Some(1));
        assert_eq!(click([0, 8, -96]), Some(1));
        for state in [Some(16), None] {
            assert_eq!(
                target(
                    CAMERA,
                    actors.into_iter(),
                    std::iter::empty(),
                    |[_, _, z]| { if z == -1 { state } else { Some(0) } }
                ),
                None
            );
        }
    }
}
