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
/// The warp that is closest to a place on the hub, and how far it is from there.
fn warp(c: &Ctx, to: Place) -> Option<(String, f64)> {
    let all = c.facts.table("neu/islands")["island_warps"].as_array()?;
    let one = all.iter().filter(|w| w["mode"] == "hub").filter_map(|w| {
        let at = ["x", "y", "z"].map(|a| w[a].as_f64().unwrap_or(0.));
        Some((w["warp"].as_str()?.to_string(), far(at, to)))
    });
    // Not everyone has these.
    let off = ["rift", "stonks", "carnival", "elizabeth"];
    one.filter(|w| !off.contains(&&*w.0)).min_by(|a, b| a.1.total_cmp(&b.1))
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
            if let Some((name, from)) = warp(c, to) {
                if from + 60. < far(seen.me.at, to) {
                    if c.hit("warp") {
                        c.run(format!("/warp {name}"));
                    }
                    if c.on("near") {
                        c.label([to[0], to[1] + 3.5, to[2]], format!("Warp {name}"), WHITE);
                    }
                }
            }
        }
        if c.on("rare") {
            let all = c.facts.table("sh/events/Diana")["mythological_mobs"].as_object();
            let rare: Vec<&String> = { all.into_iter().flatten() }.filter(|m| m.1["rare"] == true).map(|m| m.0).collect();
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
            Event::Particle { kind, at, count, speed, .. } => {
                let [x, y, z] = *at;
                let here = cell([x, y - 0.5, z]);
                // They come out of the middle of a block's upper side.
                let on = (x - f64::from(here[0]) - 0.5).abs() < 0.1 && (z - f64::from(here[2]) - 0.5).abs() < 0.1;
                let what = match (&**kind, count) {
                    ("enchanted_hit", 4) => "Start",
                    ("crit", 3) => "Creature",
                    ("dripping_lava", 2) if *speed > 0. => "Treasure",
                    ("dripping_lava", 2) if c.now - self.used < 3. && c.on("guess") => {
                        // Someone else's trail is nowhere near this one's last place.
                        let last = self.trail.last().copied().unwrap_or(c.seen.me.eye());
                        if far(last, *at) < 4. {
                            self.trail.push(*at);
                            self.guess = end(&self.trail).filter(|e| far(*e, c.seen.me.at) < 600.).or(self.guess);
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
            Event::Attack { block: Some(at), .. } => self.dug = Some(*at),
            Event::Gained(id, n) => {
                let all = c.facts.table("sh/DianaDrops")["diana_drops"].as_array();
                if c.now - self.used < 600. && all.is_some_and(|a| a.iter().any(|d| d == id)) {
                    c.count(id, *n);
                }
            }
            _ => {}
        }
        if let Event::Use { block: Some(at), .. } = event {
            self.dug = Some(*at);
        }
    }
    fn chat(&mut self, c: &mut Ctx, text: &str) {
        if text.starts_with("You dug out a Griffin Burrow!") || text.starts_with("You finished the Griffin burrow chain!") {
            c.times("Burrows");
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
        if let Some(l) = like(text, "*! You dug out *!").filter(|l| ["Oh", "Uh oh", "Yikes", "Oi", "Good Grief", "Danger", "Woah"].contains(&l[0])) {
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
            && let Some((_, answer)) = { c.facts.table("sh/events/Diana")["sphinx_questions"].as_object().into_iter().flatten() }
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
                u * u * u * from[i] + 3. * u * u * t * handle[i] + 3. * u * t * t * second[i] + t * t * t * to[i]
            })
        };
        let trail: Vec<Place> = (0..12).map(|i| at(f64::from(i) * 0.02)).collect();
        let found = end(&trail).unwrap();
        assert!(far(found, to) < 1., "{found:?}");
        assert_eq!(end(&trail[..3]), None);
    }
}
