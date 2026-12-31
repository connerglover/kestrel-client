//! What a player has reached. Sparrow's own server asks Hypixel, as that needs a key.
use super::pre::*;

pub struct Profiles {
    who: String,
    page: &'static str,
    /// Which of the player's profiles, by its name. Empty is the one they play.
    which: String,
    /// What everything in it is worth, as that takes a while to add up.
    worth: Option<(String, Vec<(String, f64)>)>,
}
impl Default for Profiles {
    fn default() -> Self {
        Self {
            who: String::new(),
            page: PAGES[0],
            which: String::new(),
            worth: None,
        }
    }
}
const PAGES: [&str; 6] = [
    "Overview",
    "Dungeons",
    "Worth",
    "Pets",
    "Collections",
    "Missing accessories",
];
const SKILLS: [&str; 12] = [
    "combat",
    "mining",
    "farming",
    "foraging",
    "fishing",
    "enchanting",
    "alchemy",
    "taming",
    "carpentry",
    "hunting",
    "runecrafting",
    "social",
];

/// The level that this much experience makes, with how far it is to the next. `steps` has what
/// each level takes.
fn level(steps: &Value, cap: usize, mut xp: f64) -> f64 {
    for (i, step) in steps.as_array().into_iter().flatten().take(cap).enumerate() {
        let step = step.as_f64().unwrap_or(f64::MAX);
        if xp < step {
            return i as f64 + xp / step;
        }
        xp -= step;
    }
    steps.as_array().map_or(0, |a| a.len().min(cap)) as f64
}
fn skill(c: &Ctx, name: &str, xp: f64) -> f64 {
    let all = c.facts.table("neu/leveling");
    let steps = match name {
        "runecrafting" => &all["runecrafting_xp"],
        "social" => &all["social"],
        _ => &all["leveling_xp"],
    };
    level(
        steps,
        all["leveling_caps"][name].as_u64().unwrap_or(50) as usize,
        xp,
    )
}
/// Slayers count from the start each time instead of adding up.
fn slayer(c: &Ctx, name: &str, xp: f64) -> usize {
    let steps = c.facts.table("neu/leveling")["slayer_xp"][name].as_array();
    steps.map_or(0, |s| {
        s.iter()
            .filter(|n| n.as_f64().is_some_and(|n| xp >= n))
            .count()
    })
}
fn things(all: &Value) -> impl Iterator<Item = Thing> {
    all.as_array()
        .into_iter()
        .flatten()
        .filter_map(|b| crate::prices::things(b.as_str()?))
        .flatten()
}
fn worth(c: &Ctx, one: &Value) -> Vec<(String, f64)> {
    let mut all: Vec<(String, f64)> = vec![(
        "Coins".into(),
        one["purse"].as_f64().unwrap_or(0.) + one["bank"].as_f64().unwrap_or(0.),
    )];
    for (name, bags) in one["items"].as_object().into_iter().flatten() {
        all.push((
            name.clone(),
            things(bags)
                .map(|t| crate::value::whole(&t, c.facts, c.prices))
                .sum(),
        ));
    }
    let sacks = { one["sacks"].as_object().into_iter().flatten() }
        .map(|(id, n)| c.worth(id).unwrap_or(0.) * n.as_f64().unwrap_or(0.))
        .sum();
    all.push(("Sacks".into(), sacks));
    let pets = { one["pets"].as_array().into_iter().flatten() }.filter_map(|p| {
        let rarity = crate::thing::RARITIES
            .iter()
            .position(|r| p["tier"] == **r)?;
        c.worth(&format!("{};{rarity}", p["type"].as_str()?))
    });
    all.push(("Pets".into(), pets.sum()));
    all.sort_by(|a, b| b.1.total_cmp(&a.1));
    all
}
/// Accessories that the player has in no form, the cheapest first.
fn missing(c: &Ctx, one: &Value) -> Vec<(String, Option<f64>)> {
    let table = c.facts.table("neu/misc");
    let none = json!({});
    let had: BTreeSet<String> = {
        one["items"]
            .as_object()
            .unwrap_or(none.as_object().expect("It is one."))
            .values()
    }
    .flat_map(things)
    .map(|t| t.id())
    .collect();
    let better = |id: &str| {
        table["talisman_upgrades"][id]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
    };
    let ignored = table["ignored_talisman"].as_array();
    let all = { c.facts.items.iter() }.filter(|(id, i)| {
        i.lore.last().is_some_and(|l| l.contains("ACCESSORY"))
            && !had.contains(*id)
            && !better(id).any(|b| had.contains(b))
            && !ignored.is_some_and(|a| a.iter().any(|n| n == *id))
    });
    let all: Vec<&String> = all.map(|a| a.0).collect();
    // Only the first of those that become each other.
    let later: BTreeSet<&str> = all.iter().flat_map(|id| better(id)).collect();
    let mut left: Vec<_> = { all.iter() }
        .filter(|id| !later.contains(id.as_str()))
        .map(|id| {
            (
                id.to_string(),
                c.prices
                    .cost(id)
                    .or_else(|| crate::value::made(id, c.facts, c.prices)),
            )
        })
        .collect();
    left.sort_by(|a, b| a.1.unwrap_or(f64::MAX).total_cmp(&b.1.unwrap_or(f64::MAX)));
    left
}
/// Senither's weight: for each skill, slayer and the Catacombs a curve, and what goes beyond the
/// last level counts less.
fn weight(c: &Ctx, one: &Value) -> f64 {
    const SKILLS: [(&str, f64, f64); 8] = [
        ("mining", 1.18207448, 259634.),
        ("foraging", 1.232826, 259634.),
        ("enchanting", 0.96976583, 882758.),
        ("farming", 1.217848139, 220689.),
        ("combat", 1.15797687265, 275862.),
        ("fishing", 1.406418, 88274.),
        ("alchemy", 1., 1103448.),
        ("taming", 1.14744, 441379.),
    ];
    const SLAYERS: [(&str, f64, f64); 4] = [
        ("zombie", 2208., 0.15),
        ("spider", 2118., 0.08),
        ("wolf", 1962., 0.015),
        ("enderman", 1430., 0.017),
    ];
    const LAST: f64 = 55_172_425.;
    const HIGHEST: f64 = 111_672_425.;
    const CATACOMBS: f64 = 569_809_640.;
    let mut sum = 0.;
    for (name, power, part) in SKILLS {
        let xp = one["skills"][name].as_f64().unwrap_or(0.);
        let cap = c.facts.table("neu/leveling")["leveling_caps"][name].as_u64();
        let most = if cap == Some(60) { HIGHEST } else { LAST };
        let n = skill(c, name, xp);
        sum += (n * 10.).powf(0.5 + power + n / 100.) / 1250.;
        sum += ((xp - most).max(0.) / part).powf(0.968);
    }
    for (name, part, less) in SLAYERS {
        let xp = one["slayers"][name].as_f64().unwrap_or(0.);
        sum += xp.min(1e6) / part;
        let (mut left, mut by) = ((xp - 1e6).max(0.), less);
        while left > 0. {
            let some = left.min(1e6);
            sum += (some / (part * (1.5 + by))).powf(0.942);
            (by, left) = (by + less, left - some);
        }
    }
    let steps = &c.facts.table("neu/leveling")["catacombs"];
    let dungeon = |xp: &Value, by: f64| {
        let xp = xp.as_f64().unwrap_or(0.);
        let base = level(steps, 50, xp).powf(4.5) * by;
        let more = (xp - CATACOMBS).max(0.) / (4. * CATACOMBS / (50f64.powf(4.5) * by));
        base + more.powf(0.968)
    };
    let classes = one["dungeons"]["classes"].as_object();
    sum += dungeon(&one["dungeons"]["normal"]["xp"], 0.0002149604615);
    sum + { classes.into_iter().flatten() }
        .map(|x| dungeon(x.1, 0.0000045254834))
        .sum::<f64>()
}
impl Profiles {
    fn look(&mut self, c: &mut Ctx, name: &str) {
        let good = (1..=16).contains(&name.len())
            && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
        if good {
            self.who = name.to_lowercase();
            self.which.clear();
            self.worth = None;
            c.net.person(&self.who, c.now);
        }
    }
    fn overview(&self, c: &Ctx, one: &Value, out: &mut Vec<Row>) {
        row(
            out,
            "SkyBlock level",
            format!("{:.0}", one["level"].as_f64().unwrap_or(0.).floor()),
        );
        row(out, "Purse", short(one["purse"].as_f64().unwrap_or(0.)));
        if let Some(n) = one["bank"].as_f64() {
            row(out, "Bank", short(n));
        }
        row(out, "Magical power", &one["power"]);
        row(out, "Weight", long(weight(c, one).round()));
        row(out, "Fairy souls", &one["souls"]);
        head(out, &["Skills", "Level"]);
        let (mut sum, mut count) = (0., 0.);
        for name in SKILLS {
            if let Some(xp) = one["skills"][name].as_f64() {
                let n = skill(c, name, xp);
                if !["runecrafting", "social"].contains(&name) {
                    (sum, count) = (sum + n.floor(), count + 1.);
                }
                cells(out, None, vec![text::title(name), format!("{n:.1}")]);
            }
        }
        if count > 0. {
            cells(
                out,
                GOOD_ROW,
                vec!["In the middle".into(), format!("{:.1}", sum / count)],
            );
        } else {
            nothing(out, "The player hides the skills.");
        }
        head(out, &["Slayers", "Level", "Experience"]);
        for (name, xp) in one["slayers"].as_object().into_iter().flatten() {
            let xp = xp.as_f64().unwrap_or(0.);
            cells(
                out,
                None,
                vec![text::title(name), slayer(c, name, xp).to_string(), long(xp)],
            );
        }
    }
    fn dungeons(c: &Ctx, one: &Value, out: &mut Vec<Row>) {
        let steps = &c.facts.table("neu/leveling")["catacombs"];
        let all = &one["dungeons"];
        let level = |xp: &Value| format!("{:.1}", level(steps, 50, xp.as_f64().unwrap_or(0.)));
        row(out, "Catacombs", level(&all["normal"]["xp"]));
        row(out, "Secrets", long(all["secrets"].as_f64().unwrap_or(0.)));
        let runs = |kind: &str| -> f64 {
            all[kind]["runs"]
                .as_object()
                .into_iter()
                .flatten()
                .filter(|r| r.0 != "total")
                .filter_map(|r| r.1.as_f64())
                .sum()
        };
        let sum = runs("normal") + runs("master");
        if sum > 0. {
            row(
                out,
                "Secrets in a run",
                format!("{:.1}", all["secrets"].as_f64().unwrap_or(0.) / sum),
            );
        }
        head(out, &["Class", "Level"]);
        for (name, xp) in all["classes"].as_object().into_iter().flatten() {
            cells(
                out,
                if all["class"] == **name {
                    GOOD_ROW
                } else {
                    None
                },
                vec![text::title(name), level(xp)],
            );
        }
        head(out, &["Floor", "Runs", "Fastest S+"]);
        for (kind, letter) in [("normal", 'F'), ("master", 'M')] {
            for floor in 0..=7 {
                let Some(n) = all[kind]["runs"][floor.to_string()]
                    .as_f64()
                    .filter(|n| *n > 0.)
                else {
                    continue;
                };
                let best = all[kind]["best"][floor.to_string()]
                    .as_f64()
                    .map_or(String::new(), |b| span(b / 1000.));
                let name = if floor == 0 {
                    "Entrance".into()
                } else {
                    format!("{letter}{floor}")
                };
                cells(out, None, vec![name, long(n), best]);
            }
        }
    }
}
impl Feature for Profiles {
    fn id(&self) -> &'static str {
        "sky_profiles"
    }
    fn tick(&mut self, c: &mut Ctx) {
        if !c.hit("see") {
            return;
        }
        // In the Party Finder a party is named after who leads it.
        let leads = |m: &Menu| {
            m.at(c.seen.over?)?
                .name
                .strip_suffix("'s Party")
                .map(String::from)
        };
        if let Some(name) = c.seen.menu.as_ref().and_then(leads) {
            self.look(c, &name);
            c.open();
            return;
        }
        // The player that is closest to where this one looks. Someone with another name just
        // isn't found.
        let (eye, ahead) = (c.seen.me.eye(), c.seen.me.ahead());
        let off = |b: &Being| {
            let to = b.middle();
            let away = far(eye, to).max(0.1);
            1. - (0..3)
                .map(|i| (to[i] - eye[i]) / away * ahead[i])
                .sum::<f64>()
        };
        let all = c
            .seen
            .beings
            .iter()
            .filter(|b| b.player() && b.name != c.seen.me.name);
        let one = all
            .filter(|b| off(b) < 0.02)
            .min_by(|a, b| off(a).total_cmp(&off(b)));
        let name = one.map_or(c.seen.me.name.clone(), |b| b.name.clone());
        self.look(c, &name);
        c.open();
    }
    fn screen(&mut self, c: &mut Ctx, out: &mut Vec<Row>) {
        if !crate::net::PEOPLE_KNOWN && !cfg!(test) {
            nothing(
                out,
                "This build of Sparrow can't look up players yet. It needs a server that isn't running so far.",
            );
            return;
        }
        field(out, "Name of a player", "Look");
        if self.who.is_empty() {
            nothing(
                out,
                "The name goes to Sparrow's own server, which asks Hypixel. Hypixel isn't affiliated with Sparrow.",
            );
            return;
        }
        let Some(answer) = c.prices.people.get(&self.who) else {
            nothing(out, "Looking.");
            return;
        };
        let Some(all) = answer["profiles"].as_array().filter(|a| !a.is_empty()) else {
            let text = if answer["error"] == "nobody" || answer["profiles"].is_array() {
                "Nobody with that name plays SkyBlock."
            } else {
                "It couldn't be reached. Try again in a minute."
            };
            nothing(out, text);
            return;
        };
        let one = all
            .iter()
            .find(|p| p["name"] == *self.which)
            .or(all.iter().find(|p| p["selected"] == true))
            .unwrap_or(&all[0]);
        let title = one["name"].as_str().unwrap_or("");
        for page in PAGES {
            tab(out, page, page == self.page);
        }
        row(out, answer["name"].as_str().unwrap_or(""), title);
        for other in all.iter().filter(|p| p["name"] != one["name"]) {
            button(
                out,
                &format!("Profile {}", other["name"].as_str().unwrap_or("")),
            );
        }
        match self.page {
            "Dungeons" => Self::dungeons(c, one, out),
            "Worth" => {
                if self.worth.as_ref().is_none_or(|w| w.0 != title) {
                    self.worth = Some((title.into(), worth(c, one)));
                }
                let all = self.worth.iter().flat_map(|w| &w.1);
                row(out, "Everything", short(all.clone().map(|w| w.1).sum()));
                for (name, n) in all {
                    row(out, name, short(*n));
                }
                if one["items"].as_object().is_none_or(|i| i.is_empty()) {
                    nothing(out, "The player hides the inventory.");
                }
            }
            "Pets" => {
                let mut pets: Vec<&Value> = one["pets"].as_array().into_iter().flatten().collect();
                pets.sort_by(|a, b| {
                    b["exp"]
                        .as_f64()
                        .unwrap_or(0.)
                        .total_cmp(&a["exp"].as_f64().unwrap_or(0.))
                });
                head(out, &["Pet", "Rarity", "Experience"]);
                for p in pets.iter().take(60) {
                    let word =
                        |name: &str| text::title(&p[name].as_str().unwrap_or("").to_lowercase());
                    cells(
                        out,
                        if p["active"] == true { GOOD_ROW } else { None },
                        vec![
                            word("type"),
                            word("tier"),
                            short(p["exp"].as_f64().unwrap_or(0.)),
                        ],
                    );
                }
            }
            "Collections" => {
                let mut all: Vec<(&String, f64)> = one["collections"]
                    .as_object()
                    .into_iter()
                    .flatten()
                    .map(|(id, n)| (id, n.as_f64().unwrap_or(0.)))
                    .collect();
                all.sort_by(|a, b| b.1.total_cmp(&a.1));
                head(out, &["Collection", "Collected"]);
                for (id, n) in all {
                    cells(out, None, vec![c.name(&id.replace(':', "-")), long(n)]);
                }
            }
            "Missing accessories" => {
                head(out, &["Accessory", "Costs"]);
                for (id, cost) in missing(c, one).iter().take(60) {
                    cells(
                        out,
                        None,
                        vec![c.name(id), cost.map_or(String::new(), short)],
                    );
                }
            }
            _ => self.overview(c, one, out),
        }
    }
    fn press(&mut self, c: &mut Ctx, button: &str, typed: &str) {
        if button == "Look" {
            self.look(c, typed.trim());
        } else if let Some(name) = button.strip_prefix("Profile ") {
            self.which = name.into();
        } else if let Some(page) = PAGES.iter().find(|p| **p == button) {
            self.page = page;
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::*;

    #[test]
    fn a_profile_becomes_levels_and_worth() {
        let mut t = Try::new(&["sky_profiles"]);
        t.table("neu/leveling", json!({"leveling_xp": [50, 100, 200], "leveling_caps": {"mining": 60}, "slayer_xp": {"zombie": [5, 15, 200]}, "catacombs": [50, 75]}));
        t.price(&[("HYPERION", 1e9)]);
        let one = json!({"name": "Apple", "selected": true, "purse": 5e6, "bank": null, "skills": {"mining": 200}, "slayers": {"zombie": 20},
            "items": {"Inventory": [crate::prices::tests::packed("HYPERION", 0), "no letters!"]}, "pets": [], "sacks": {}});
        t.sky
            .prices
            .people
            .insert("wren".into(), json!({"name": "Wren", "profiles": [one]}));
        t.sky.show("sky_profiles");
        t.sky.press("sky_profiles", "Look", "Wren");
        let rows = t.tick().screen("sky_profiles");
        assert!(
            rows.contains(&"Mining | 2.2".into()) && rows.contains(&"Zombie | 2 | 20".into()),
            "{rows:?}"
        );
        t.sky.press("sky_profiles", "Worth", "");
        let rows = t.tick().screen("sky_profiles");
        assert!(
            rows.contains(&"Inventory: 1.00B".into()) && rows.contains(&"Coins: 5.00M".into()),
            "{rows:?}"
        );
        t.sky.press("sky_profiles", "Look", "../key");
        assert!(
            t.tick()
                .screen("sky_profiles")
                .contains(&"Wren: Apple".into())
        );
    }
}
