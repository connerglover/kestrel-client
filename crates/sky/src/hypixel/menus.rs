//! Pages for the menus that Sparrow knows. Everything in them is one of the menu's own slots, and
//! a click on it is a click on that slot.
use super::{Carried, games};
use crate::{Menu, Thing, seen::MENU};
use serde_json::{Value, json};

pub const COINS: [(&str, &str); 4] = [
    ("iron", "iron_ingot"),
    ("gold", "gold_ingot"),
    ("diamond", "diamond"),
    ("emerald", "emerald"),
];
/// How much the player carries of each.
pub fn have(bag: &[Carried]) -> [i32; 4] {
    COINS.map(|c| {
        { bag.iter() }
            .filter(|b| b.kind == c.1)
            .map(|b| b.count)
            .sum()
    })
}

/// Glass between the things, and places without a name.
fn fills(thing: &Thing) -> bool {
    let name = thing.name.trim();
    name.is_empty() || thing.kind.ends_with("glass_pane") && thing.lore.is_empty()
}
fn at(slot: usize) -> usize {
    MENU + slot
}

pub fn page(menu: &Menu, bag: &[Carried]) -> Option<Value> {
    { home(menu).or_else(|| shop(menu, bag)) }.or_else(|| choice(menu))
}
/// A menu with many of one thing in the middle, such as maps or kits, and buttons around them.
fn choice(menu: &Menu) -> Option<Value> {
    // How many rows of them there are below the first, which only has buttons.
    let (title, rows) = match menu.title.trim() {
        "Play again?" => ("Play again", 1..=3),
        "Kit Selector" => ("Kits", 1..=4),
        _ => return None,
    };
    let (mut goods, mut more, mut turns) = (Vec::new(), Vec::new(), Vec::new());
    for (i, thing) in menu.all() {
        if fills(thing) {
            continue;
        }
        let says = |word: &str| thing.lore.iter().any(|l| l.contains(word));
        let off = says("Not unlocked");
        let note = match () {
            () if off => "Not unlocked",
            () if says("SELECTED") => "Selected",
            () => "",
        };
        let one = json!({"id": at(i), "name": thing.name.trim(), "note": note, "off": off});
        if rows.contains(&(i / 9)) && (1..=7).contains(&(i % 9)) {
            goods.push(one);
        } else if thing.name.contains("Page") {
            turns.push(one);
        } else {
            more.push(one);
        }
    }
    (!goods.is_empty()).then(
        || json!({"page": "choice", "title": title, "goods": goods, "more": more, "turns": turns}),
    )
}
/// "SkyBlock NEW ISLAND" without what it advertises.
fn plain(name: &str) -> String {
    let mut words = name.split(' ');
    let first = words.next().unwrap_or_default().to_string();
    let rest = words.take_while(|w| w.contains(char::is_lowercase));
    rest.fold(first, |all, w| all + " " + w)
}
/// Where all games are. Only a menu with several of them is that one.
fn home(menu: &Menu) -> Option<Value> {
    if menu.title.trim() != "Game Menu" {
        return None;
    }
    let mut slots = serde_json::Map::new();
    let mut playing = serde_json::Map::new();
    let mut more = Vec::new();
    for (i, thing) in menu.all() {
        match games::named(&thing.name).or_else(|| games::named(&plain(&thing.name))) {
            Some(game) if !slots.contains_key(game.id) => {
                slots.insert(game.id.into(), at(i).into());
                let line = thing.lore.iter().find(|l| l.contains("currently playing"));
                if let Some(n) = line.and_then(|l| l.trim().split(' ').next()) {
                    playing.insert(game.id.into(), n.into());
                }
            }
            _ if fills(thing) => {}
            _ => more.push(json!({"id": at(i), "name": thing.name.trim()})),
        }
    }
    (slots.len() > 2)
        .then(|| json!({"page": "home", "slots": slots, "playing": playing, "more": more}))
}

/// The item shop and the upgrades of Bed Wars.
fn shop(menu: &Menu, bag: &[Carried]) -> Option<Value> {
    const SHOPS: [&str; 10] = [
        "Quick Buy",
        "Blocks",
        "Melee",
        "Armor",
        "Tools",
        "Ranged",
        "Potions",
        "Utility",
        "Rotating Items",
        "Upgrades & Traps",
    ];
    let title = menu.title.trim();
    if !SHOPS.contains(&title) {
        return None;
    }
    let have = have(bag);
    let upgrades = title == "Upgrades & Traps";
    let (mut tabs, mut goods, mut more) = (Vec::new(), Vec::new(), Vec::new());
    for (i, thing) in menu.all() {
        let cost = thing.line("Cost: ").and_then(price);
        if fills(thing) {
            continue;
        }
        if i < 9 && !upgrades {
            let below = menu.at(i + 9).map_or("", |t| &t.kind);
            let on = thing.name.trim() == title || below.starts_with("lime_stained");
            tabs.push(json!({"id": at(i), "name": thing.name.trim(), "on": on}));
        } else if let Some((which, costs)) = cost {
            let short = (costs - have[which]).max(0);
            goods.push(json!({
                "id": at(i), "name": thing.name.trim(), "count": thing.count,
                "coin": COINS[which].0, "costs": costs, "short": short,
                "note": note(thing),
            }));
        } else {
            more.push(json!({"id": at(i), "name": thing.name.trim()}));
        }
    }
    let have: Vec<_> = { COINS.iter().zip(have) }
        .map(|(c, n)| json!({"coin": c.0, "count": n}))
        .collect();
    // Without a single price it is something else that has the same name.
    (!goods.is_empty()).then(|| {
        json!({"page": "shop", "title": if upgrades { "Upgrades and traps" } else { "Item shop" },
            "tabs": tabs, "goods": goods, "more": more, "have": have})
    })
}
/// "4 Iron" or "2 Diamonds".
fn price(text: &str) -> Option<(usize, i32)> {
    let (count, coin) = text.trim().split_once(' ')?;
    let coin = coin.to_lowercase();
    let which = COINS.iter().position(|c| coin.starts_with(c.0))?;
    Some((which, count.replace(',', "").parse().ok()?))
}
/// What the server says of it that is more than its price and how to click.
fn note(thing: &Thing) -> &str {
    let says = |word: &str| thing.lore.iter().any(|l| l.contains(word));
    if says("UNLOCKED") || says("already purchased") {
        "You have it"
    } else if let Some(tier) = thing.line("Tier: ") {
        tier.trim()
    } else {
        ""
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    fn thing(kind: &str, name: &str, lore: &[&str]) -> Option<Arc<Thing>> {
        Some(Arc::new(Thing {
            kind: kind.into(),
            name: name.into(),
            lore: lore.iter().map(|l| (*l).into()).collect(),
            count: 1,
            ..Thing::default()
        }))
    }
    fn menu(title: &str, all: &[(usize, Option<Arc<Thing>>)]) -> Menu {
        let mut slots = vec![None; 54];
        for (i, t) in all {
            slots[*i] = t.clone();
        }
        Menu {
            title: title.into(),
            slots,
        }
    }

    #[test]
    fn the_shop_knows_what_is_too_dear() {
        let bag = [
            Carried::new("iron_ingot", "Iron", 30),
            Carried::new("iron_ingot", "Iron", 16),
            Carried::new("gold_ingot", "Gold", 9),
        ];
        let cost = "Cost: 12 Gold";
        let all = [
            (0, thing("nether_star", "Quick Buy", &["Click to view!"])),
            (1, thing("terracotta", "Blocks", &["Click to view!"])),
            (9, thing("lime_stained_glass_pane", "Categories", &[])),
            (10, thing("gray_stained_glass_pane", "Categories", &[])),
            (19, thing("white_wool", "Wool", &["Cost: 4 Iron", ""])),
            (20, thing("iron_boots", "Permanent Iron Armor", &[cost])),
            (
                21,
                thing("red_stained_glass_pane", "Empty slot!", &["Shift click"]),
            ),
            (45, thing("blaze_powder", "Hotbar Manager", &["Edit"])),
        ];
        let page = page(&menu("Quick Buy", &all), &bag).unwrap();
        assert_eq!(
            page["tabs"][0],
            json!({"id": 300, "name": "Quick Buy", "on": true})
        );
        assert_eq!(page["tabs"][1]["on"], false);
        assert_eq!(page["goods"][0]["short"], 0);
        assert_eq!(page["goods"][1]["short"], 3);
        assert_eq!(page["goods"][1]["coin"], "gold");
        assert_eq!(page["have"][0]["count"], 46);
        // What it doesn't know is there too, and nothing twice.
        let more = page["more"].as_array().unwrap();
        assert_eq!(more.len(), 2);
        assert_eq!(more[1], json!({"id": 345, "name": "Hotbar Manager"}));
    }
    #[test]
    fn other_menus_stay_chests() {
        let chest = [(0, thing("stone", "Stone", &[]))];
        assert_eq!(page(&menu("Chest", &chest), &[]), None);
        assert_eq!(page(&menu("Quick Buy", &chest), &[]), None);
        assert_eq!(page(&menu("Game Menu", &chest), &[]), None);
    }
    #[test]
    fn maps_and_kits_are_told_from_the_buttons_around_them() {
        let all = [
            (10, thing("firework_charge", "Lotus", &["Solo Normal"])),
            (26, thing("arrow", "Next Page", &["Page 2"])),
            (39, thing("fireworks", "Random Map", &["Click to Play"])),
        ];
        let again = page(&menu("Play again?", &all), &[]).unwrap();
        assert_eq!(again["goods"][0]["name"], "Lotus");
        assert_eq!(
            (&again["turns"][0]["id"], &again["more"][0]["id"]),
            (&json!(326), &json!(339))
        );
        let all = [
            (4, thing("cauldron", "Something", &[])),
            (
                10,
                thing(
                    "gray_dye",
                    "Guardian",
                    &["Obsidian x6", "Not unlocked yet!"],
                ),
            ),
            (37, thing("iron_pickaxe", "Digger", &["SELECTED"])),
        ];
        let kits = page(&menu("Kit Selector", &all), &[]).unwrap();
        assert_eq!(
            (&kits["goods"][0]["off"], &kits["goods"][1]["note"]),
            (&json!(true), &json!("Selected"))
        );
        assert_eq!(kits["more"][0]["name"], "Something");
        assert_eq!(page(&menu("Kit Selector", &all[..1]), &[]), None);
    }
    #[test]
    fn each_thing_of_the_game_menu_stays_reachable() {
        let all = [
            (
                10,
                thing(
                    "red_bed",
                    "Bed Wars",
                    &["Break beds", "7,812 currently playing!"],
                ),
            ),
            (11, thing("ender_eye", "SkyWars", &[])),
            (12, thing("bow", "Duels", &[])),
            (
                15,
                thing("player_head", "SkyBlock NEW ISLAND & BOSS T5", &[]),
            ),
            (13, thing("tnt", "TNT Games", &[])),
            (14, thing("black_stained_glass_pane", " ", &[])),
        ];
        let page = page(&menu("Game Menu", &all), &[]).unwrap();
        assert_eq!(page["slots"]["bedwars"], 310);
        assert_eq!(page["slots"]["skyblock"], 315);
        assert_eq!(page["playing"]["bedwars"], "7,812");
        assert_eq!(page["more"], json!([{"id": 313, "name": "TNT Games"}]));
    }
}
