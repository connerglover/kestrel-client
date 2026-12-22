/// Height includes the tip. Leave the lower trunk exposed above the shore.
pub(super) fn pine(mut set: impl FnMut(i32, i32, i32, u16), x: i32, y: i32, z: i32, height: i32) {
    let (bark, needles) = if (x ^ z ^ height) & 3 == 0 {
        ((162 << 4) | 1, (161 << 4) | 1) // Deep green
    } else {
        ((17 << 4) | 1, (18 << 4) | 1) // Blue spruce
    };
    let tip = height - 1;
    for level in 0..tip {
        set(x, y + level, z, bark);
    }
    set(x, y + tip, z, needles);
    for level in height / 3..tip {
        // Alternate narrow and broad tiers. Shorten the windward arms,
        // letting the upper boughs sweep toward positive X.
        let depth = tip - level;
        let reach = if depth % 2 == 0 { 2 } else { 1 };
        let width = if depth == 2 { 1 } else { reach };
        for dz in -width..=width {
            for dx in -1..=reach {
                if (1..=reach * reach).contains(&(dx * dx + dz * dz)) {
                    set(x + dx, y + level, z + dz, needles);
                }
            }
        }
    }
}
