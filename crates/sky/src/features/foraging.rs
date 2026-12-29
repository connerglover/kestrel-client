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
}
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
        self.tree = None;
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
        let beacon = seen
            .part("Moonglade Beacon")
            .find_map(|l| l.strip_prefix("Cooldown: "))
            .unwrap_or("");
        if beacon == "AVAILABLE" && c.on("ready") && c.once("beacon", 900.) {
            c.alert("The Moonglade Beacon is ready", GOOD);
        }
    }
    fn hear(&mut self, c: &mut Ctx, event: &Event) {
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
        if !["Tune Frequency", "Upgrade Signal Strength"].contains(&&*menu.title) || !c.on("beacon")
        {
            return;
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
