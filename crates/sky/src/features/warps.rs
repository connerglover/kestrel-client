//! Finds places and people on every island, and shows the way there.
use super::pre::*;
use crate::facts::Island;

#[derive(Default)]
pub struct Warps {
    typed: String,
    /// What the buttons lead to: the island's own name and the place.
    found: Vec<(String, String, Cell)>,
    goal: Option<(String, String, Cell)>,
    way: Vec<Cell>,
    at: f64,
    /// The island on the map whose warps show.
    island: String,
}
/// Where islands lie on the map of all of them, about as SkyBlock's own menu has them. The first
/// name is the one in the collection.
const MAP: &[(&str, &str, [f32; 2])] = &[
    ("Hub", "Hub", [0.5, 0.52]),
    ("The Garden", "Garden", [0.3, 0.92]),
    ("The Farming Islands", "Farming Islands", [0.66, 0.72]),
    ("Backwater Bayou", "Backwater Bayou", [0.54, 0.92]),
    ("Lotus Atoll", "Lotus Atoll", [0.85, 0.92]),
    ("The Park", "The Park", [0.3, 0.52]),
    ("Moonglade Marsh", "Galatea", [0.1, 0.52]),
    ("Torrhus Canyon", "Torrhus Canyon", [0.17, 0.72]),
    ("Golemforge", "Gold Mine", [0.53, 0.37]),
    ("Deep Caverns", "Deep Caverns", [0.5, 0.22]),
    ("Dwarven Mines", "Dwarven Mines", [0.42, 0.08]),
    ("Crystal Hollows", "Crystal Hollows", [0.74, 0.08]),
    ("Spider's Den", "Spider's Den", [0.31, 0.37]),
    ("The End", "The End", [0.1, 0.37]),
    ("Crimson Isle", "Crimson Isle", [0.17, 0.22]),
    ("Dungeon Hub", "Dungeon Hub", [0.77, 0.37]),
    ("Jerry's Workshop", "Jerry's Workshop", [0.82, 0.22]),
    ("Rift", "Rift", [0.74, 0.52]),
];
/// The warp that is closest to a place, and how far it is from there.
pub fn warp(c: &Ctx, island: &str, to: Place) -> Option<(String, f64)> {
    let table = c.facts.table("neu/islands");
    let one = table["island_warps"].as_array()?.iter().filter_map(|w| {
        let name = table["area_names"][w["mode"].as_str()?].as_str()?;
        // One collection names some islands after their first warp.
        let name = match name {
            "Golemforge" => "GOLD_MINES".into(),
            "Moonglade Marsh" => "GALATEA".into(),
            other => c.facts.key(other)?,
        };
        let at = ["x", "y", "z"].map(|a| w[a].as_f64().unwrap_or(0.));
        (name == island).then(|| Some((w["warp"].as_str()?.to_string(), far(at, to))))?
    });
    // Not everyone has these.
    let off = ["rift", "stonks", "carnival", "elizabeth"];
    one.filter(|w| !off.contains(&&*w.0))
        .min_by(|a, b| a.1.total_cmp(&b.1))
}
fn title(island: &str) -> String {
    text::title(&island.to_lowercase())
}
impl Warps {
    fn map(&self, c: &mut Ctx, island: &Island) {
        // As many blocks as fit from the middle to an edge.
        let reach = c.num("reach").max(20.);
        let me = c.seen.me.at;
        let spot = |at: Cell| {
            let [x, _, z] = middle(at);
            let on = [(x - me[0]) / reach, (z - me[2]) / reach].map(|n| (n / 2. + 0.5) as f32);
            on.iter().all(|n| (0.01..0.99).contains(n)).then_some(on)
        };
        let mut all = vec![Paint::Fill([0., 0., 1., 1.], 0x9010_1420)];
        for at in island.steps() {
            // Other floors are dimmer.
            let near = (f64::from(at[1]) - me[1]).abs() < 12.;
            if let Some([x, y]) = spot(at) {
                all.push(Paint::Fill(
                    [x - 0.008, y - 0.008, 0.016, 0.016],
                    if near { 0xffa0_aac0 } else { 0x5060_6a80 },
                ));
            }
        }
        for at in &self.way {
            if let Some([x, y]) = spot(*at) {
                all.push(Paint::Fill(
                    [x - 0.01, y - 0.01, 0.02, 0.02],
                    0xff00_0000 | GOOD,
                ));
            }
        }
        let mut near = Vec::new();
        for s in &island.spots {
            let has = |tag: &str| s.tags.iter().any(|t| t == tag);
            let color = match () {
                _ if has("npc") && c.on("people") => WHITE,
                _ if (has("teleport_pad") || has("warp") || has("jump_pad")) && c.on("portals") => {
                    BLUE
                }
                _ => continue,
            };
            if let Some(on) = spot(s.at) {
                let name = if s.name.contains('_') {
                    title(&s.name)
                } else {
                    s.name.clone()
                };
                near.push((on, name, 0xff00_0000 | color));
            }
        }
        // The closest ones get their name, as long as it doesn't lie on another one.
        let off = |[x, y]: [f32; 2]| (x - 0.5).hypot(y - 0.5);
        near.sort_by(|a, b| off(a.0).total_cmp(&off(b.0)));
        const HIGH: f32 = 0.045;
        let mut taken = vec![[0.5, 0.5, 0.05]];
        for ([x, y], name, color) in near {
            all.push(Paint::Fill([x - 0.01, y - 0.01, 0.02, 0.02], color));
            // A letter is about this wide, with the space behind it.
            let half = name.chars().count() as f32 * HIGH * 0.36;
            let at = [x.clamp(half.min(0.5), 1. - half.min(0.5)), y - 0.035];
            let free =
                |t: &[f32; 3]| (t[0] - at[0]).abs() > t[2] + half || (t[1] - at[1]).abs() > HIGH;
            if at[1] > HIGH && taken.iter().all(free) {
                taken.push([at[0], at[1], half]);
                all.push(Paint::Text(at, HIGH, name, color));
            }
        }
        all.push(Paint::Face(
            c.seen.me.name.clone(),
            [0.5, 0.5],
            0.07,
            c.seen.me.yaw,
        ));
        c.draw(all);
    }
}
impl Feature for Warps {
    fn id(&self) -> &'static str {
        "sky_warps"
    }
    fn tick(&mut self, c: &mut Ctx) {
        if c.hit("open") {
            c.open();
        }
        let key = c.facts.key(c.seen.island()).unwrap_or_default();
        let facts = c.facts;
        let island = facts.island(c.seen.island());
        if let Some((there, name, to)) = self.goal.clone().filter(|g| g.0 == key) {
            let left = far(middle(to), c.seen.me.at);
            if left < 4. {
                (self.goal, self.way) = (None, Vec::new());
                c.say(format!("You are at {name}."));
            } else {
                if c.now - self.at > 1. {
                    self.at = c.now;
                    self.way = island
                        .map(|i| i.way(cell(c.seen.me.at), to))
                        .unwrap_or_default();
                }
                let line = { self.way.iter() }.map(|p| {
                    [
                        f64::from(p[0]) + 0.5,
                        f64::from(p[1]) + 0.3,
                        f64::from(p[2]) + 0.5,
                    ]
                });
                c.mark(Shape::Path(line.collect()), GOOD, false);
                c.place(to, &name, GOOD);
                if c.hit("warp")
                    && let Some((warp, _)) = warp(c, &there, middle(to))
                {
                    c.run(format!("/warp {warp}"));
                }
            }
        } else {
            self.way.clear();
        }
        if let Some(island) = island.filter(|_| c.on("map")) {
            self.map(c, island);
        }
    }
    fn screen(&mut self, c: &mut Ctx, out: &mut Vec<Row>) {
        field(out, "Place or person", "Find");
        if let Some((island, name, _)) = &self.goal {
            row(out, "On the way to", format!("{name}, {}", title(island)));
            button(out, "Stop");
        }
        if !self.typed.is_empty() {
            if self.found.is_empty() {
                nothing(out, "No place has that name.");
            }
            for (island, name, _) in &self.found {
                button(out, &format!("{name}, {}", title(island)));
            }
            return;
        }
        // The warps, by island.
        let table = c.facts.table("neu/islands");
        let mut by: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
        for w in table["island_warps"].as_array().into_iter().flatten() {
            if let (Some(warp), Some(mode)) = (w["warp"].as_str(), w["mode"].as_str()) {
                by.entry(table["area_names"][mode].as_str().unwrap_or(mode))
                    .or_default()
                    .push(warp);
            }
        }
        if by.is_empty() {
            nothing(out, "The list of places is still on its way.");
        }
        let here = c.seen.island();
        // Until one is chosen, it is the island that the player is on.
        let chosen = { MAP.iter() }
            .find(|m| self.island == m.1 || self.island.is_empty() && here.contains(m.1))
            .map(|m| m.0)
            .filter(|m| by.contains_key(m));
        for (key, name, at) in MAP.iter().filter(|m| by.contains_key(m.0)) {
            spot(out, name, *at, chosen == Some(*key));
        }
        // Those that the map doesn't know yet stay in the list.
        by.retain(|k, _| chosen == Some(*k) || !MAP.iter().any(|m| m.0 == *k));
        for (island, warps) in by {
            let island = MAP.iter().find(|m| m.0 == island).map_or(island, |m| m.1);
            head(out, &[island]);
            for warp in warps {
                button(out, &format!("Warp {warp}"));
            }
        }
    }
    fn press(&mut self, c: &mut Ctx, button: &str, typed: &str) {
        if let Some(name) = button.strip_prefix("Warp ") {
            c.run(format!("/warp {name}"));
        } else if MAP.iter().any(|m| m.1 == button) {
            self.island = button.into();
        } else if button == "Stop" {
            self.goal = None;
        } else if button == "Find" {
            self.typed = typed.trim().to_lowercase();
            self.found.clear();
            let mut seen = BTreeSet::new();
            for (key, island) in c.facts.islands() {
                for s in &island.spots {
                    let name = s.name.to_lowercase();
                    let good = !self.typed.is_empty()
                        && name.contains(&self.typed)
                        && !s.name.starts_with('/')
                        && s.name != "no_area";
                    if good
                        && !s.tags.iter().any(|t| t == "dev")
                        && seen.insert((key.clone(), name))
                    {
                        self.found.push((key.clone(), s.name.clone(), s.at));
                    }
                }
            }
            self.found
                .sort_by_key(|f| (!f.1.to_lowercase().starts_with(&self.typed), f.1.len()));
            self.found.truncate(30);
        } else if let Some(one) = self
            .found
            .iter()
            .find(|f| button == format!("{}, {}", f.1, title(&f.0)))
        {
            self.goal = Some(one.clone());
            self.at = 0.;
            let here = c.facts.key(c.seen.island()) == Some(one.0.clone());
            let to = middle(one.2);
            if let Some((name, _)) =
                warp(c, &one.0, to).filter(|w| !here || w.1 + 60. < far(c.seen.me.at, to))
            {
                c.run(format!("/warp {name}"));
            }
        }
    }
}
