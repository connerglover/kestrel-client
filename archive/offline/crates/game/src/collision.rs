//! Full-cube movement against a stationary grid.
//!
//! Behavioral references in the owner's 1.8.9 tree under `net/minecraft/`:
//! - `entity/Entity.java:147–148,232–247`, `entity/player/PlayerEntity.java:428`
//!   for standing dimensions, feet position and float precision.
//! - `entity/Entity.java:408–460,462–483` for sneak trimming and Y, X, Z movement.
//! - `util/math/Box.java:102–189` for strict overlap, contact and clipping.
//! - `world/World.java:1018–1068` for the block collision query.
//!
//! Clipping checks newly entered grid layers. No partial shapes, stepping,
//! web slowdown, entity contact, world border, chunk
//! loading or post-move events. The caller supplies a stable occupancy view.

const HALF_WIDTH: f64 = (0.6_f32 / 2.0) as f64;
const HEIGHT: f64 = 1.8_f32 as f64;

fn supported_range(pos: [f64; 3], delta: [f64; 3]) -> bool {
    pos.iter().all(|x| x.abs() <= 30_000_000.0) && delta.iter().all(|d| d.abs() <= 16.0)
}

/// For a grounded, sneaking player only. Trim unsupported horizontal motion
/// before passing the adjusted request to [`resolve`]. Vertical motion is
/// preserved and does not influence the support probes.
pub fn sneak(pos: [f64; 3], delta: [f64; 3], solid: impl Fn(i32, i32, i32) -> bool) -> [f64; 3] {
    if !supported_range(pos, delta) {
        return [0.0; 3];
    }
    let [x, y, z] = pos;
    let [mut dx, dy, mut dz] = delta;
    // Test the entire translated player box one block down. A block with a
    // face merely touching this box has zero overlap and provides no support.
    let supported = |sx: f64, sz: f64| {
        let columns = |center: f64, shift: f64| {
            (center - HALF_WIDTH + shift).floor() as i32
                ..(center + HALF_WIDTH + shift).ceil() as i32
        };
        for bx in columns(x, sx) {
            for bz in columns(z, sz) {
                for by in (y - 1.0).floor() as i32..(y + HEIGHT - 1.0).ceil() as i32 {
                    if solid(bx, by, bz) {
                        return true;
                    }
                }
            }
        }
        false
    };
    let trim = |d: f64| {
        if d.abs() <= 0.05 {
            0.0
        } else {
            d - 0.05_f64.copysign(d)
        }
    };
    while dx != 0.0 && !supported(dx, 0.0) {
        dx = trim(dx);
    }
    while dz != 0.0 && !supported(0.0, dz) {
        dz = trim(dz);
    }
    while dx != 0.0 && dz != 0.0 && !supported(dx, dz) {
        dx = trim(dx);
        dz = trim(dz);
    }
    [dx, dy, dz]
}

/// Clip the requested displacement of a standing player's feet center.
/// Components are in XYZ order. Outside the supported coordinate or movement
/// range the player stays put without querying the world.
pub fn resolve(
    pos: [f64; 3],
    mut delta: [f64; 3],
    solid: impl Fn(i32, i32, i32) -> bool,
) -> [f64; 3] {
    if !supported_range(pos, delta) {
        return [0.0; 3];
    }
    let [x, y, z] = pos;
    let mut low = [x - HALF_WIDTH, y, z - HALF_WIDTH];
    let mut high = [x + HALF_WIDTH, y + HEIGHT, z + HALF_WIDTH];

    for (axis, u, v) in [(1, 0, 2), (0, 1, 2), (2, 0, 1)] {
        let travel = delta[axis];
        if travel == 0.0 {
            continue;
        }
        // Start at the first block face ahead, including one already touching
        // the player. Ending flush with a face does not enter that block.
        let (edge, mut layer, stop, step) = if travel > 0.0 {
            let edge = high[axis];
            (edge, edge.ceil() as i32, (edge + travel).ceil() as i32, 1)
        } else {
            let edge = low[axis];
            (
                edge,
                edge.floor() as i32 - 1,
                (edge + travel).floor() as i32 - 1,
                -1,
            )
        };
        let mut cell = [0; 3];
        'sweep: while layer != stop {
            cell[axis] = layer;
            // A shared face or edge on either transverse axis permits sliding.
            for a in low[u].floor() as i32..high[u].ceil() as i32 {
                cell[u] = a;
                for b in low[v].floor() as i32..high[v].ceil() as i32 {
                    cell[v] = b;
                    if solid(cell[0], cell[1], cell[2]) {
                        let face = if step > 0 { layer } else { layer + 1 };
                        delta[axis] = f64::from(face) - edge;
                        break 'sweep;
                    }
                }
            }
            layer += step;
        }
        low[axis] += delta[axis];
        high[axis] += delta[axis];
    }
    delta
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sneak_trims_axes_independently_in_fixed_increments() {
        let block = |x, y, z| [x, y, z] == [0, -1, 0];
        let moved = sneak([0.5, 0.0, 0.5], [0.87, -0.08, -0.83], block);
        assert_eq!(moved, [0.87 - 0.05 - 0.05, -0.08, -0.83 + 0.05]);
    }

    #[test]
    fn sneak_checks_diagonal_after_both_single_axis_probes() {
        // Each straight walk is supported, but the diagonal crosses a missing corner.
        let corner = |x, y, z| y == -1 && (x == 0 || z == 0);
        let moved = sneak([0.5, 0.0, 0.5], [0.83, 0.42, 0.89], corner);
        assert_eq!(moved, [0.83 - 0.05, 0.42, 0.89 - 0.05]);
    }

    #[test]
    fn sneak_excludes_face_contact_and_preserves_supported_motion() {
        let pos = [1.0 + HALF_WIDTH - 0.125, 0.0, 0.5];
        let ledge = |x, y, _| x == 0 && y == -1;
        assert_eq!(
            sneak(pos, [0.125, 0.0, 0.0], ledge),
            [0.125 - 0.05, 0.0, 0.0]
        );
        let safe = [-0.125, 0.1, 1.0];
        assert_eq!(sneak(pos, safe, ledge), safe);
    }

    #[test]
    fn sneak_stops_without_overshooting_or_reaching_two_blocks_down() {
        let moved = sneak([0.5, 0.0, 0.5], [-0.04, 0.42, 0.05], |_, y, _| y == -2);
        assert_eq!(moved, [0.0, 0.42, 0.0]);
        assert_eq!(
            sneak([0.0; 3], [f64::INFINITY; 3], |_, _, _| unreachable!()),
            [0.0; 3]
        );
    }

    #[test]
    fn empty_sweep_preserves_requested_motion() {
        let movement = [16.0, -16.0, 0.125];
        assert_eq!(
            resolve([-1.25, 10.0, 1.0], movement, |_, _, _| false),
            movement
        );
    }

    #[test]
    fn lands_then_slides_along_the_floor() {
        let floor = |_, y, _| y == -1;
        assert_eq!(
            resolve([0.5, 2.5, 0.5], [4.0, -16.0, -1.0], floor),
            [4.0, -2.5, -1.0]
        );
        assert_eq!(resolve([0.5, 0.0, 0.5], [0.0, -0.08, 0.0], floor), [0.0; 3]);
    }

    #[test]
    fn ceiling_uses_float_height_and_nearest_face() {
        let moved = resolve([0.5, -1.0, 0.5], [0.0, 16.0, 0.0], |_, y, _| {
            y == 1 || y == 8
        });
        assert_eq!(moved[1], 2.0 - f64::from(1.8_f32));
    }

    #[test]
    fn crosses_negative_cells_and_cannot_tunnel_through_a_wall() {
        let moved = resolve([-0.5, 0.0, 0.5], [-16.0, 0.0, 4.0], |x, y, _| {
            (x == -4 || x == -7) && y == 1
        });
        assert_eq!(moved, [-2.5 + HALF_WIDTH, 0.0, 4.0]);
    }

    #[test]
    fn uses_moved_vertical_extent_then_x_before_z() {
        // After falling, a diagonal approach passes the block on X first,
        // then clips on Z. Reversing either order changes the result.
        let moved = resolve([0.5, 2.0, 0.5], [1.0, -2.0, 1.0], |x, y, z| {
            [x, y, z] == [1, 0, 1]
        });
        assert_eq!(moved, [1.0, -2.0, 0.5 - HALF_WIDTH]);
    }

    #[test]
    fn flush_contact_only_stops_inward_motion() {
        let pos = [1.0 - HALF_WIDTH, 0.0, 0.5];
        let wall = |x, _, _| x == 1;
        assert_eq!(resolve(pos, [0.1, 0.0, 1.0], wall), [0.0, 0.0, 1.0]);
        assert_eq!(resolve(pos, [-0.1, 0.0, 0.0], wall), [-0.1, 0.0, 0.0]);
    }

    #[test]
    fn does_not_force_an_overlapping_player_backwards() {
        let movement = [0.5, 0.0, 0.0];
        assert_eq!(
            resolve([0.9, 0.0, 0.5], movement, |x, _, _| x == 1),
            movement
        );
    }

    #[test]
    fn rejects_out_of_range_queries() {
        for bad in [f64::NAN, f64::INFINITY, -30_000_001.0] {
            assert_eq!(
                resolve([bad, 0.0, 0.0], [1.0; 3], |_, _, _| unreachable!()),
                [0.0; 3]
            );
        }
        assert_eq!(
            resolve([0.0; 3], [16.01; 3], |_, _, _| unreachable!()),
            [0.0; 3]
        );
    }
}
