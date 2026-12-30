//! Diana's Mythological Ritual: burrows, where the next one is, and what comes out of them.
use super::pre::*;

#[derive(Default)]
pub struct Diana {
    /// Burrows that are close: what is in them.
    burrows: BTreeMap<Cell, &'static str>,
    /// Where drops of the spade's light went, and when the spade was used.
    trail: Vec<Place>,
    used: f64,
    guess: Option<Place>,
    dug: Option<Cell>,
    /// Dots of an arrow above a burrow that was dug, their color, and when the last one came.
    dots: Vec<Place>,
    reach: [f64; 2],
    dotted: f64,
    /// When the game said that the player dug a burrow.
    told: f64,
}
/// How far away the next burrow is, by the color of the arrow.
const REACH: &[([f32; 3], [f64; 2])] = &[
    ([0., 128., 0.], [0., 117.]),
    ([255., 255., 0.], [112., 282.]),
    ([255., 0., 0.], [281., 600.]),
];
/// The arrow among these dots, as its lower end and the direction it points to. Its shaft has 20
/// dots in a line, and its head has two more beside the second dot from the tip.
fn arrow(dots: &[Place]) -> Option<(Place, Place)> {
    let off = |a: Place, b: Place| [0, 1, 2].map(|i| b[i] - a[i]);
    for a in dots {
        for b in dots {
            let way = off(*a, *b);
            let long = far(*a, *b);
            // 19 steps of about 0.1.
            if !(1.4..2.4).contains(&long) {
                continue;
            }
            let on = |p: &&Place| {
                let to = off(*a, **p);
                let t = (0..3).map(|i| to[i] * way[i]).sum::<f64>() / long / long;
                (-0.001..1.001).contains(&t)
                    && far([0, 1, 2].map(|i| to[i] - way[i] * t), [0.; 3]) < 0.001
            };
            if dots.iter().filter(on).count() != 20 {
                continue;
            }
            let near = |from: Place, to: Place| {
                let second = [0, 1, 2].map(|i| from[i] + (to[i] - from[i]) / 19.);
                let close = |p: &&Place| (0.01..0.125).contains(&far(**p, second));
                dots.iter().filter(close).count()
            };
            if near(*b, *a) > near(*a, *b) {
                return Some((*a, way.map(|n| n / long)));
            }
        }
    }
    None
}
/// The block that an arrow points to. It starts above the middle of one block and points to the
/// middle of another, so it is the one that the line meets best.
fn pointed(world: &dyn World, from: Place, way: Place, [least, most]: [f64; 2]) -> Option<Cell> {
    // Each whole step along the slowest direction can meet the middle of a block.
    let slow = (0..3)
        .filter(|i| (way[*i] * most).abs() > 0.9)
        .min_by(|a, b| way[*a].abs().total_cmp(&way[*b].abs()))?;
    let steps = (way[slow].abs() * most) as i32;
    let mut best: Option<(f64, Cell)> = None;
    for i in 1..=steps {
        let t = f64::from(i) / way[slow].abs();
        let at = [0, 1, 2].map(|a| from[a] + way[a] * t);
        let block = cell(at);
        let there = world.block(block);
        // Nothing is known of what is too far away.
        if t < least || !(there.name.is_empty() || there.name == "grass_block") {
            continue;
        }
        let miss = far(middle(block), at) / t;
        if best.is_none_or(|b| miss < b.0 * 0.99 - 1e-9) {
            best = Some((miss, block));
        }
    }
    best.map(|b| b.1)
}
/// Fit a curve of the third degree through places that follow each other: its four parts.
fn curve(all: &[Place]) -> Option<[[f64; 4]; 3]> {
    if all.len() < 5 {
        return None;
    }
    // The equations for the least squares, solved for all three directions at once.
    let mut m = [[0.; 7]; 4];
    for (t, at) in all.iter().enumerate() {
        let t = t as f64;
        let powers = [1., t, t * t, t * t * t];
        for i in 0..4 {
            for j in 0..4 {
                m[i][j] += powers[i] * powers[j];
            }
            for j in 0..3 {
                m[i][4 + j] += powers[i] * at[j];
            }
        }
    }
    for i in 0..4 {
        let best = (i..4).max_by(|a, b| m[*a][i].abs().total_cmp(&m[*b][i].abs()))?;
        m.swap(i, best);
        if m[i][i].abs() < 1e-9 {
            return None;
        }
        for r in 0..4 {
            if r != i {
                let k = m[r][i] / m[i][i];
                #[allow(clippy::needless_range_loop)]
                for c in i..7 {
                    m[r][c] -= k * m[i][c];
                }
            }
        }
    }
    Some([0, 1, 2].map(|j| [0, 1, 2, 3].map(|i| m[i][4 + j] / m[i][i])))
}
/// Where the trail of the spade ends. It is a Bezier curve whose first handle depends on how
/// steep it begins, so its start is enough to know how long it is.
fn end(trail: &[Place]) -> Option<Place> {
    let c = curve(trail)?;
    let [dx, dy, dz] = c.map(|p| p[1]);
    let speed = (dx * dx + dy * dy + dz * dz).sqrt();
    if speed < 1e-6 {
        return None;
    }
    let steep = -dy.atan2(dx.hypot(dz));
    // The light starts lower than the eye, so look for the angle that looks like this one.
    let (mut low, mut high) = (-std::f64::consts::FRAC_PI_2, std::f64::consts::FRAC_PI_2);
    for _ in 0..60 {
        let mid = (low + high) / 2.;
        if (mid.sin() - 0.75).atan2(mid.cos()) < steep {
            low = mid;
        } else {
            high = mid;
        }
    }
    let handle = (25. - 24. * low.sin()).max(0.).sqrt();
    let t = 3. * handle / speed;
    Some(c.map(|p| p[0] + t * (p[1] + t * (p[2] + t * p[3]))))
}
fn spade(c: &Ctx) -> bool {
    let id = c.seen.held().map_or("", |t| t.plain_id());
    let known = &c.facts.table("sh/events/Diana")["spade_types"];
    known.as_array().is_some_and(|a| a.iter().any(|s| s == id)) || id == "ANCESTRAL_SPADE"
}
impl Feature for Diana {
    fn id(&self) -> &'static str {
        "sky_diana"
    }
    fn arrived(&mut self, _: &mut Ctx) {
        *self = Self::default();
    }
    fn tick(&mut self, c: &mut Ctx) {
        let seen = c.seen;
        if seen.island() != "Hub" {
            return;
        }
        for (at, what) in &self.burrows {
            let color = match *what {
                "Treasure" => WARN,
                "Creature" => BAD,
                _ => GOOD,
            };
            c.place(*at, what, color);
        }
        if c.now - self.dotted > 2. {
            self.dots.clear();
        } else if c.now - self.told < 2.
            && let Some((from, way)) = arrow(&self.dots)
        {
            self.dots.clear();
            // It floats a block above the middle of the burrow.
            let from = [from[0], from[1] - 1.5, from[2]];
            if let Some([x, y, z]) = pointed(c.world, from, way, self.reach) {
                self.guess = Some([f64::from(x) + 0.5, f64::from(y) + 1., f64::from(z) + 0.5]);
            }
        }
        // Once a burrow is close to the guess, the guess is not needed any more.
        if let Some(to) = self.guess {
            let flat = |at: &Cell| (f64::from(at[0]) - to[0]).hypot(f64::from(at[2]) - to[2]);
            if self.burrows.keys().any(|b| flat(b) < 15.) || flat(&cell(seen.me.at)) < 5. {
                self.guess = None;
            }
        }
        if let Some(to) = self.guess {
            c.mark(Shape::Beam(to), PURPLE, true);
            c.label([to[0], to[1] + 2., to[2]], "Guess", PURPLE);
            if let Some((name, from)) = super::warps::warp(c, "HUB", to)
                && from + 60. < far(seen.me.at, to)
            {
                if c.hit("warp") {
                    c.run(format!("/warp {name}"));
                }
                if c.on("near") {
                    c.label([to[0], to[1] + 3.5, to[2]], format!("Warp {name}"), WHITE);
                }
            }
        }
        if c.on("rare") {
            let all = c.facts.table("sh/events/Diana")["mythological_mobs"].as_object();
            let rare: Vec<&String> = { all.into_iter().flatten() }
                .filter(|m| m.1["rare"] == true)
                .map(|m| m.0)
                .collect();
            for b in seen.beings.iter().filter(|b| b.kind == "armor_stand") {
                if let Some(name) = rare.iter().find(|r| b.name.contains(r.as_str()))
                    && let Some(mob) = seen.under(b)
                {
                    c.around(mob, PURPLE);
                    c.label([b.at[0], b.at[1] + 1., b.at[2]], name.as_str(), PURPLE);
                    c.alert_every(60., name, PURPLE);
                }
            }
        }
        if c.hit("share") {
            let [x, y, z] = cell(seen.me.at);
            c.run(format!("/pc x: {x}, y: {y}, z: {z}"));
        }
        if spade(c) && c.on("pet") && !seen.sky.pet.str().contains("Griffin") {
            c.alert_every(120., "Your pet is no Griffin", WARN);
        }
    }
    fn hear(&mut self, c: &mut Ctx, event: &Event) {
        if c.seen.island() != "Hub" {
            return;
        }
        match event {
            Event::Particle {
                kind,
                at,
                count,
                speed,
                spread,
            } => {
                if kind == "dust" && *count == 0 && *speed == 1. {
                    // The server puts the color where other particles have how far they spread.
                    let reach = REACH.iter().find(|r| r.0 == *spread);
                    if let Some((_, reach)) = reach.filter(|_| c.on("guess"))
                        && far(*at, c.seen.me.at) < 6.
                        && !self.dots.contains(at)
                        && self.dots.len() < 200
                    {
                        self.dots.push(*at);
                        (self.reach, self.dotted) = (*reach, c.now);
                    }
                    return;
                }
                let [x, y, z] = *at;
                let here = cell([x, y - 0.5, z]);
                // They come out of the middle of a block's upper side.
                let on = (x - f64::from(here[0]) - 0.5).abs() < 0.1
                    && (z - f64::from(here[2]) - 0.5).abs() < 0.1;
                let what = match (&**kind, count) {
                    ("enchanted_hit", 4) => "Start",
                    ("crit", 3) => "Creature",
                    ("dripping_lava", 2) if *speed > 0. => "Treasure",
                    ("dripping_lava", 2) if c.now - self.used < 3. && c.on("guess") => {
                        // Someone else's trail is nowhere near this one's last place.
                        let last = self.trail.last().copied().unwrap_or(c.seen.me.eye());
                        if far(last, *at) < 4. {
                            self.trail.push(*at);
                            self.guess = end(&self.trail)
                                .filter(|e| far(*e, c.seen.me.at) < 600.)
                                .or(self.guess);
                        }
                        return;
                    }
                    _ => return,
                };
                if on && c.on("burrows") && !matches!(&*c.world.block(here).name, "air" | "") {
                    self.burrows.entry(here).or_insert(what);
                }
            }
            Event::Use { .. } if spade(c) => {
                self.used = c.now;
                self.trail.clear();
            }
            Event::Attack {
                block: Some(at), ..
            } => self.dug = Some(*at),
            Event::Gained(id, n) => {
                let all = c.facts.table("sh/DianaDrops")["diana_drops"].as_array();
                if c.now - self.used < 600. && all.is_some_and(|a| a.iter().any(|d| d == id)) {
                    c.count(id, *n);
                }
            }
            _ => {}
        }
        if let Event::Use {
            block: Some(at), ..
        } = event
        {
            self.dug = Some(*at);
        }
    }
    fn chat(&mut self, c: &mut Ctx, text: &str) {
        if text.starts_with("You dug out a Griffin Burrow!")
            || text.starts_with("You finished the Griffin burrow chain!")
        {
            c.times("Burrows");
            self.told = c.now;
            if let Some(at) = self.dug {
                self.burrows.remove(&at);
            }
            self.used = self.used.max(c.now - 3.);
        }
        if let Some(l) = like(text, "Wow! You dug out * coins!")
            && let Some(n) = text::num(l[0])
        {
            c.coins(n);
        }
        if let Some(l) = like(text, "*! You dug out *!").filter(|l| {
            ["Oh", "Uh oh", "Yikes", "Oi", "Good Grief", "Danger", "Woah"].contains(&l[0])
        }) {
            let name = l[1].trim_start_matches("a ").trim().to_string();
            c.times(&name);
            let all = &c.facts.table("sh/events/Diana")["mythological_mobs"];
            if all[&name]["rare"] == true && c.on("rare") {
                c.alert_with(&name, PURPLE, "entity.player.levelup");
            }
            let since = c.room("since");
            for n in since.values_mut() {
                *n = (n.as_i64().unwrap_or(0) + 1).into();
            }
            if all[&name]["rare"] == true {
                since.insert(name, 0.into());
            }
        }
        if c.on("sphinx")
            && let Some((_, answer)) = {
                c.facts.table("sh/events/Diana")["sphinx_questions"]
                    .as_object()
                    .into_iter()
                    .flatten()
            }
            .find(|q| text.contains(q.0.as_str()) && q.0.len() > 4)
        {
            c.alert(answer.as_str().unwrap_or(""), GOOD);
        }
    }
    fn rows(&mut self, c: &mut Ctx, out: &mut Vec<Row>) {
        if self.used == 0. || c.now - self.used > 300. {
            return;
        }
        if c.on("since") {
            for (name, n) in &*c.room("since") {
                row(out, &format!("Since {name}"), n);
            }
        }
        if c.on("profit") {
            c.tally_rows(out);
        }
    }
    fn screen(&mut self, c: &mut Ctx, out: &mut Vec<Row>) {
        c.tally_screen(out);
    }
    fn press(&mut self, c: &mut Ctx, button: &str, _: &str) {
        c.tally_press(button);
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::Blocks;

    #[test]
    fn an_arrow_points_to_a_block() {
        // From above the middle of one block to the middle of another one.
        let (from, to) = ([10.5, 71.5, 20.5], [73, 64, -30]);
        let goal = middle(to);
        let start = [from[0], from[1] + 1.5, from[2]];
        let long = far(from, goal);
        let way = [0, 1, 2].map(|i| (goal[i] - from[i]) / long);
        let at = |n: f64| [0, 1, 2].map(|i| start[i] + way[i] * n * 0.1);
        let mut dots: Vec<Place> = (0..20).map(|n| at(f64::from(n))).collect();
        assert_eq!(arrow(&dots), None);
        let side = [
            way[2] / way[0].hypot(way[2]),
            0.,
            -way[0] / way[0].hypot(way[2]),
        ];
        for s in [-0.08, 0.08] {
            let second = at(18.);
            dots.push([0, 1, 2].map(|i| second[i] + side[i] * s));
        }
        dots.reverse();
        let (base, found) = arrow(&dots).unwrap();
        assert!(far(base, start) < 1e-6 && far(found, way) < 1e-6);
        let world = Blocks(BTreeMap::new());
        assert_eq!(pointed(&world, from, found, [0., 117.]), Some(to));
    }
    #[test]
    fn a_trail_leads_to_its_end() {
        // A Bezier curve as the spade draws it, straight ahead.
        let (from, to, steep) = ([0., 0., 0.], [100., -10., 0.], 0.3f64);
        let low = [steep.cos(), -(steep.sin() - 0.75), 0.];
        // Its slope belongs to a handle that is as long as the angle says.
        let len = (25. - 24. * steep.sin()).sqrt();
        let size = (low[0] * low[0] + low[1] * low[1]).sqrt();
        let handle = low.map(|n| n / size * len);
        let second = [60., 30., 0.];
        let at = |t: f64| {
            [0, 1, 2].map(|i| {
                let u = 1. - t;
                u * u * u * from[i]
                    + 3. * u * u * t * handle[i]
                    + 3. * u * t * t * second[i]
                    + t * t * t * to[i]
            })
        };
        let trail: Vec<Place> = (0..12).map(|i| at(f64::from(i) * 0.02)).collect();
        let found = end(&trail).unwrap();
        assert!(far(found, to) < 1., "{found:?}");
        assert_eq!(end(&trail[..3]), None);
    }
}
