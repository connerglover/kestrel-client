//! The chocolate factory, and Hoppity's eggs.
use super::pre::*;

#[derive(Default)]
pub struct Chocolate {
    /// The best thing to buy: its name, how long until it pays, and what it costs.
    best: Option<(String, f64, f64)>,
    stray: bool,
    used: Option<Cell>,
}
const MEALS: [&str; 6] = [
    "Breakfast",
    "Brunch",
    "Lunch",
    "Déjeuner",
    "Dinner",
    "Supper",
];
/// The slot of the first of seven rabbits. A level of each makes one more chocolate than the one before.
const FIRST: usize = 28;

fn cost(t: &Thing) -> Option<f64> {
    let from = t.lore.iter().position(|l| l.trim() == "Cost")?;
    t.lore[from + 1..]
        .iter()
        .find_map(|l| text::num(l.trim().strip_suffix(" Chocolate")?))
}
fn spring(c: &Ctx) -> bool {
    c.seen.sky.date.str().contains("Spring")
}
impl Feature for Chocolate {
    fn id(&self) -> &'static str {
        "sky_chocolate"
    }
    fn tick(&mut self, c: &mut Ctx) {
        let clock = c.seen.clock;
        let full = c.kept()["tower"].as_f64();
        if full.is_some_and(|f| clock > f) {
            c.kept()["tower"] = Value::Null;
            if c.on("tower") {
                c.alert("The Time Tower is charged", GOOD);
            }
        }
        if !c.on("eggs") || !spring(c) {
            return;
        }
        // Fixed places where eggs can lie on this island. The game doesn't say where one is.
        let Some(key) = c.facts.key(c.seen.island()) else {
            return;
        };
        let all = c.facts.table("sh/HoppityEggLocations")["apiEggLocations"][&key].as_object();
        let places: Vec<Cell> = all
            .into_iter()
            .flatten()
            .filter_map(|e| place(e.1.as_str()?))
            .collect();
        let found = c.room("found").get(&key).cloned().unwrap_or_default();
        for at in places {
            let old = found.as_array().is_some_and(|f| f.contains(&json!(at)));
            if far(middle(at), c.seen.me.at) < c.num("range") {
                c.cube(at, if old { GRAY } else { WARN }, true);
            }
        }
    }
    fn hear(&mut self, _: &mut Ctx, event: &Event) {
        if let Event::Use {
            block: Some(at), ..
        } = event
        {
            self.used = Some(*at);
        }
    }
    fn chat(&mut self, c: &mut Ctx, text: &str) {
        if let Some(l) = like(text, "HOPPITY'S HUNT A Chocolate * Egg has appeared!") {
            let meal = l[0].to_string();
            c.room("open").insert(meal.clone(), true.into());
            if c.on("came") {
                c.alert(format!("{meal} egg"), WARN);
            }
        }
        let l = like(text, "HOPPITY'S HUNT You found a Chocolate * Egg*").or(like(
            text,
            "You have already collected this Chocolate * Egg*",
        ));
        if let Some(l) = l {
            c.room("open").insert(l[0].into(), false.into());
            if let (Some(at), Some(key)) = (self.used, c.facts.key(c.seen.island())) {
                let all =
                    c.facts.table("sh/HoppityEggLocations")["apiEggLocations"][&key].as_object();
                let known = { all.into_iter().flatten() }
                    .filter_map(|e| place(e.1.as_str()?))
                    .min_by(|a, b| {
                        far(middle(*a), middle(at)).total_cmp(&far(middle(*b), middle(at)))
                    });
                if let Some(at) = known {
                    let list = c.room("found").entry(key).or_insert_with(|| json!([]));
                    if let Some(list) = list.as_array_mut().filter(|l| !l.contains(&json!(at))) {
                        list.push(json!(at));
                    }
                }
            }
        }
        if text.starts_with("NEW RABBIT!") {
            c.times("New rabbits");
        } else if text.starts_with("DUPLICATE RABBIT!") {
            c.times("Rabbits found twice");
        }
    }
    fn menu(&mut self, c: &mut Ctx, menu: &Menu) {
        if menu.title.contains("Hoppity's Collection") && c.on("missing") {
            for (i, t) in menu.all() {
                if t.has("You have not found this rabbit yet")
                    || t.has("You cannot find this rabbit until you")
                {
                    c.paint(MENU + i, BAD);
                }
            }
        }
        if menu.title != "Chocolate Factory" {
            return;
        }
        let mut stray = false;
        for (i, t) in menu.all() {
            if t.name == "CLICK ME!" || t.name.starts_with("Golden Rabbit") {
                stray = true;
                if c.on("stray") {
                    c.paint(MENU + i, WARN);
                }
            }
        }
        if stray && !self.stray && c.on("stray") {
            c.alert_with("", WHITE, "entity.experience_orb.pickup");
        }
        self.stray = stray;
        if let Some(t) = menu
            .all()
            .find(|(_, t)| t.name.starts_with("Time Tower"))
            .map(|t| t.1)
        {
            let charges = t.line("Charges: ").and_then(text::pair);
            let next = t.line("Next Charge: ").and_then(text::seconds);
            // Eight hours for each charge after the next one.
            if let (Some([have, most]), Some(next)) = (charges, next)
                && have < most
            {
                let left = f64::from(next) + (most - have - 1.).max(0.) * 8. * 3600.;
                c.kept()["tower"] = (c.seen.clock + left).into();
            }
        }
        let mult = menu
            .all()
            .find_map(|(_, t)| text::num(t.line("Total Multiplier: ")?))
            .unwrap_or(1.);
        let rate = menu.all().find_map(|(_, t)| {
            let line = t
                .lore
                .iter()
                .chain([&t.name])
                .find(|l| l.contains(" per second"))?;
            text::num(line)
        });
        let raw = rate.unwrap_or(0.) / mult.max(0.01);
        let mut ways: Vec<(usize, f64, f64)> = Vec::new();
        for (i, t) in menu.all() {
            let gain = match i {
                FIRST..=34 => (i - FIRST + 1) as f64 * mult,
                _ if t.name.starts_with("Coach Jackrabbit") => raw * 0.01,
                // One hour in every eight.
                _ if t.name.starts_with("Time Tower") => raw * 0.1 / 8.,
                _ => continue,
            };
            if let Some(cost) = cost(t).filter(|_| gain > 0.) {
                ways.push((i, cost / gain, cost));
            }
        }
        ways.sort_by(|a, b| a.1.total_cmp(&b.1));
        self.best = ways
            .first()
            .and_then(|w| Some((menu.at(w.0)?.name.clone(), w.1, w.2)));
        if let Some((i, ..)) = ways.first()
            && c.on("best")
        {
            c.paint(MENU + i, GOOD);
        }
        if let Some((_, _, cost)) = &self.best {
            let have = menu
                .all()
                .find_map(|(_, t)| text::num(t.name.strip_suffix(" Chocolate")?));
            if let (Some(have), Some(rate)) = (have, rate.filter(|r| *r > 0.)) {
                c.kept()["ready"] = (c.seen.clock + (cost - have).max(0.) / rate).into();
            }
        }
    }
    fn rows(&mut self, c: &mut Ctx, out: &mut Vec<Row>) {
        let clock = c.seen.clock;
        if c.on("best")
            && c.seen
                .menu
                .as_ref()
                .is_some_and(|m| m.title == "Chocolate Factory")
            && let Some((name, pays, cost)) = &self.best
        {
            row(out, "Best", name);
            row(out, "Costs", short(*cost));
            row(out, "Pays in", span(*pays));
        }
        if c.on("ready")
            && let Some(at) = c.kept()["ready"].as_f64()
        {
            let left = at - clock;
            tinted(
                out,
                if left <= 0. { GOOD_ROW } else { None },
                "Next upgrade",
                if left <= 0. { "Now".into() } else { span(left) },
            );
        }
        if c.on("tower")
            && let Some(at) = c.kept()["tower"].as_f64()
        {
            row(out, "Time Tower full", span(at - clock));
        }
        if c.on("meals") && spring(c) {
            let open = c.room("open").clone();
            for meal in MEALS {
                if open.get(meal) == Some(&Value::Bool(true)) {
                    tinted(out, WARN_ROW, meal, "Not found yet");
                }
            }
        }
    }
}
