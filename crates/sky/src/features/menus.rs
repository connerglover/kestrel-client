//! Shorter ways to SkyBlock's own menus.
use super::pre::*;

#[derive(Default)]
pub struct Menus;

/// The setting with the key, what the button says, and what it asks the server for.
const WAYS: &[(&str, &str, &str)] = &[
    ("pets", "Pets", "/pets"),
    ("wardrobe", "Wardrobe", "/wardrobe"),
    ("loadouts", "Loadouts", "/loadouts"),
    ("equipment", "Equipment", "/equipment"),
    ("storage", "Storage", "/storage"),
    ("sacks", "Sacks", "/sacks"),
    ("accessories", "Accessories", "/accessories"),
    ("bazaar", "Bazaar", "/bz"),
    ("auctions", "Auction house", "/ah"),
    ("craft", "Crafting table", "/craft"),
    ("trades", "Trades", "/trades"),
    ("warps", "Fast travel", "/warp"),
    ("hub", "To the hub", "/hub"),
    ("home", "To your island", "/is"),
    ("garden", "To your garden", "/warp garden"),
];
/// The most that fit into the round menu.
const ROUND: usize = 12;
impl Feature for Menus {
    fn id(&self) -> &'static str {
        "sky_menus"
    }
    fn tick(&mut self, c: &mut Ctx) {
        for (key, _, command) in WAYS {
            if c.hit(key) {
                c.run(*command);
            }
        }
        if c.hit("open") {
            c.open();
        }
        c.out.shown.still = c.on("still");
        c.out.shown.clone = c.on("clone");
    }
    fn menu(&mut self, c: &mut Ctx, menu: &Menu) {
        // What someone wears on the left side isn't in the player's own things.
        if menu.title == "Your Equipment and Stats" {
            let worn: Vec<Value> = { [10, 19, 28, 37].iter().filter_map(|i| menu.at(*i)) }
                .filter(|t| !t.plain_id().is_empty())
                .map(|t| t.name.clone().into())
                .collect();
            c.kept()["worn"] = worn.into();
        }
        if let Some(l) = like(&menu.title, "(*/*) Armor Sets") {
            c.out.shown.dress = c.on("dress");
            let page = l[0].parse::<usize>().unwrap_or(1).max(1);
            for column in 0..9 {
                let set: Vec<Value> = (0..4)
                    .filter_map(|r| menu.at(r * 9 + column))
                    .filter(|t| !t.plain_id().is_empty())
                    .map(|t| t.name.clone().into())
                    .collect();
                let key = format!("{:02}", (page - 1) * 9 + column + 1);
                if set.is_empty() {
                    c.room("sets").remove(&key);
                } else {
                    c.room("sets").insert(key, set.into());
                }
            }
        }
    }
    fn rows(&mut self, c: &mut Ctx, out: &mut Vec<Row>) {
        if c.on("worn") {
            for name in c.kept()["worn"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
            {
                row(out, "", name);
            }
        }
    }
    fn screen(&mut self, c: &mut Ctx, out: &mut Vec<Row>) {
        // Those that the player wants most stand in a circle, the first one at the top.
        let round = c.word("round").to_string();
        let round: Vec<&str> = { round.split([',', ';']) }
            .map(str::trim)
            .filter(|r| r.starts_with('/') || WAYS.iter().any(|w| w.1.eq_ignore_ascii_case(r)))
            .take(ROUND)
            .collect();
        for (i, name) in round.iter().enumerate() {
            let turn = i as f32 / round.len() as f32 * std::f32::consts::TAU;
            let at = [0.5 + 0.35 * turn.sin(), 0.5 - 0.42 * turn.cos()];
            spot(out, name, at, false);
        }
        for (_, name, _) in WAYS {
            button(out, name);
        }
        let own = c.word("own").to_string();
        for command in own.split(';').map(str::trim).filter(|o| !o.is_empty()) {
            button(out, command);
        }
        let sets = c.room("sets").clone();
        if !sets.is_empty() {
            head(out, &["Wardrobe", "Helmet, chestplate, leggings and boots"]);
            for (n, set) in &sets {
                let names: Vec<_> = set
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(Value::as_str)
                    .collect();
                cells(
                    out,
                    None,
                    vec![n.trim_start_matches('0').into(), names.join(", ")],
                );
            }
        }
    }
    fn press(&mut self, c: &mut Ctx, button: &str, _: &str) {
        match WAYS.iter().find(|w| w.1.eq_ignore_ascii_case(button)) {
            Some(way) => c.run(way.2),
            None if button.starts_with('/') => c.run(button),
            None => c.run(format!("/{button}")),
        }
    }
}
