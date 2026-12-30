//! Everything below the ground: powder, the Crystal Hollows, the Glacite Tunnels and their events.
use super::pre::*;

#[derive(Default)]
pub struct Mines {
    /// Powders since the player came here: when, and how much of each there was.
    powder: Option<(f64, [i32; 3])>,
    /// Where the player stood and how far the treasure was.
    heard: Vec<(Place, f64)>,
    chests: Vec<Cell>,
    puzzle: Option<Cell>,
    /// The block that is being broken, when that began, and whether it was said that it is done.
    breaks: Option<(Cell, f64, bool)>,
    worm: f64,
    next: usize,
    ability: bool,
    /// The percentage of a fossil's first part, and the chisels at the start.
    fossil: Option<String>,
    chisels: i32,
    /// Fossils that it can be, for this tick.
    kinds: Vec<&'static str>,
}
const ISLANDS: &[&str] = &[
    "Dwarven Mines",
    "Crystal Hollows",
    "Glacite Tunnels",
    "Mineshaft",
    "Glacite Mineshafts",
    "Deep Caverns",
    "Gold Mine",
];
/// What Fetchur says, and what he means.
const FETCHUR: &[(&str, &str)] = &[
    ("yellow and see through", "20 yellow stained glass"),
    ("circlular and sometimes moves", "A compass"),
    ("expensive minerals", "20 mithril"),
    ("useful during celebrations", "A firework rocket"),
    ("hot and gives energy", "A cheap, decent or black coffee"),
    ("tall and can be opened", "A wooden door"),
    ("brown and fluffy", "3 rabbit's feet"),
    ("explosive but more than usual", "Superboom TNT"),
    ("wearable and grows", "A pumpkin"),
    ("shiny and makes sparks", "Flint and steel"),
    (
        "red and white and you can mine them",
        "50 nether quartz ores",
    ),
    ("round and green, or purple", "16 ender pearls"),
    ("red and soft", "50 red wool"),
];
/// Parts of the Crystal Hollows: the name, from where to where, and the color.
const ZONES: &[(&str, [f32; 4], u32)] = &[
    ("Jungle", [0., 0., 0.5, 0.5], 0x6b3fa0),
    ("Mithril Deposits", [0.5, 0., 0.5, 0.5], 0x2f8f6a),
    ("Goblin Holdout", [0., 0.5, 0.5, 0.5], 0xb8742c),
    ("Precursor Remnants", [0.5, 0.5, 0.5, 0.5], 0x2f77b8),
];
/// Places there that have a name of their own, once the player stood in them.
const PLACES: &[&str] = &[
    "Jungle Temple",
    "Mines of Divan",
    "Goblin Queen's Den",
    "Lost Precursor City",
    "Khazad-dûm",
    "Fairy Grotto",
    "Dragon's Lair",
];
/// How hard a block is, as SkyBlock counts it.
fn hard(c: &Ctx, block: &Block) -> Option<f64> {
    let name = &*block.name;
    let glass = name
        .strip_suffix("_stained_glass")
        .or(name.strip_suffix("_stained_glass_pane"));
    let key = match glass {
        Some("red") => "RUBY",
        Some("orange") => "AMBER",
        Some("purple") => "AMETHYST",
        Some("lime") => "JADE",
        Some("light_blue") => "SAPPHIRE",
        Some("white") => "OPAL",
        Some("yellow") => "TOPAZ",
        Some("magenta") => "JASPER",
        Some("black") => "ONYX",
        Some("blue") => "AQUAMARINE",
        Some("brown") => "CITRINE",
        Some("green") => "PERIDOT",
        _ => match name {
            "gray_wool" | "cyan_terracotta" => "LOW_TIER_MITHRIL",
            "prismarine" | "dark_prismarine" | "prismarine_bricks" => "MID_TIER_MITHRIL",
            "light_blue_wool" => "HIGH_TIER_MITHRIL",
            "polished_diorite" => "TITANIUM",
            "coal_block" => "PURE_COAL",
            "iron_block" => "PURE_IRON",
            "gold_block" => "PURE_GOLD",
            "diamond_block" => "PURE_DIAMOND",
            "emerald_block" => "PURE_EMERALD",
            _ => return None,
        },
    };
    let all = c.facts.table("sh/Mining")["block_strengths"].as_object()?;
    // Gemstones have their kind before or after their name.
    all.iter()
        .find(|(k, _)| **k == *key || k.contains(key))?
        .1
        .as_f64()
}
impl Mines {
    /// Every place that is as far away from each spot as was said there.
    fn search(&mut self, c: &Ctx) {
        let Some((first, away)) = self.heard.first().copied() else {
            return;
        };
        if self.chests.is_empty() {
            let [x, y, z] = cell(first);
            let r = away.ceil() as i32 + 1;
            for cx in x - r..=x + r {
                for cz in z - r..=z + r {
                    for cy in (y - 12).max(60)..=(y + 12).min(90) {
                        if (far([cx, cy, cz].map(f64::from), first) - away).abs() < 0.25 {
                            self.chests.push([cx, cy, cz]);
                        }
                    }
                }
            }
        }
        let fits = |at: &Cell| {
            let at = at.map(f64::from);
            self.heard
                .iter()
                .all(|(from, away)| (far(at, *from) - away).abs() < 0.25)
        };
        self.chests.retain(fits);
        // A chest needs room above it.
        if self.chests.len() < 30 {
            self.chests
                .retain(|[x, y, z]| c.world.block([*x, *y, *z]).free());
        }
        if self.chests.is_empty() {
            self.heard.clear();
        }
    }
    fn routes(c: &mut Ctx) -> Vec<Cell> {
        let island = c.seen.island().to_string();
        let all = c.room("routes").get(&island).cloned();
        serde_json::from_value(all.unwrap_or_default()).unwrap_or_default()
    }
    fn route(c: &mut Ctx, all: &[Cell]) {
        let island = c.seen.island().to_string();
        c.room("routes").insert(island, json!(all));
    }
    fn hollows(&self, c: &mut Ctx) {
        let of = |at: Place| [(at[0] - 202.) / 621., (at[2] - 202.) / 621.].map(|n| n as f32);
        let deep = c.seen.me.at[1] < 64.;
        let mut all = Vec::new();
        for (_, at, color) in ZONES {
            all.push(Paint::Fill(
                *at,
                0xff00_0000 | if deep { 0xa8481c } else { *color },
            ));
        }
        all.push(Paint::Fill([0.42, 0.42, 0.16, 0.16], 0xffd9_9be8));
        let island = format!("found {}", c.seen.line("Server:"));
        for (name, at) in &*c.room(&island) {
            if let Ok(at) = serde_json::from_value::<Cell>(at.clone()) {
                let [x, y] = of(middle(at));
                all.push(Paint::Fill(
                    [x - 0.012, y - 0.012, 0.024, 0.024],
                    0xffff_ffff,
                ));
                all.push(Paint::Text([x, y + 0.04], 0.045, name.clone(), 0xffff_ffff));
            }
        }
        all.push(Paint::Face(
            c.seen.me.name.clone(),
            of(c.seen.me.at),
            0.08,
            c.seen.me.yaw,
        ));
        c.out.shown.paints.insert("sky_mines", all);
    }
}
/// What it costs to bring something in the heart of the mountain or the forest to its last level.
pub fn perk(c: &Ctx, t: &Thing, tree: &str, unit: &str, out: &mut Vec<Line>) {
    let level = t
        .lore
        .first()
        .and_then(|l| text::pair(l.trim().strip_prefix("Level ")?));
    let Some([have, most]) = level.map(|l| l.map(|n| n as i32)) else {
        return;
    };
    let perks = c.facts.table(&format!("neu/{tree}layout"))[tree]["perks"].as_object();
    let Some(perk) = perks.and_then(|p| p.values().find(|p| p["name"] == *t.name)) else {
        return;
    };
    let cost = |n: i32| crate::value::lisp(perk["cost"].as_str().unwrap_or(""), n.into());
    // The formulas know the level someone has, and the first one was paid in another way.
    let sum: f64 = (have.max(1)..most).filter_map(cost).sum();
    if sum > 0. {
        out.push(Line {
            label: "To the highest level".into(),
            value: format!("{} {unit}", long(sum)),
            color: PURPLE,
        });
    }
}
impl Feature for Mines {
    fn id(&self) -> &'static str {
        "sky_mines"
    }
    fn arrived(&mut self, _: &mut Ctx) {
        *self = Self::default();
    }
    fn tick(&mut self, c: &mut Ctx) {
        let seen = c.seen;
        self.kinds.clear();
        if c.hit("add") {
            let mut all = Self::routes(c);
            let [x, y, z] = cell(seen.me.at);
            all.push([x, y - 1, z]);
            Self::route(c, &all);
        }
        let route = Self::routes(c);
        if !route.is_empty() && c.on("route") {
            self.next %= route.len();
            if far(middle(route[self.next]), seen.me.at) < 3. {
                self.next = (self.next + 1) % route.len();
            }
            for ahead in 0..3.min(route.len()) {
                let i = (self.next + ahead) % route.len();
                let color = [GOOD, WARN, GRAY][ahead];
                c.cube(route[i], color, true);
                let [x, y, z] = middle(route[i]);
                c.label([x, y + 1., z], (i + 1).to_string(), color);
            }
        }
        if !ISLANDS.contains(&seen.island()) {
            return;
        }
        if self.powder.is_none() && seen.sky.powders.iter().any(|p| *p > 0) {
            self.powder = Some((c.now, seen.sky.powders));
        }
        if let Some(at) = self.puzzle
            && c.on("puzzler")
        {
            c.place(at, "Puzzler", GOOD);
        }
        if let Some(l) = like(&seen.bar, "*TREASURE: *m*")
            && let Some(away) = text::num(l[1])
            && c.on("detector")
        {
            let new = self.heard.last().is_none_or(|h| far(h.0, seen.me.at) > 1.);
            // While someone walks, the number is a little older than the place.
            if new
                && c.once(
                    &format!("{away} {:?}", seen.me.at.map(|n| (n * 10.) as i32)),
                    5.,
                )
                && self.heard.len() < 8
            {
                self.heard.push((seen.me.at, away));
                self.search(c);
            }
            if self.chests.len() <= 3 {
                for at in self.chests.clone() {
                    c.place(at, "Treasure", GOOD);
                }
            }
        }
        let area = seen.area();
        if let Some(name) = PLACES.iter().find(|p| area.starts_with(**p)) {
            let (key, at) = (
                format!("found {}", seen.line("Server:")),
                json!(cell(seen.me.at)),
            );
            c.room(&key).entry(*name).or_insert(at);
        }
        if seen.island() == "Crystal Hollows" && c.on("map") {
            self.hollows(c);
        }
        if c.on("corpses") {
            // The sign of the mineshaft stands behind the server's name.
            let all = c.facts.table("sh/FrozenCorpses")["locations"].as_object();
            let sign = all
                .into_iter()
                .flatten()
                .find(|(k, _)| seen.board.iter().any(|l| l.contains(k.as_str())));
            let left = seen
                .part("Frozen Corpses")
                .any(|l| l.contains("NOT LOOTED"));
            for at in sign
                .filter(|_| left)
                .and_then(|s| s.1.as_array())
                .into_iter()
                .flatten()
            {
                if let Some(at) = at.as_str().and_then(place) {
                    c.place(at, "Corpse", BLUE);
                }
            }
        }
        if c.on("goblins") {
            for b in &seen.beings {
                let known = ["Golden Goblin", "Diamond Goblin", "Scatha", "Worm"];
                if known.iter().any(|k| b.name.contains(k)) && b.kind == "armor_stand" {
                    if let Some(mob) = seen.under(b) {
                        c.around(mob, WARN);
                    }
                    if b.name.contains("Scatha") {
                        c.alert_every(30., "Scatha", PURPLE);
                    }
                }
            }
        }
        let ability = seen
            .part("Pickaxe Ability")
            .next()
            .unwrap_or("")
            .to_string();
        let ready = ability.ends_with("Available");
        if ready && !self.ability && !ability.is_empty() && c.on("ability") && c.now > 30. {
            c.alert(
                ability.split(':').next().unwrap_or("Ready").to_string(),
                GOOD,
            );
        }
        self.ability = ready || ability.is_empty();
        if let Some((at, from, false)) = self.breaks
            && c.on("timing")
        {
            let speed = text::num(seen.line("Mining Speed:")).unwrap_or(0.);
            let took = hard(c, &c.world.block(at)).filter(|_| speed > 0.);
            if let Some(hard) = took {
                // The server counts in ticks, and hears of everything half a round trip later.
                let ticks = (30. * hard / speed).round().max(4.);
                if c.now - from >= (ticks / 20. - seen.ping / 1000.).max(0.) {
                    self.breaks = Some((at, from, true));
                    c.alert_with("", WHITE, "block.note_block.hat");
                }
            }
        }
        if let Some((at, _, true)) = self.breaks
            && c.on("timing")
        {
            c.cube(at, GOOD, false);
        }
    }
    fn hear(&mut self, c: &mut Ctx, event: &Event) {
        match event {
            Event::Attack {
                block: Some(at), ..
            } => self.breaks = Some((*at, c.now, false)),
            Event::Changed { at, .. } if self.breaks.is_some_and(|b| b.0 == *at) => {
                self.breaks = None
            }
            Event::Gained(id, n) if ISLANDS.contains(&c.seen.island()) => c.count(id, *n),
            _ => {}
        }
    }
    fn chat(&mut self, c: &mut Ctx, text: &str) {
        if text.starts_with("[NPC] Fetchur:")
            && c.on("fetchur")
            && let Some((_, what)) = FETCHUR.iter().find(|f| text.contains(f.0))
        {
            c.alert(format!("Fetchur wants: {what}"), GOOD);
            c.kept()["fetchur"] = json!([(c.seen.clock / 86400.).floor(), what]);
        }
        if let Some(signs) = text
            .strip_prefix("[NPC] Puzzler: ")
            .filter(|t| t.contains(['▲', '▼', '◀', '▶']))
        {
            let mut at = [181, 195, 135];
            for sign in signs.chars() {
                match sign {
                    '▲' => at[2] += 1,
                    '▼' => at[2] -= 1,
                    '◀' => at[0] += 1,
                    '▶' => at[0] -= 1,
                    _ => {}
                }
            }
            self.puzzle = Some(at);
        }
        if text.starts_with("[NPC] Puzzler: Nice!") {
            self.puzzle = None;
        }
        if is(text, "You found * with your Metal Detector!") {
            self.heard.clear();
            self.chests.clear();
        }
        if text == "You hear the sound of something approaching..." && c.on("goblins") {
            self.worm = c.now + 30.;
            c.alert("A worm comes", WARN);
        }
        for (form, what, setting) in [
            ("A Diamond Goblin has spawned!", "Diamond Goblin", "goblins"),
            ("A Golden Goblin has spawned!", "Golden Goblin", "goblins"),
            (
                "WOW! You found a Glacite Mineshaft portal!",
                "Mineshaft",
                "shafts",
            ),
            (
                "EXCAVATOR! You found a Suspicious Scrap!",
                "Suspicious Scrap",
                "shafts",
            ),
        ] {
            if text == form {
                c.times(what);
                if c.on(setting) {
                    c.alert(what, PURPLE);
                }
            }
        }
        if let Some(l) = like(text, "PRISTINE! You found * Flawed * Gemstone x*!") {
            let id = format!("FLAWED_{}_GEM", l[1].to_uppercase());
            c.count(&id, text::num(l[2]).unwrap_or(1.) as i64);
        }
        if c.on("events")
            && let Some(l) = like(text, "* STARTED!")
            && [
                "2X POWDER",
                "BETTER TOGETHER",
                "GOBLIN RAID",
                "GONE WITH THE WIND",
                "GOURMAND",
                "RAFFLE",
            ]
            .iter()
            .any(|e| l[0].contains(e))
        {
            c.alert(text::title(&l[0].trim().to_lowercase()), BLUE);
        }
        if text.contains(" CORPSE LOOT!") {
            c.times("Corpses");
        }
    }
    fn menu(&mut self, c: &mut Ctx, menu: &Menu) {
        if menu.title != "Fossil Excavator" || !c.on("fossils") {
            return;
        }
        let named = |name: &str| -> BTreeSet<usize> {
            menu.all()
                .filter(|t| t.1.name == name)
                .map(|t| t.0)
                .collect()
        };
        let (dirt, parts) = (named("Dirt"), named("Fossil"));
        let left = menu
            .all()
            .find_map(|(_, t)| t.line("Chisel Charges Remaining: "));
        let left = left.and_then(text::num).map_or(0, |n| n as i32);
        if dirt.len() == 54 {
            self.chisels = left;
        }
        match parts.len() {
            0 => self.fossil = None,
            // With more than one, the percentage is of all of them.
            1 => {
                let of = |t: &Thing| t.line("Fossil Excavation Progress: ").map(Into::into);
                self.fossil = menu.all().find_map(|(_, t)| of(t)).or(self.fossil.take());
            }
            _ => {}
        }
        // Before the start and after the end there is nothing to dig.
        if dirt.is_empty() || left == 0 && !parts.is_empty() {
            return;
        }
        let site = super::fossils::Site {
            dirt: &dirt,
            parts: &parts,
            first: self.fossil.as_deref(),
            chisels: self.chisels.max(left),
        };
        if let Some((at, part, names)) = super::fossils::next(&site) {
            c.paint(MENU + at, GOOD);
            c.slot(MENU + at).text = format!("{:.0}%", part * 100.);
            self.kinds = names;
        }
    }
    fn tip(&mut self, c: &mut Ctx, t: &Thing, out: &mut Vec<Line>) {
        if c.on("tree")
            && c.seen
                .menu
                .as_ref()
                .is_some_and(|m| m.title == "Heart of the Mountain")
        {
            perk(c, t, "hotm", "powder", out);
        }
    }
    fn rows(&mut self, c: &mut Ctx, out: &mut Vec<Row>) {
        let seen = c.seen;
        if !self.kinds.is_empty() && self.kinds.len() < 4 {
            row(out, "Fossil", self.kinds.join(" or "));
        }
        if !ISLANDS.contains(&seen.island()) {
            return;
        }
        if let Some((from, was)) = self.powder.filter(|_| c.on("powder")) {
            let hours = (c.now - from) / 3600.;
            for (i, name) in ["Mithril", "Gemstone", "Glacite"].iter().enumerate() {
                let more = seen.sky.powders[i] - was[i];
                if more > 0 && hours > 0.01 {
                    row(
                        out,
                        &format!("{name} in an hour"),
                        short(f64::from(more) / hours),
                    );
                }
            }
        }
        if c.on("events") {
            for name in ["Mining Event:", "Event:"] {
                let line = seen.line(name);
                if !line.is_empty() {
                    row(out, "Event", line);
                    break;
                }
            }
            for (name, _) in &seen.bosses {
                if let Some(l) =
                    like(name, "*EVENT * for *").or(like(name, "*EVENT * RUNNING FOR *"))
                {
                    row(out, &text::title(&l[1].to_lowercase()), l[2]);
                }
            }
        }
        if c.on("ability") {
            for line in seen.part("Pickaxe Ability") {
                let (name, left) = line.split_once(": ").unwrap_or((line, ""));
                tinted(
                    out,
                    if left == "Available" { GOOD_ROW } else { None },
                    name,
                    left,
                );
            }
        }
        if c.on("corpses") {
            for line in seen.part("Frozen Corpses") {
                let (name, state) = line.split_once(": ").unwrap_or((line, ""));
                let open = state.starts_with("NOT");
                tinted(
                    out,
                    if open { None } else { GOOD_ROW },
                    name,
                    if open { "Closed" } else { "Open" },
                );
            }
        }
        if self.worm > c.now {
            row(out, "Next worm", format!("{:.0} s", self.worm - c.now));
        }
        let kept = c.kept()["fetchur"].clone();
        if c.on("fetchur")
            && kept[0].as_f64() == Some((seen.clock / 86400.).floor())
            && let Some(what) = kept[1].as_str()
        {
            row(out, "Fetchur", what);
        }
        if c.on("profit") {
            c.tally_rows(out);
        }
    }
    fn screen(&mut self, c: &mut Ctx, out: &mut Vec<Row>) {
        let route = Self::routes(c);
        field(
            out,
            "Places such as 1,64,3 with spaces between them",
            "Use as route",
        );
        if !route.is_empty() {
            let all: Vec<_> = route
                .iter()
                .map(|[x, y, z]| format!("{x},{y},{z}"))
                .collect();
            row(out, "Route", all.join(" "));
            button(out, "Copy the route");
            button(out, "Remove the last place");
            button(out, "Forget the route");
        }
        c.tally_screen(out);
    }
    fn press(&mut self, c: &mut Ctx, button: &str, typed: &str) {
        let mut route = Self::routes(c);
        match button {
            "Use as route" => route = typed.split_whitespace().filter_map(place).collect(),
            "Copy the route" => {
                let all: Vec<_> = route
                    .iter()
                    .map(|[x, y, z]| format!("{x},{y},{z}"))
                    .collect();
                c.copy(all.join(" "));
            }
            "Remove the last place" => {
                route.pop();
            }
            "Forget the route" => route.clear(),
            _ => {
                c.tally_press(button);
            }
        }
        Self::route(c, &route);
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::{live::Text, tests::Try};

    #[test]
    fn a_few_distances_find_the_treasure() {
        let mut t = Try::new(&["sky_mines"]);
        t.set("sky_mines", "detector", json!(true));
        t.set("sky_mines", "puzzler", json!(true));
        t.sky.seen().sky.island = Text::new("Crystal Hollows");
        let chest = [520, 67, 505];
        for at in [
            [500.3, 66., 500.7],
            [510.2, 66., 490.1],
            [530.6, 67., 499.9],
            [522.3, 70., 520.4],
        ] {
            let away = far(chest.map(f64::from), at);
            t.sky.seen().me.at = at;
            t.sky.seen().bar = format!("TREASURE: {away:.1}m");
            t.wait(1.);
        }
        assert!(t.labels().contains(&"Treasure".to_string()));
        t.chat("[NPC] Puzzler: ▲▲◀▼");
        t.tick();
        assert!(t.labels().contains(&"Puzzler".to_string()));
        t.chat("[NPC] Fetchur: theyre red and soft");
        assert_eq!(t.alerts(), ["Fetchur wants: 50 red wool"]);
    }
}
