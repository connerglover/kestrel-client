//! Kuudra's Hollow.
//!
//! The places of supplies and how a pearl flies are from Odin, Copyright (c) 2025 odtheking,
//! under the BSD 3-Clause License in `data/LICENSE-Odin`.
use super::pre::*;

/// Where supplies belong: the name, where they come up, where they go, and where the sign that
/// says that they arrived stands.
const PILES: [(&str, Cell, Cell); 6] = [
    ("Triangle", [-67, 77, -122], [-94, 78, -106]),
    ("X", [-142, 77, -151], [-106, 78, -112]),
    ("Equals", [-65, 76, -87], [-98, 78, -99]),
    ("Slash", [-113, 77, -68], [-106, 78, -99]),
    ("Shop", [-81, 76, -143], [-98, 78, -112]),
    ("X Cannon", [-143, 76, -125], [-110, 78, -106]),
];
const PHASES: [(&str, &str); 5] = [
    (
        "[NPC] Elle: Okay adventurers, I will go and fish up Kuudra!",
        "Supplies",
    ),
    (
        "[NPC] Elle: OMG! Great work collecting my supplies!",
        "Build",
    ),
    (
        "[NPC] Elle: Phew! The Ballista is finally ready! It should be strong enough to tank Kuudra's blows now!",
        "Fuel and stun",
    ),
    (
        "[NPC] Elle: POW! SURELY THAT'S IT! I don't think he has any more in him!",
        "Last fight",
    ),
    ("KUUDRA DOWN!", "Done"),
];
#[derive(Default)]
pub struct Kuudra {
    /// Which phase, and when each began.
    from: Vec<f64>,
    missing: String,
    /// Who builds faster, until when.
    fresh: BTreeMap<String, f64>,
    build: Option<(i32, i32)>,
    stunned: bool,
}
/// Where to look so that a pearl flies there, high or low.
fn throw(from: Place, to: Cell) -> [Option<Place>; 2] {
    let [dx, dy, dz] = [
        f64::from(to[0]) - from[0],
        f64::from(to[1]) - from[1],
        f64::from(to[2]) - from[2],
    ];
    let flat = dx.hypot(dz);
    let v2 = 1.67 * 1.67;
    // It gets slower on the way.
    let g = 0.05 * (1. + flat * 0.0012);
    let root = v2 * v2 - g * (g * flat * flat + 2. * dy * v2);
    if root < 0. || flat < 1. {
        return [None; 2];
    }
    [root.sqrt(), -root.sqrt()].map(|r| {
        let up = ((v2 + r) / (g * flat)).atan();
        Some([
            from[0] + dx / flat * up.cos() * 10.,
            from[1] + up.sin() * 10.,
            from[2] + dz / flat * up.cos() * 10.,
        ])
    })
}
impl Kuudra {
    fn part(&self) -> usize {
        self.from.len()
    }
}
impl Feature for Kuudra {
    fn id(&self) -> &'static str {
        "sky_kuudra"
    }
    fn arrived(&mut self, _: &mut Ctx) {
        *self = Self::default();
    }
    fn tick(&mut self, c: &mut Ctx) {
        let seen = c.seen;
        if seen.island() != "Kuudra" {
            return;
        }
        self.fresh.retain(|_, until| *until > c.now);
        let named = |text: &str| {
            seen.beings
                .iter()
                .filter(move |b| b.kind == "armor_stand" && b.name.contains(text))
                .map(|b| b.at)
                .collect::<Vec<_>>()
        };
        if self.part() == 1 {
            let done = named("SUPPLIES RECEIVED");
            for (name, _, to) in PILES {
                // The sign stands beside the pile and not on it.
                if done
                    .iter()
                    .any(|d| (d[0] - f64::from(to[0])).hypot(d[2] - f64::from(to[2])) < 3.)
                {
                    continue;
                }
                let color = if self
                    .missing
                    .replace(' ', "")
                    .eq_ignore_ascii_case(&name.replace(' ', ""))
                {
                    GOOD
                } else {
                    WARN
                };
                if c.on("piles") {
                    c.place(to, name, color);
                }
                if c.on("pearls") {
                    for at in throw(seen.me.eye(), to).into_iter().flatten() {
                        let low = at.map(|n| n - 0.08);
                        c.mark(Shape::Cube([low, low.map(|n| n + 0.16)], 0.8), color, true);
                        c.label([at[0], at[1] + 0.25, at[2]], name, color);
                    }
                }
            }
            if c.on("supplies") {
                for b in seen.beings.iter().filter(|b| b.kind == "giant") {
                    // It carries the crate in front of it.
                    let way = f64::from(b.turn + 130.).to_radians();
                    c.place(
                        cell([b.at[0] + 3.7 * way.cos(), 73., b.at[2] + 3.7 * way.sin()]),
                        "Supplies",
                        BLUE,
                    );
                }
            }
        }
        if self.part() == 2 {
            for b in &seen.beings {
                if let Some(l) = like(&b.name, "Building Progress *% (* Players Helping)") {
                    self.build = Some((text::whole(l[0]), text::whole(l[1])));
                }
                if b.name.starts_with("PROGRESS: ") && b.name.ends_with('%') && c.on("build") {
                    c.place(cell(b.at), &b.name.replace("PROGRESS: ", ""), WARN);
                }
            }
            let at = c.num("stun");
            if at > 0. && !self.stunned && self.build.is_some_and(|b| f64::from(b.0) >= at) {
                self.stunned = true;
                c.alert("Go to stun", BLUE);
            }
        }
        if let Some(boss) = seen
            .beings
            .iter()
            .find(|b| b.kind == "magma_cube" && b.wide > 14.)
            && c.on("health")
        {
            c.around(boss, WARN);
            let [x, y, z] = boss.middle();
            // The last quarter counts for all of its real health on the highest tier.
            let health = f64::from(boss.health);
            let last = health <= 25_000. && seen.board.iter().any(|l| l.contains("(T5)"));
            let text = if last {
                format!("{:.1}M", health * 0.0096)
            } else {
                format!("{:.1}%", health / 1000.)
            };
            c.label([x, y, z], text, WARN);
        }
        if c.on("fuel") && self.part() == 3 {
            for at in seen
                .beings
                .iter()
                .filter(|b| b.name.contains("Volatile Fuel") || b.name.contains("Fuel Cell"))
                .map(|b| b.at)
            {
                c.place(cell(at), "Fuel", BLUE);
            }
        }
        if c.on("poison") {
            let carried = seen.carried();
            let left = carried.get("TOXIC_ARROW_POISON").copied().unwrap_or(0)
                + carried.get("TWILIGHT_ARROW_POISON").copied().unwrap_or(0);
            if left < 16 && c.now > 20. && c.once("poison", 3600.) {
                c.alert(format!("Arrow poison: {left}"), WARN);
            }
        }
    }
    fn chat(&mut self, c: &mut Ctx, text: &str) {
        if c.seen.island() != "Kuudra" {
            return;
        }
        if let Some(i) = PHASES
            .iter()
            .position(|p| text.contains(p.0))
            .filter(|i| *i >= self.part())
        {
            self.from.resize(i, c.now);
            self.from.push(c.now);
            if i == 4 {
                c.times("Runs");
                let took = c.now - self.from[0];
                let best = c.kept()["best"].as_f64();
                if best.is_none_or(|b| took < b) {
                    c.kept_map().insert("best".into(), took.into());
                    c.say(format!("Your fastest run: {}", span(took)));
                }
            }
        }
        if text
            == "Your Fresh Tools Perk bonus doubles your building speed for the next 10 seconds!"
        {
            let name = c.seen.me.name.clone();
            self.fresh.insert(name, c.now + 10.);
        }
        if let Some(l) = like(text, "* destroyed one of Kuudra's pods!")
            && c.on("stunned")
        {
            c.alert(format!("{} stunned Kuudra", l[0]), GOOD);
        }
    }
    fn hides(&mut self, c: &mut Ctx, m: &Message) -> bool {
        // What teammates say isn't a line of the game, so it comes this way.
        if c.seen.island() == "Kuudra"
            && let Some(who) = text::speaker(&m.text).filter(|s| s.place == "Party")
        {
            if who.said == "FRESH" {
                self.fresh.insert(who.name.into(), c.now + 10.);
            }
            let l = like(who.said, "No *!").or(like(who.said, "No*!"));
            if let Some(l) = l.filter(|l| l[0].len() < 10) {
                self.missing = l[0].trim().into();
                if c.on("piles") {
                    c.alert(format!("No supplies at {}", self.missing), WARN);
                }
            }
        }
        false
    }
    fn rows(&mut self, c: &mut Ctx, out: &mut Vec<Row>) {
        if c.seen.island() != "Kuudra" {
            return;
        }
        if let Some((done, who)) = self.build.filter(|_| self.part() == 2 && c.on("build")) {
            row(out, "Build", format!("{done}%"));
            row(out, "Builders", who);
            row(out, "Fresh Tools", self.fresh.len());
        }
        if c.on("times") {
            for (i, from) in self.from.iter().enumerate().take(4) {
                let to = self.from.get(i + 1).copied().unwrap_or(c.now);
                row(out, PHASES[i].1, span(to - from));
            }
        }
        if c.on("team") {
            for (name, health) in c.seen.board.iter().filter_map(|l| {
                let (name, health) = l.rsplit_once(' ')?;
                health.ends_with('❤').then_some((name, health))
            }) {
                row(out, name, health);
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::{live::Text, tests::*};

    #[test]
    fn a_run_has_its_phases() {
        let mut t = Try::new(&["sky_kuudra"]);
        t.sky.seen().sky.island = Text::new("Kuudra");
        t.set("sky_kuudra", "piles", json!(true));
        t.chat(PHASES[0].0);
        t.sky.seen().beings = vec![being(
            1,
            "armor_stand",
            "✓ SUPPLIES RECEIVED ✓",
            [-94., 79., -106.],
        )];
        let labels = t.tick().labels();
        assert!(
            labels.contains(&"Shop".into()) && !labels.contains(&"Triangle".into()),
            "{labels:?}"
        );
        t.wait(30.);
        t.chat(PHASES[1].0);
        t.sky.seen().beings = vec![being(
            1,
            "armor_stand",
            "Building Progress 80% (3 Players Helping)",
            [0.; 3],
        )];
        t.tick();
        let rows = t.rows("sky_kuudra");
        assert!(rows.contains(&"Supplies: 0:31".into()), "{rows:?}");
        assert!(rows.contains(&"Build: 80%".into()), "{rows:?}");
        assert!(t.alerts().contains(&"Go to stun".into()));
        let [high, low] = throw([-70., 79., -120.], [-94, 78, -106]);
        assert!(high.unwrap()[1] > low.unwrap()[1]);
    }
}
