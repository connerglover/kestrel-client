//! An original lighthouse for the synthetic coastal scene.

const STONE_BRICK: u16 = 98 << 4;
const DIORITE: u16 = (1 << 4) | 4;
const SPRUCE: u16 = (5 << 4) | 1;
const QUARTZ: u16 = 155 << 4;
const RED: u16 = 152 << 4;
const DARK_BRICK: u16 = 112 << 4;
const COAL: u16 = 173 << 4;
const GOLD: u16 = 41 << 4;
const GLOWSTONE: u16 = 89 << 4;

pub(super) fn draw(mut set: impl FnMut(i32, i32, i32, u16)) {
    // Squared radii give a broad stone footing, a tapered shaft and
    // matching overhangs above and below the lantern room.
    for (y, radius_squared, material) in [
        (3, 13, STONE_BRICK),
        (4, 10, QUARTZ),
        (5, 10, QUARTZ),
        (6, 8, QUARTZ),
        (7, 5, RED),
        (8, 5, RED),
        (9, 5, QUARTZ),
        (10, 5, QUARTZ),
        (11, 10, COAL),
        (12, 8, GLOWSTONE),
        (13, 8, GLOWSTONE),
        (14, 10, DARK_BRICK),
        (15, 2, DARK_BRICK),
    ] {
        for z in -3i32..=3 {
            for x in -3i32..=3 {
                if x * x + z * z > radius_squared {
                    continue;
                }
                let state = match (x, y, z) {
                    (0, 3, 3) => DIORITE,
                    (0, 4..=5, 3) => SPRUCE,
                    (-1 | 1, 4..=5, 3) => DARK_BRICK,
                    (2, 9, 0) => COAL,
                    (-2 | 2, 12..=13, -2 | 2) => COAL,
                    (0, 12..=13, _) | (_, 12..=13, 0) => GOLD,
                    (0, 15, 0) => GOLD,
                    _ => material,
                };
                set(x, y, z, state);
            }
        }
    }
    // Step out from the footing and frame the door with a projecting lintel.
    set(0, 3, 4, DIORITE);
    for x in -1..=1 {
        set(x, 6, 3, DARK_BRICK);
    }
    set(0, 6, 4, GLOWSTONE);
}
