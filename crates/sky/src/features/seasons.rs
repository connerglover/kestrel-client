//! What only happens at some times of the year.
use super::pre::*;

#[derive(Default)]
pub struct Seasons {
    chests: BTreeMap<Cell, f64>,
    sweets: f64,
}
impl Feature for Seasons {
    fn id(&self) -> &'static str {
        "sky_seasons"
    }
    fn arrived(&mut self, _: &mut Ctx) {
        self.chests.clear();
    }
    fn tick(&mut self, c: &mut Ctx) {
        let seen = c.seen;
        self.chests
            .retain(|at, since| c.now - *since < 60. && !c.world.block(*at).none());
        for at in self.chests.keys().copied().collect::<Vec<_>>() {
            c.place(at, "Sweets", WARN);
        }
        if seen.island().contains("Jerry's Workshop") && c.on("jerry") {
            for b in &seen.beings {
                // Treasures sit inside of ice, and gifts lie on the snow.
                let treasure = b.kind == "armor_stand"
                    && b.gear.iter().any(|t| !t.name.is_empty())
                    && c.world
                        .block(cell([b.at[0], b.at[1] + 1.5, b.at[2]]))
                        .is("ice");
                let gift = b.kind == "armor_stand" && b.name.contains("CLICK TO OPEN");
                if treasure || gift {
                    c.cube(
                        cell([b.at[0], b.at[1] + if treasure { 1.5 } else { 0.5 }, b.at[2]]),
                        if gift { GOOD } else { BLUE },
                        false,
                    );
                }
            }
        }
        if c.on("cake")
            && seen.board.iter().any(|l| l.contains("New Year Event!"))
            && c.once("cake", 1200.)
        {
            c.alert("Get your New Year Cake", GOOD);
        }
    }
    fn hear(&mut self, c: &mut Ctx, event: &Event) {
        if let Event::Changed { at, to, .. } = event
            && to.is("chest")
            && c.now - self.sweets < 2.
            && far(middle(*at), c.seen.me.at) < 20.
        {
            self.chests.insert(*at, c.now);
        }
    }
    fn chat(&mut self, c: &mut Ctx, text: &str) {
        if is(text, "SPOOKY! A Trick or Treat Chest has appeared!")
            || is(text, "PARTY! A Party Chest has appeared!")
        {
            self.sweets = c.now;
            if c.on("spooky") {
                c.alert("A chest with sweets", WARN);
            }
        } else if text == "FEAR. A Primal Fear has been summoned!" && c.on("spooky") {
            c.alert("Primal Fear", BAD);
        } else if is(text, "WOAH! * summoned * from the depths!") && c.on("jerry") {
            c.alert("Reindrake", BLUE);
        } else if text.starts_with("SHINY! The orb is charged!") && c.on("years") {
            c.alert("The orb is charged", WARN);
        } else if text.contains("BOUNCE BONANZA") && c.on("years") {
            c.alert("Keep the ball in the air", BLUE);
        } else if let Some(l) = like(text, "BINGO GOAL COMPLETE! *") {
            c.room("bingo").remove(l[0]);
        } else if let Some(l) = like(text, "+1 Unique Gift given! To *!") {
            let name = l[0].split_whitespace().last().unwrap_or("").to_string();
            c.room("given").insert(name, true.into());
        }
    }
    fn menu(&mut self, c: &mut Ctx, menu: &Menu) {
        match &*menu.title {
            "Bingo Card" => {
                let mut goals = serde_json::Map::new();
                for (i, t) in menu.all() {
                    if t.has("GOAL REACHED") {
                        c.paint(MENU + i, GOOD);
                    } else if t.has("Personal Goal") || t.has("Community Goal") {
                        let what = t
                            .lore
                            .iter()
                            .skip(1)
                            .map(|l| l.trim())
                            .find(|l| !l.is_empty())
                            .unwrap_or("");
                        if t.has("Personal Goal") {
                            goals.insert(t.name.clone(), what.into());
                        }
                    }
                }
                *c.room("bingo") = goals;
            }
            "Raffle Tasks" if c.on("years") => {
                for (i, _) in menu.all().filter(|(_, t)| t.has("INCOMPLETE")) {
                    c.paint(MENU + i, BAD);
                }
            }
            _ => {}
        }
    }
    fn rows(&mut self, c: &mut Ctx, out: &mut Vec<Row>) {
        // Only on a profile for bingo.
        if c.on("bingo")
            && c.seen
                .board
                .iter()
                .chain(&c.seen.tab)
                .any(|l| l.contains('Ⓑ'))
        {
            for (name, what) in c.room("bingo").iter().take(12) {
                row(out, name, what.as_str().unwrap_or(""));
            }
        }
        if c.seen.island().contains("Jerry's Workshop") && c.on("jerry") {
            let closing = c.seen.line("Island closes in:");
            if !closing.is_empty() {
                row(out, "Closes in", closing);
            }
            let given = c.room("given").len();
            if given > 0 {
                row(out, "Players you gave gifts", given);
            }
        }
    }
}
