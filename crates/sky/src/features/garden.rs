//! The garden: crops, visitors, pests and the composter.
use super::pre::*;

#[derive(Default)]
pub struct Garden {
    /// The mouse doesn't turn the player.
    locked: bool,
    /// What the tool counted last, and what came in the last minutes: when, and how many.
    count: Option<(String, f64)>,
    crops: Vec<(f64, f64)>,
    crop: &'static Crop,
    low: bool,
}
#[derive(Debug)]
struct Crop {
    name: &'static str,
    /// What the block is called, the item it gives, and how many make one point of farming weight.
    block: &'static str,
    item: &'static str,
    weight: f64,
}
impl Default for &'static Crop {
    fn default() -> Self {
        &CROPS[0]
    }
}
const fn crop(name: &'static str, block: &'static str, item: &'static str, weight: f64) -> Crop {
    Crop {
        name,
        block,
        item,
        weight,
    }
}
const CROPS: &[Crop] = &[
    crop("Wheat", "wheat", "WHEAT", 100_000.),
    crop("Carrot", "carrots", "CARROT_ITEM", 300_000.),
    crop("Potato", "potatoes", "POTATO_ITEM", 298_328.),
    crop("Nether Wart", "nether_wart", "NETHER_STALK", 248_607.),
    crop("Pumpkin", "pumpkin", "PUMPKIN", 99_236.),
    crop("Melon Slice", "melon", "MELON", 488_436.),
    crop("Cocoa Beans", "cocoa", "INK_SACK-3", 276_734.),
    crop("Sugar Cane", "sugar_cane", "SUGAR_CANE", 198_885.),
    crop("Cactus", "cactus", "CACTUS", 178_731.),
    crop("Mushroom", "mushroom", "RED_MUSHROOM", 90_944.),
    crop("Sunflower", "sunflower", "DOUBLE_PLANT", 200_000.),
    crop("Moonflower", "moonflower", "MOONFLOWER", 200_000.),
    crop("Wild Rose", "rose_bush", "WILD_ROSE", 200_000.),
];
/// The garden has five by five plots of this many blocks, with the barn in the middle.
const PLOT: f64 = 96.;
fn edge(plot: i32) -> f64 {
    f64::from(plot) * PLOT - 240.
}
/// Which plot has this name, such as 12 or the name its owner gave it.
fn plot(c: &Ctx, name: &str) -> Option<[i32; 2]> {
    let all = c.facts.table("neu/garden")["plots"].as_object()?;
    let one = all.values().find(|p| {
        let own = text::clean(p["name"].as_str().unwrap_or(""));
        own.trim_start_matches("Plot").trim() == name
    })?;
    Some(["x", "y"].map(|a| one[a].as_i64().unwrap_or(2) as i32))
}
impl Garden {
    fn per_hour(&self, now: f64) -> f64 {
        let since = self.crops.first().map_or(0., |c| now - c.0);
        let sum: f64 = self.crops.iter().map(|c| c.1).sum();
        if since > 10. { sum / since * 3600. } else { 0. }
    }
    /// What all visitors want together, by the item.
    fn wanted(c: &mut Ctx) -> BTreeMap<String, i64> {
        let here: Vec<String> = c.seen.part("Visitors").map(String::from).collect();
        let list = c.room("visitors");
        // Whoever isn't in the player list any more got it or is gone.
        list.retain(|name, _| here.is_empty() || here.iter().any(|h| h.contains(name.as_str())));
        let mut sum = BTreeMap::new();
        for one in list
            .values()
            .flat_map(|v| v.as_array().into_iter().flatten())
        {
            let id = one[0].as_str().unwrap_or("").to_string();
            *sum.entry(id).or_default() += one[1].as_i64().unwrap_or(0);
        }
        sum
    }
    /// What someone asks for, and what they give.
    fn offer(c: &Ctx, t: &Thing) -> (Vec<(String, i64)>, f64) {
        let (mut wants, mut copper, mut gives) = (Vec::new(), 0., false);
        for line in &t.lore {
            let line = line.trim();
            if line.starts_with("Rewards:") {
                gives = true;
            } else if gives {
                let brass = line.strip_suffix("Copper").or(line.strip_suffix("Brass"));
                copper = brass.and_then(text::num).unwrap_or(copper);
            } else if !line.is_empty() && !line.ends_with(':') {
                let (name, n) = match line.rsplit_once(" x") {
                    Some((name, n)) => (name, text::num(n).unwrap_or(1.) as i64),
                    None => (line, 1),
                };
                if let Some(id) = c.facts.find(name) {
                    wants.push((id.to_string(), n));
                }
            }
        }
        (wants, copper)
    }
}
/// What a trade for medals brings, and that for each bronze one.
fn medals(c: &Ctx, t: &Thing) -> Option<(f64, f64)> {
    // The count stands behind or in front: `Enchanted Hay Bale x4`, `2 Gold medals`.
    let part = |line: &str| {
        let line = line.trim();
        let (name, n) = match (line.rsplit_once(" x"), line.split_once(' ')) {
            (Some((name, n)), _) if n.parse::<f64>().is_ok() => (name, text::num(n)),
            (_, Some((n, name))) if n.starts_with(|c: char| c.is_ascii_digit()) => {
                (name, text::num(n))
            }
            _ => (line, None),
        };
        (name.to_string(), n.unwrap_or(1.))
    };
    let from = t.lore.iter().position(|l| l.trim() == "Cost")?;
    let (mut bronze, mut cost) = (0., 0.);
    for line in t.lore[from + 1..]
        .iter()
        .take_while(|l| !l.trim().is_empty())
    {
        let (name, n) = part(line);
        let low = name.to_lowercase();
        let medal = [
            ("gold medal", 8.),
            ("silver medal", 2.),
            ("bronze medal", 1.),
        ];
        if let Some((_, worth)) = medal.iter().find(|m| low.contains(m.0)) {
            bronze += worth * n;
        } else if low.starts_with("coin") {
            cost += n;
        } else {
            // Without a price for a part of it, any sum would be wrong.
            cost += c.prices.cost(c.facts.find(&name)?)? * n;
        }
    }
    let (name, n) = part(&t.name);
    let id = t.id();
    let id = if id.is_empty() {
        c.facts.find(&name)?.into()
    } else {
        id
    };
    let gain = c.worth(&id)? * n.max(f64::from(t.count)) - cost;
    (bronze > 0.).then(|| (gain, gain / bronze))
}
impl Feature for Garden {
    fn id(&self) -> &'static str {
        "sky_garden"
    }
    fn tick(&mut self, c: &mut Ctx) {
        let seen = c.seen;
        if c.hit("lock") {
            self.locked = !self.locked;
            c.alert(
                if self.locked {
                    "Mouse locked"
                } else {
                    "Mouse free"
                },
                WHITE,
            );
        }
        if seen.island() != "Garden" {
            self.locked = false;
            return;
        }
        c.out.shown.locked |= self.locked;
        if let Some(t) = seen.held() {
            let n = t.number("farmed_cultivating").max(t.number("mined_crops"));
            let id = t.uuid().to_string();
            match &mut self.count {
                Some((same, old)) if *same == id => {
                    if n > *old {
                        self.crops.push((c.now, n - *old));
                    }
                    *old = n;
                }
                _ if n > 0. => {
                    self.count = Some((id, n));
                    self.crops.clear();
                }
                _ => {}
            }
        }
        // Two minutes are enough to know how fast it goes, and a break ends that.
        if self.crops.last().is_some_and(|l| c.now - l.0 > 20.) {
            self.crops.clear();
        }
        self.crops.retain(|l| c.now - l.0 < 120.);
        let me = seen.me.at;
        let here = [me[0], me[2]].map(|n| ((n + 240.) / PLOT).floor() as i32);
        let border = |[x, z]: [i32; 2], y: f64| {
            let [x0, x1, z0, z1] = [edge(x), edge(x + 1), edge(z), edge(z + 1)];
            Shape::Path(vec![
                [x0, y, z0],
                [x1, y, z0],
                [x1, y, z1],
                [x0, y, z1],
                [x0, y, z0],
            ])
        };
        if c.on("borders") {
            for up in [0., 8., 16.] {
                c.mark(border(here, 67. + up), WARN, false);
            }
        }
        if c.on("plots") {
            let plots = seen
                .part("Pests")
                .find_map(|l| l.strip_prefix("Plots:"))
                .unwrap_or("")
                .to_string();
            for name in plots.split(',').map(str::trim).filter(|p| !p.is_empty()) {
                if let Some(at) = plot(c, name) {
                    c.mark(border(at, 72.), BAD, true);
                    if at != here {
                        let place = [edge(at[0]) + PLOT / 2., 80., edge(at[1]) + PLOT / 2.];
                        c.label(place, format!("Pests, plot {name}"), BAD);
                    }
                }
            }
        }
        if c.on("composter") {
            let time = seen
                .part("Composter")
                .find_map(|l| l.strip_prefix("Time Left:"))
                .unwrap_or("")
                .trim();
            let low = time == "INACTIVE" || text::seconds(time).is_some_and(|s| s > 0 && s < 600);
            if low && !self.low {
                c.alert("The composter is nearly empty", WARN);
            }
            self.low = low;
        }
        if c.on("traps") {
            let full = seen.line("Full Traps:");
            if !full.is_empty() && full != "None" && c.once("traps", 300.) {
                c.alert(format!("Traps are full: {full}"), GOOD);
            }
        }
        let next = c.kept()["stage"].as_f64().unwrap_or(0.);
        if next > 0. && seen.clock > next {
            c.kept()["stage"] = Value::Null;
            if c.on("greenhouse") {
                c.alert("The greenhouse grew", GOOD);
            }
        }
    }
    fn hear(&mut self, c: &mut Ctx, event: &Event) {
        if let Event::Attack {
            block: Some(at), ..
        } = event
            && let Some(crop) = { CROPS.iter() }.find(|k| c.world.block(*at).name.contains(k.block))
        {
            self.crop = crop;
        }
    }
    fn menu(&mut self, c: &mut Ctx, menu: &Menu) {
        if let Some(t) = menu.find("Accept Offer").map(|f| f.1) {
            let (wants, _) = Self::offer(c, t);
            let name = menu.title.clone();
            c.room("visitors").insert(name, json!(wants));
        }
        if menu.title == "Crop Diagnostics"
            && let Some(left) = menu
                .all()
                .find_map(|(_, t)| text::seconds(t.line("Next Stage: ")?))
        {
            c.kept()["stage"] = (c.seen.clock + f64::from(left)).into();
        }
    }
    fn tip(&mut self, c: &mut Ctx, t: &Thing, out: &mut Vec<Line>) {
        let anita = c.seen.menu.as_ref().is_some_and(|m| m.title == "Anita");
        if anita && c.on("medals") {
            if let Some((all, one)) = medals(c, t) {
                let color = if one > 0. { GOOD } else { BAD };
                for (label, n) in [("Profit", all), ("For each bronze medal", one)] {
                    out.push(Line {
                        label: label.into(),
                        value: short(n),
                        color,
                    });
                }
            }
            return;
        }
        if t.name != "Accept Offer" || !c.on("list") {
            return;
        }
        let (wants, copper) = Self::offer(c, t);
        let sum: f64 = wants
            .iter()
            .map(|(id, n)| c.prices.cost(id).unwrap_or(0.) * *n as f64)
            .sum();
        let mut line = |label: &str, value: String| {
            out.push(Line {
                label: label.into(),
                value,
                color: WARN,
            });
        };
        line("Costs", short(sum));
        if copper > 0. {
            line("For each copper", short(sum / copper));
        }
    }
    fn chat(&mut self, c: &mut Ctx, text: &str) {
        for form in ["You received *x * for killing *!", "* Dicer dropped *x *!"] {
            if let Some(l) = like(text, form) {
                let (n, name) = if form.starts_with('*') {
                    (l[1], l[2])
                } else {
                    (l[0], l[1])
                };
                if let (Some(n), Some(id)) = (text::num(n), c.facts.find(name).map(String::from)) {
                    c.count(&id, n as i64);
                }
                c.times(if form.starts_with('*') {
                    "Dicer"
                } else {
                    "Pests"
                });
            }
        }
        if let Some((_, name)) = text.split_once("RARE CROP! ") {
            let name = name.split(" (").next().unwrap_or(name).trim();
            if let Some(id) = c.facts.find(name).map(String::from) {
                c.count(&id, 1);
            }
            c.times("Rare crops");
        }
        if let Some(l) = like(text, "OFFER ACCEPTED with * (*)") {
            let name = l[0].to_string();
            c.room("visitors").remove(&name);
            c.times(&format!("Visitors, {}", l[1].to_lowercase()));
        }
        if let Some(l) = like(text, "SPRAYONATOR! You sprayed Plot - * with *!") {
            let (plot, clock) = (l[0].to_string(), c.seen.clock);
            c.room("sprayed").insert(plot, (clock + 1800.).into());
        }
    }
    fn rows(&mut self, c: &mut Ctx, out: &mut Vec<Row>) {
        let seen = c.seen;
        if seen.island() != "Garden" {
            return;
        }
        let hour = self.per_hour(c.now);
        if hour > 0. && c.on("crops") {
            row(out, self.crop.name, format!("{} in an hour", short(hour)));
            let best = c
                .prices
                .npc(self.crop.item)
                .max(c.worth(self.crop.item).unwrap_or(0.));
            row(out, "Coins", format!("{} in an hour", short(hour * best)));
        }
        if hour > 0. && c.on("weight") {
            row(
                out,
                "Farming weight",
                format!("{:.1} in an hour", hour / self.crop.weight),
            );
        }
        if c.on("milestones") {
            for line in seen.part("Crop Milestones") {
                row(out, "", line);
            }
        }
        if c.on("fortune") {
            for line in &seen.tab {
                if let Some((name, n)) = line.trim().split_once(" Fortune: ") {
                    row(out, &format!("{name} fortune"), n);
                }
            }
        }
        if c.on("angle") {
            let yaw = (seen.me.yaw + 180.).rem_euclid(360.) - 180.;
            row(out, "Yaw", format!("{yaw:.1}"));
            row(out, "Pitch", format!("{:.1}", seen.me.pitch));
        }
        if c.on("list") {
            let wanted = Self::wanted(c);
            let mut sum = 0.;
            for (id, n) in &wanted {
                let have = c.owned(id);
                sum += c.prices.cost(id).unwrap_or(0.) * *n as f64;
                let tint = if have >= *n { GOOD_ROW } else { None };
                tinted(out, tint, &c.name(id), format!("{} of {}", have.min(*n), n));
            }
            if sum > 0. {
                row(out, "All visitors", short(sum));
            }
        }
        if c.on("composter") {
            for line in seen.part("Composter") {
                if let Some((name, value)) = line.split_once(": ") {
                    row(out, name, value);
                }
            }
        }
        if c.on("spray") {
            let line = seen.line("Spray:");
            if !line.is_empty() {
                row(out, "Spray", line);
            }
            let clock = seen.clock;
            let all = c.room("sprayed");
            all.retain(|_, until| until.as_f64().is_some_and(|u| u > clock));
            for (plot, until) in &*all {
                row(
                    out,
                    &format!("Plot {plot}"),
                    span(until.as_f64().unwrap_or(0.) - clock),
                );
            }
        }
        if c.on("traps") {
            for name in ["Pest Traps", "Full Traps", "No Bait"] {
                let line = seen.line(&format!("{name}:"));
                if !line.is_empty() {
                    row(out, name, line);
                }
            }
        }
        if c.on("bracket") {
            for line in seen
                .part("Jacob's Contest")
                .filter(|l| l.contains("with") || l.contains("Collected"))
            {
                row(out, "", line);
            }
        }
        if c.on("greenhouse")
            && let Some(at) = c.kept()["stage"].as_f64()
        {
            row(out, "Greenhouse", span(at - seen.clock));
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
    use crate::{live::Text, tests::*};

    #[test]
    fn medals_are_worth_what_they_bring() {
        let mut t = Try::new(&["sky_garden"]);
        t.price(&[("SWORD", 100.), ("HAY", 10.)]);
        let hay = thing(
            "Sword x4",
            json!({}),
            &[
                "Nice.",
                "",
                "Cost",
                "2 Silver medals",
                "Hay x6",
                "20 Coins",
                "",
                "Click!",
            ],
        );
        t.menu("Anita", 54, &[(10, hay.clone())]);
        let lines = t.sky.tip(&hay, &crate::Nowhere);
        let lines: Vec<_> = lines.iter().map(|l| &*l.value).collect();
        assert_eq!(lines, ["320", "80"]);
    }
    #[test]
    fn visitors_make_a_shopping_list() {
        let mut t = Try::new(&["sky_garden"]);
        t.sky.seen().sky.island = Text::new("Garden");
        t.sky.seen().tab = [
            "Visitors: (1)",
            " Jerry",
            "",
            "Composter:",
            " Time Left: INACTIVE",
            "",
        ]
        .map(String::from)
        .to_vec();
        t.price(&[("SWORD", 100.)]);
        let offer = thing(
            "Accept Offer",
            json!({}),
            &[
                "Items Required:",
                " Sword x3",
                "",
                "Rewards:",
                " +30 Copper",
            ],
        );
        t.menu("Jerry", 54, &[(29, offer.clone())]);
        assert!(t.alerts().iter().any(|a| a.contains("composter")));
        let rows = t.rows("sky_garden");
        assert!(rows.contains(&"Sword: 0 of 3".to_string()), "{rows:?}");
        assert!(rows.contains(&"All visitors: 300".to_string()), "{rows:?}");
        let tip = t.sky.tip(&offer, &crate::Nowhere);
        assert_eq!(tip[1].value, "10");
        t.chat("OFFER ACCEPTED with Jerry (LEGENDARY)");
        t.sky.seen().menu = None;
        assert!(
            !t.tick()
                .rows("sky_garden")
                .iter()
                .any(|r| r.starts_with("Sword"))
        );
    }
    #[test]
    fn crops_are_counted_by_the_tool() {
        let mut t = Try::new(&["sky_garden"]);
        t.sky.seen().sky.island = Text::new("Garden");
        t.price(&[("WHEAT", 2.)]);
        for i in 0..40 {
            let hoe = thing(
                "Hoe",
                json!({"id": "HOE", "uuid": "a", "farmed_cultivating": 1000 + i * 10}),
                &[],
            );
            t.sky.seen().bag[0] = Some(std::sync::Arc::new(hoe));
            t.wait(1.);
        }
        let rows = t.rows("sky_garden");
        // Ten in a second make 36,000, a little more while the first second still counts.
        assert!(rows[0].starts_with("Wheat: 3"), "{rows:?}");
        assert!(rows[1].starts_with("Coins: 7"), "{rows:?}");
    }
}
