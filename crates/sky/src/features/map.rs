//! The map of a dungeon, with names and heads. It only shows rooms that the game's own map shows.
//!
//! What the colors of that map mean is from Odin, see `rooms.rs`.
use super::pre::*;

#[derive(Default)]
pub struct Map {
    /// How large a room is on the game's map, and where the first one begins.
    size: i32,
    from: [i32; 2],
    rare: BTreeSet<String>,
}
const EMPTY: u8 = 0;
const ENTRANCE: u8 = 30;
const UNKNOWN: u8 = 85;
/// The colors of the game's map for a kind of room, and the ones here.
const KINDS: &[(u8, u32)] = &[
    (ENTRANCE, 0x2f8f3a),
    (82, 0xd46fb0),
    (63, 0x7a5230),
    (18, 0xc0302b),
    (74, 0xd8b53a),
    (UNKNOWN, 0x4a4f57),
    (66, 0x8748b5),
    (62, 0xd07a2c),
    (119, 0x111318),
];
fn color(of: u8) -> u32 {
    KINDS.iter().find(|k| k.0 == of).map_or(0x7a5230, |k| k.1)
}
impl Map {
    fn begin(&mut self, colors: &[u8]) {
        let Some(at) = colors.iter().position(|c| *c == ENTRANCE) else {
            return;
        };
        let long = colors[at..].iter().take_while(|c| **c == ENTRANCE).count() as i32;
        if long == 16 || long == 18 {
            self.size = long;
            let at = at as i32;
            // Two small floors begin further in.
            self.from = [at % 128, at / 128].map(|n| match n % (long + 4) {
                0 => 22,
                n => n,
            });
        }
    }
    /// A place on the game's map as one in the grid of rooms.
    fn grid(&self, at: [f32; 2]) -> [f32; 2] {
        [0, 1].map(|i| (at[i] - self.from[i] as f32 + 2.) / (self.size + 4) as f32)
    }
}
impl Feature for Map {
    fn id(&self) -> &'static str {
        "sky_map"
    }
    fn arrived(&mut self, _: &mut Ctx) {
        *self = Self::default();
    }
    fn tick(&mut self, c: &mut Ctx) {
        let seen = c.seen;
        if seen.floor().is_empty() {
            return;
        }
        if c.on("rare")
            && let Some(room) = c.rooms.room()
            && room.about.kind == "RARE"
            && self.rare.insert(room.about.name.clone())
        {
            c.alert(format!("Rare room: {}", room.about.name), PURPLE);
        }
        if c.on("doors") {
            // Doors stand between two rooms, and only the ones close by are drawn.
            let me = cell(seen.me.at);
            for x in 0..11 {
                for z in 0..11 {
                    let at = [x * 16 - 185, 69, z * 16 - 185];
                    if (x + z) % 2 == 0 || far(middle(at), middle(me)) > 40. {
                        continue;
                    }
                    let color = match &*c.world.block(at).name {
                        "coal_block" => PURPLE,
                        "red_terracotta" => BAD,
                        _ => continue,
                    };
                    let low = [f64::from(at[0]) - 1., 69., f64::from(at[2]) - 1.];
                    c.mark(
                        Shape::Cube([low, [low[0] + 3., 73., low[2] + 3.]], 0.),
                        color,
                        false,
                    );
                }
            }
            for b in seen.beings.iter().filter(|b| b.kind == "armor_stand") {
                if ["Wither Key", "Blood Key"].contains(&&*b.name) {
                    c.label([b.at[0], b.at[1] + 1.5, b.at[2]], &*b.name, PURPLE);
                    c.mark(Shape::Pointer(b.middle()), PURPLE, false);
                }
            }
        }
        let Some(chart) = seen.chart.as_ref().filter(|m| m.colors.len() == 128 * 128) else {
            return;
        };
        if self.size == 0 {
            self.begin(&chart.colors);
        }
        if self.size == 0 {
            return;
        }
        let px = |x: i32, y: i32| {
            let inside = (0..128).contains(&x) && (0..128).contains(&y);
            if inside {
                chart.colors[(y * 128 + x) as usize]
            } else {
                EMPTY
            }
        };
        let (size, step) = (self.size, self.size + 4);
        let [fx, fy] = self.from;
        // The part of a cell that a room fills. What is left is between the rooms.
        let full = size as f32 / step as f32;
        let one = 1. / 6.;
        let mut all = Vec::new();
        let mut fill = |[x, y, w, h]: [f32; 4], color: u32| {
            all.push(Paint::Fill(
                [x * one, y * one, w * one, h * one],
                0xff00_0000 | color,
            ));
        };
        let mut signs = Vec::new();
        for i in 0..36 {
            let (x, y) = (i % 6, i / 6);
            let (px_x, px_y) = (fx + x * step, fy + y * step);
            let kind = px(px_x, px_y);
            if kind == EMPTY {
                continue;
            }
            let (gx, gy) = (x as f32, y as f32);
            fill([gx, gy, full, full], color(kind));
            // To the right and below: the same room goes on, or a door is there.
            let gap = 1. - full;
            for (across, side, door, room) in [
                (
                    true,
                    px(px_x + size + 1, px_y),
                    px(px_x + size + 1, px_y + size / 2),
                    [gx + full, gy, gap, full],
                ),
                (
                    false,
                    px(px_x, px_y + size + 1),
                    px(px_x + size / 2, px_y + size + 1),
                    [gx, gy + full, full, gap],
                ),
            ] {
                if side != EMPTY {
                    fill(room, color(side));
                } else if door != EMPTY {
                    let [x, y, w, h] = room;
                    let thin = full * 0.3;
                    let door_at = if across {
                        [x, y + full * 0.35, w, thin]
                    } else {
                        [x + full * 0.35, y, thin, h]
                    };
                    fill(door_at, color(door));
                }
            }
            // The square between four parts of one large room.
            if px(px_x + size + 1, px_y + size + 1) != EMPTY {
                fill([gx + full, gy + full, gap, gap], color(kind));
            }
            let sign = match px(px_x + size / 2, px_y + size / 2) {
                34 => Some(("✔", WHITE)),
                30 if kind != ENTRANCE => Some(("✔", GOOD)),
                18 if kind != 18 => Some(("✖", BAD)),
                119 => Some(("?", WHITE)),
                _ => None,
            };
            let place = [(gx + full / 2.) * one, (gy + full / 2.) * one];
            let room = c.rooms.at([x, y]).filter(|r| {
                let first = r.cells.iter().min_by_key(|c| (c[1], c[0]));
                first == Some(&[x, y]) && kind != ENTRANCE
            });
            let named = room.filter(|_| c.on("names"));
            if let Some((sign, color)) = sign
                && c.on("checks")
                && named.is_none()
            {
                signs.push(Paint::Text(place, 0.09, sign.into(), 0xff00_0000 | color));
            }
            if let Some(room) = named {
                let color = sign.map_or(WHITE, |s| s.1);
                let words: Vec<&str> = room.about.name.split(' ').collect();
                let secrets = room.about.max_secrets;
                let mut lines: Vec<String> = words.iter().map(ToString::to_string).collect();
                if secrets > 0 && c.on("secrets") {
                    lines.push(secrets.to_string());
                }
                let up = lines.len() as f32 / 2. - 0.5;
                for (i, line) in lines.into_iter().enumerate() {
                    let at = [place[0], place[1] + (i as f32 - up) * 0.036];
                    signs.push(Paint::Text(at, 0.036, line, 0xff00_0000 | color));
                }
            }
        }
        all.extend(signs);
        if c.on("heads") {
            let mates = seen.tab.iter().filter_map(|l| super::dungeon::mate(l));
            let mut mates = mates.filter(|m| m.0 != seen.me.name && m.1 != "DEAD");
            let of_map = |at: [f32; 2]| self.grid(at).map(|n| n * one);
            // Where a player really is, which is newer than what the map says.
            let real =
                |b: &Being| [b.at[0], b.at[2]].map(|n| ((n + 200.) / 32. * f64::from(one)) as f32);
            for (own, at, turn) in &chart.people {
                let name = if *own {
                    seen.me.name.clone()
                } else {
                    mates.next().map(|m| m.0).unwrap_or_default()
                };
                let near = seen.beings.iter().find(|b| b.player() && b.name == name);
                let (at, turn) = match near {
                    _ if *own => {
                        let [x, _, z] = seen.me.at;
                        (
                            [x, z].map(|n| ((n + 200.) / 32. * f64::from(one)) as f32),
                            seen.me.yaw,
                        )
                    }
                    Some(b) => (real(b), *turn),
                    None => (of_map(*at), *turn),
                };
                // The boss is elsewhere, and there the map means nothing.
                if at.iter().all(|n| (0. ..=1.).contains(n)) {
                    all.push(Paint::Face(name.clone(), at, 0.075, turn));
                    if c.on("people") && !own {
                        all.push(Paint::Text([at[0], at[1] + 0.06], 0.034, name, 0xffff_ffff));
                    }
                }
            }
        }
        c.out.shown.paints.insert("sky_map", all);
    }
    fn rows(&mut self, c: &mut Ctx, out: &mut Vec<Row>) {
        if c.on("room")
            && let Some(room) = c.rooms.room()
        {
            let secrets = room.about.max_secrets;
            let value = if secrets > 0 {
                format!("{secrets} secrets")
            } else {
                String::new()
            };
            row(out, &room.about.name, value);
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::Try;

    #[test]
    fn the_games_map_becomes_ours() {
        let mut t = Try::new(&["sky_map"]);
        let mut colors = vec![0u8; 128 * 128];
        // The entrance is in the second column and the first row, with a brown room below it.
        for (x0, y0, w, h, color) in [
            (27, 5, 18, 18, 30),
            (27, 27, 18, 40, 63),
            (34, 23, 4, 4, 63),
        ] {
            for y in y0..y0 + h {
                for x in x0..x0 + w {
                    colors[y * 128 + x] = color;
                }
            }
        }
        colors[(27 + 9) * 128 + 27 + 9] = 34;
        t.sky.seen().sky.floor = crate::live::Text::new("F3");
        t.sky.seen().me.at = [-150., 70., -190.];
        let people = vec![(true, [36., 14.], 90.)];
        t.sky.seen().chart = Some(Chart { colors, people });
        t.tick();
        let all = t.sky.shown().paints["sky_map"].clone();
        let rooms = all
            .iter()
            .filter(|p| matches!(p, Paint::Fill([_, _, w, _], _) if *w > 0.12))
            .count();
        // Three places, and what joins the two that are one room.
        assert_eq!(rooms, 4, "{all:?}");
        assert!(
            all.iter()
                .any(|p| matches!(p, Paint::Text(_, _, s, _) if s == "✔"))
        );
        let Some(Paint::Face(name, [x, y], ..)) = all.last() else {
            panic!()
        };
        assert_eq!(name, "Wren");
        assert!((0.24..0.28).contains(x) && *y < 0.1);
    }
}
