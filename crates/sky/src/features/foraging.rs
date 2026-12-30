//! Trees, the Moonglade Beacon, and hunting for shards.
use super::pre::*;

#[derive(Default)]
pub struct Foraging {
    /// Which tree, and how far it is cut.
    tree: Option<(String, f64)>,
    sweep: String,
    reel: bool,
    /// How the beacon's own line and the player's move: the slot, since when, and how long a step
    /// took.
    steps: [(usize, f64, f64); 2],
    /// How high the beacon's sounds were, and when they came.
    heard: Vec<(&'static str, f64)>,
    /// What the two shards of a fusion are worth, and what comes out, for this tick.
    fusion: Option<(f64, f64)>,
    /// Buttons of the Desert Temple in the order in which they should be pressed.
    order: Vec<Cell>,
}
/// How the beacon names its sounds, and how high each is.
const PITCHES: &[(&str, f32)] = &[("Low", 0.095), ("Normal", 0.794), ("High", 1.492)];
/// The temple has a floor of colored glass, and a button for each color. This is the middle of
/// the floor.
const FLOOR: Cell = [-612, 42, 227];
const BUTTONS: &[(&str, [i32; 2])] = &[
    ("brown", [-611, 49]),
    ("red", [-612, 49]),
    ("orange", [-613, 49]),
    ("yellow", [-614, 48]),
    ("lime", [-614, 47]),
    ("green", [-614, 46]),
    ("cyan", [-613, 45]),
    ("light_blue", [-612, 45]),
    ("blue", [-611, 45]),
    ("purple", [-610, 46]),
    ("magenta", [-610, 47]),
    ("pink", [-610, 48]),
];
/// The wheel of glass between the buttons, which is gone once the door is open.
const WHEEL: Cell = [-612, 47, 233];
/// Which statue goes where: the bird, the snake, the frog and the fly.
const STATUES: &[(&str, Cell, Cell)] = &[
    ("Bird", [-618, 46, 248], [-616, 46, 248]),
    ("Snake", [-607, 46, 249], [-607, 46, 247]),
    ("Frog", [-606, 46, 240], [-608, 46, 240]),
    ("Fly", [-617, 46, 241], [-617, 46, 239]),
];
/// The buttons from the color with the fewest blocks in the floor to the one with the most.
fn order(world: &dyn World) -> Vec<Cell> {
    let color = |at: Cell| {
        let name = world.block(at).name;
        name.strip_suffix("_stained_glass").map(String::from)
    };
    let mut count: BTreeMap<String, usize> = BTreeMap::new();
    let (mut seen, mut left) = (BTreeSet::from([FLOOR]), vec![FLOOR]);
    while let Some(at @ [x, y, z]) = left.pop() {
        // The middle itself can be something else.
        let Some(color) = color(at).or((at == FLOOR).then(String::new)) else {
            continue;
        };
        *count.entry(color).or_default() += 1;
        for next in [[x + 1, y, z], [x - 1, y, z], [x, y, z + 1], [x, y, z - 1]] {
            if seen.len() < 4000 && seen.insert(next) {
                left.push(next);
            }
        }
    }
    let mut all: Vec<_> = { BUTTONS.iter() }
        .filter_map(|(name, [x, y])| Some((*count.get(*name)?, [*x, *y, 232])))
        .collect();
    all.sort_unstable();
    all.into_iter().map(|a| a.1).collect()
}
const BEACON: [&str; 2] = ["Tune Frequency", "Upgrade Signal Strength"];
/// Colors in the order in which the beacon's button goes through them.
fn pane(t: &Thing) -> Option<&str> {
    let color = t.kind.strip_suffix("_stained_glass_pane")?;
    (!["gray", "black", "light_gray"].contains(&color)).then_some(color)
}
impl Feature for Foraging {
    fn id(&self) -> &'static str {
        "sky_foraging"
    }
    fn tick(&mut self, c: &mut Ctx) {
        let seen = c.seen;
        (self.tree, self.fusion) = (None, None);
        let mut reel = false;
        for b in seen
            .beings
            .iter()
            .filter(|b| b.kind == "armor_stand" || b.kind == "text_display")
        {
            if let Some(l) = like(&b.name, "* TREE *%")
                && let Some(n) = text::num(l[1])
                && far(b.at, seen.me.at) < 25.
            {
                self.tree = Some((text::title(&l[0].to_lowercase()), n));
            }
            if b.name.trim() == "REEL" && far(b.at, seen.me.at) < 30. {
                reel = true;
                if c.on("lasso") {
                    c.label([b.at[0], b.at[1] + 0.6, b.at[2]], "Reel in", GOOD);
                }
            }
        }
        if reel && !self.reel && c.on("lasso") {
            c.alert("Reel in", GOOD);
        }
        self.reel = reel;
        let words = c.word("names").to_lowercase();
        for word in words.split(',').map(str::trim).filter(|w| w.len() > 2) {
            for b in seen
                .beings
                .iter()
                .filter(|b| b.name.to_lowercase().contains(word) && !b.player())
            {
                match seen.under(b) {
                    Some(mob) => c.around(mob, GOOD),
                    None => c.around(b, GOOD),
                }
            }
        }
        if ["Desert Temple", "Torrhus Springs"].contains(&seen.area())
            && c.on("temple")
            && far(middle(FLOOR), seen.me.at) < 60.
        {
            if c.once("order", 2.) {
                self.order = order(c.world);
            }
            let wheel = c.world.block(WHEEL);
            if !wheel.none() {
                for (i, at) in self.order.iter().enumerate() {
                    let [x, y, z] = middle(*at);
                    c.label([x, y, z + 0.3], (i + 1).to_string(), GOOD);
                }
            }
            for (name, from, to) in STATUES {
                c.mark(Shape::Path(vec![middle(*from), middle(*to)]), BLUE, false);
                c.cube(*to, BLUE, false);
                c.label(middle(*from), *name, BLUE);
            }
        }
        let beacon = seen
            .part("Moonglade Beacon")
            .find_map(|l| l.strip_prefix("Cooldown: "))
            .unwrap_or("");
        if beacon == "AVAILABLE" && c.on("ready") && c.once("beacon", 900.) {
            c.alert("The Moonglade Beacon is ready", GOOD);
        }
    }
    fn hear(&mut self, c: &mut Ctx, event: &Event) {
        if let Event::Sound { name, pitch, .. } = event
            && name == "block.note_block.bass"
            && c.seen
                .menu
                .as_ref()
                .is_some_and(|m| BEACON.contains(&&*m.title))
            && let Some(one) = PITCHES.iter().find(|p| (p.1 - pitch).abs() < 0.01)
        {
            self.heard.push((one.0, c.now));
        }
        if let Event::Gained(id, n) = event {
            let foraging =
                ["Galatea", "The Park", "Torrhus Canyon", "Safari"].contains(&c.seen.island());
            if foraging
                && (id.starts_with("ATTRIBUTE_SHARD")
                    || id.contains("LOG")
                    || c.once(&format!("tree {id}"), 0.) && c.worth(id).is_some())
            {
                c.count(id, *n);
            }
        }
    }
    fn chat(&mut self, c: &mut Ctx, text: &str) {
        if let Some(l) = like(text, "Sweep Details: * Sweep*") {
            self.sweep = l[0].into();
        }
        if text == "TREE GIFT" {
            c.times("Trees");
        }
        if let Some(l) = like(text, "A * fell from the Tree!")
            && c.on("phantoms")
        {
            c.times(l[0]);
            c.alert(l[0], PURPLE);
        }
        if let Some(l) = like(text, "*You caught * Shard*!")
            .or(like(text, "CHARM You charmed a * and captured *Shard*!"))
        {
            c.times(&format!(
                "{} shards",
                l[1].trim_start_matches("a ").trim_start_matches("an ")
            ));
        }
    }
    fn menu(&mut self, c: &mut Ctx, menu: &Menu) {
        if c.on("shards")
            && ["Fusion Box", "Shard Fusion", "Confirm Fusion"].contains(&&*menu.title)
        {
            // Two shards make the one below them.
            let cost = |slot: usize| {
                let t = menu.at(slot)?;
                Some(c.worth(&t.id())? * text::num(t.line("Required to fuse: ")?)?)
            };
            if let (Some(a), Some(b), Some(out)) = (cost(12), cost(14), menu.at(31))
                && let Some(one) = c.worth(&out.id())
            {
                self.fusion = Some((a + b, one * f64::from(out.count.max(1))));
            }
        }
        if !BEACON.contains(&&*menu.title) || !c.on("beacon") {
            return;
        }
        self.heard.retain(|h| c.now - h.1 < 6.);
        if let Some((i, own)) =
            { menu.all() }.find_map(|(i, t)| Some((i, t.line("Current pitch: ")?)))
        {
            // The player's own line sounds too, so the other one is the beacon's.
            let goal = self.heard.iter().rev().find(|h| h.0 != own);
            if !self.heard.is_empty() {
                c.paint(MENU + i, if goal.is_none() { GOOD } else { WARN });
            }
            if let Some((goal, _)) = goal {
                c.slot(MENU + i).text = (*goal).into();
            }
        }
        // Both lines have one colored pane that wanders: the beacon's above, the player's below.
        let mut found = [(9..18), (27..36)].map(|r| {
            r.into_iter()
                .find_map(|i| Some((i, pane(menu.at(i)?)?.to_string())))
        });
        for (step, now) in self.steps.iter_mut().zip(&found) {
            if let Some((slot, _)) = now
                && *slot != step.0
            {
                *step = (*slot, c.now, if step.1 > 0. { c.now - step.1 } else { 0. });
            }
        }
        let [Some(goal), own] = &mut found else {
            return;
        };
        let mine = { menu.all() }
            .find_map(|(_, t)| {
                t.line("Current color: ")
                    .map(|l| l.to_lowercase().replace(' ', "_"))
            })
            .or(own.take().map(|o| o.1));
        for (i, t) in menu.all() {
            if let Some(now) = t.line("Current color: ") {
                let right = mine.as_deref() == Some(&*goal.1);
                c.paint(MENU + i, if right { GOOD } else { WARN });
                if !right {
                    c.slot(MENU + i).text = text::title(&goal.1).chars().take(4).collect();
                }
                let _ = now;
            }
            if t.line("Current speed: ").is_some() && self.steps.iter().all(|s| s.2 > 0.) {
                let [want, have] = self.steps.map(|s| s.2);
                let right = (want - have).abs() < 0.08;
                c.paint(MENU + i, if right { GOOD } else { WARN });
                if !right {
                    c.slot(MENU + i).text = if want < have { "+" } else { "-" }.into();
                }
            }
        }
    }
    fn tip(&mut self, c: &mut Ctx, t: &Thing, out: &mut Vec<Line>) {
        if c.on("tree")
            && c.seen
                .menu
                .as_ref()
                .is_some_and(|m| m.title == "Heart of the Forest")
        {
            super::mines::perk(c, t, "hotf", "whispers", out);
        }
        // How many shards of a kind it takes to the last level.
        let id = t.id();
        if !c.on("shards") || !id.starts_with("ATTRIBUTE_SHARD") {
            return;
        }
        let table = c.facts.table("neu/attribute_shards");
        let one = { table["attributes"].as_array().into_iter().flatten() }
            .find(|a| a["internalName"] == *id);
        let Some(steps) =
            one.and_then(|a| table["attribute_levelling"][a["rarity"].as_str()?].as_array())
        else {
            return;
        };
        let all: f64 = steps.iter().filter_map(Value::as_f64).sum();
        let left = { t.lore.iter() }
            .find_map(|l| text::num(like(l.trim(), "Syphon * more to level up!")?[0]));
        let mut line = |label: &str, value: String| {
            out.push(Line {
                label: label.into(),
                value,
                color: PURPLE,
            })
        };
        line("For all ten levels", long(all));
        if let Some(price) = c.worth(&id) {
            line("That costs", short(all * price));
            if let Some(left) = left {
                line("To the next level", short(left * price));
            }
        }
    }
    fn rows(&mut self, c: &mut Ctx, out: &mut Vec<Row>) {
        if let Some((name, n)) = self.tree.as_ref().filter(|_| c.on("progress")) {
            row(out, &format!("{name} tree"), format!("{n:.0}%"));
        }
        if let Some((cost, worth)) = self.fusion {
            row(out, "Shards for it", short(cost));
            let tint = if worth < cost { BAD_ROW } else { GOOD_ROW };
            tinted(out, tint, "What you get", short(worth));
        }
        let island = c.seen.island();
        if !["Galatea", "The Park", "Torrhus Canyon", "Safari"].contains(&island) {
            return;
        }
        if !self.sweep.is_empty() && c.on("sweep") {
            row(out, "Sweep", &self.sweep);
        }
        if c.on("contest") {
            for line in c
                .seen
                .part("Starlyn Contest")
                .chain(c.seen.part("Agatha's Contest"))
                .take(4)
            {
                row(out, "", line);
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
    use crate::tests::{Blocks, Try, block, thing};

    #[test]
    fn the_rarest_color_comes_first() {
        let mut world = Blocks(BTreeMap::new());
        for (x, color) in [
            (0, "white"),
            (1, "red"),
            (2, "blue"),
            (3, "blue"),
            (4, "stone"),
        ] {
            let [cx, y, z] = FLOOR;
            world
                .0
                .insert([cx + x, y, z], block(&format!("{color}_stained_glass")));
        }
        assert_eq!(order(&world), [[-612, 49, 232], [-611, 45, 232]]);
    }
    #[test]
    fn the_beacon_says_which_pitch_is_wrong() {
        let mut t = Try::new(&["sky_foraging"]);
        t.set("sky_foraging", "beacon", true.into());
        let glass = |color: &str| Thing {
            kind: format!("{color}_stained_glass_pane"),
            ..Thing::default()
        };
        let pitch = |now: &str| thing("Pitch", Value::Null, &[&format!("Current pitch: {now}")]);
        let all = |now: &str| [(11, glass("red")), (29, glass("red")), (50, pitch(now))];
        t.menu("Tune Frequency", 54, &all("Low"));
        for pitch in [0.0952381, 1.4920635] {
            t.hear(Event::Sound {
                name: "block.note_block.bass".into(),
                at: [0.; 3],
                loud: 1.,
                pitch,
            });
        }
        t.tick();
        let slot = |t: &mut Try| {
            let one = t.sky.shown().slots.iter().find(|s| s.at == MENU + 50);
            one.map(|s| (s.text.clone(), s.back & 0xff_ffff)).unwrap()
        };
        assert_eq!(slot(&mut t), ("High".into(), WARN));
        t.wait(7.);
        t.hear(Event::Sound {
            name: "block.note_block.bass".into(),
            at: [0.; 3],
            loud: 1.,
            pitch: 1.4920635,
        });
        t.menu("Tune Frequency", 54, &all("High"));
        assert_eq!(slot(&mut t), (String::new(), GOOD));
    }
    #[test]
    fn a_fusion_says_what_it_brings() {
        let mut t = Try::new(&["sky_foraging"]);
        t.price(&[
            ("ATTRIBUTE_SHARD_A;1", 10.),
            ("ATTRIBUTE_SHARD_B;1", 20.),
            ("ATTRIBUTE_SHARD_C;1", 90.),
        ]);
        let shard = |name: &str, lore: &[&str]| {
            thing(
                name,
                json!({"id": "ATTRIBUTE_SHARD", "attributes": {name: 1}}),
                lore,
            )
        };
        let mut new = shard("c", &[]);
        new.count = 2;
        let need = ["Required to fuse: 5"];
        t.menu(
            "Fusion Box",
            54,
            &[(12, shard("a", &need)), (14, shard("b", &need)), (31, new)],
        );
        assert_eq!(
            t.rows("sky_foraging"),
            ["Shards for it: 150", "What you get: 180"]
        );
    }
}
