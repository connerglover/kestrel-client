//! What lies in chests, backpacks and sacks, as it was when the player last opened them.
use super::pre::*;

#[derive(Default)]
pub struct Storage {
    asked: String,
    open: String,
    /// The chest that was opened last.
    chest: Option<Cell>,
    seen: Option<Menu>,
}
/// Menus with the player's own things, and what their page is called here.
fn page(title: &str, chest: Option<Cell>, island: &str) -> Option<String> {
    let own = [
        "Ender Chest",
        "Backpack",
        "Personal Vault",
        ") Armor Sets",
        ") Equipment Sets",
        "Accessory Bag",
        "Rift Storage",
    ];
    if own.iter().any(|o| title.contains(o)) || title.ends_with("Sack") || title == "Museum" {
        // `Ender Chest (2/9)` is another page than the first.
        return Some(title.into());
    }
    let [x, y, z] = chest?;
    let named = title == "Chest" || title == "Large Chest";
    (named && island == "Private Island").then(|| format!("Chest at {x}, {y}, {z}"))
}
fn fits(one: &Value, asked: &str) -> bool {
    let name = one["name"].as_str().unwrap_or("").to_lowercase();
    asked
        .to_lowercase()
        .split_whitespace()
        .all(|w| name.contains(w))
}
impl Feature for Storage {
    fn id(&self) -> &'static str {
        "sky_storage"
    }
    fn hear(&mut self, c: &mut Ctx, event: &Event) {
        if let Event::Use {
            block: Some(at), ..
        } = event
            && c.world.block(*at).name.ends_with("chest")
        {
            self.chest = Some(*at);
        }
    }
    fn tick(&mut self, c: &mut Ctx) {
        if self.asked.is_empty() || !c.on("chests") || c.seen.island() != "Private Island" {
            return;
        }
        let asked = self.asked.clone();
        let mut marks = Vec::new();
        for (page, all) in &*c.room("pages") {
            let Some(at) = page.strip_prefix("Chest at ").and_then(place) else {
                continue;
            };
            if all
                .as_array()
                .is_some_and(|a| a.iter().any(|t| fits(t, &asked)))
            {
                marks.push(at);
            }
        }
        for at in marks {
            c.place(at, &asked, GOOD);
        }
    }
    fn menu(&mut self, c: &mut Ctx, menu: &Menu) {
        if !self.asked.is_empty() {
            for (i, t) in menu.all() {
                if t.name.to_lowercase().contains(&self.asked.to_lowercase()) {
                    c.paint(MENU + i, GOOD);
                }
            }
        }
        if menu.title == "Storage" && c.on("names") {
            for (i, t) in menu.all() {
                let own = c
                    .room("names")
                    .get(&t.name)
                    .and_then(Value::as_str)
                    .map(String::from);
                if let Some(name) = own {
                    c.slot(MENU + i).low = name;
                }
            }
        }
        // A menu fills in several steps, and only the last one counts.
        if self.seen.as_ref() == Some(menu) {
            return;
        }
        self.seen = Some(menu.clone());
        let Some(name) = page(&menu.title, self.chest, c.seen.island()) else {
            return;
        };
        let sack = name.ends_with("Sack");
        let mut all = Vec::new();
        for (_, t) in menu.all() {
            let (id, n) = if sack {
                let stored = t
                    .line("Stored: ")
                    .and_then(|l| text::num(l.split('/').next()?));
                let (Some(n), Some(id)) = (stored, c.facts.find(&t.name)) else {
                    continue;
                };
                (id.to_string(), n)
            } else {
                (t.id(), f64::from(t.count))
            };
            if !id.is_empty() && n > 0. {
                all.push(json!({"id": id, "name": t.name, "n": n as i64}));
            }
        }
        c.room("pages").insert(name, all.into());
    }
    /// What is in a backpack or a page of the ender chest, while the mouse is on it.
    fn tip(&mut self, c: &mut Ctx, t: &Thing, out: &mut Vec<Line>) {
        let storage = c.seen.menu.as_ref().is_some_and(|m| m.title == "Storage");
        if !storage || !c.on("preview") {
            return;
        }
        // `Backpack Slot 3` opens `Jumbo Backpack (Slot #3)`, `Ender Chest Page 2` the page (2/9).
        let Some(n) = t
            .name
            .rsplit(' ')
            .next()
            .and_then(|n| n.parse::<u32>().ok())
        else {
            return;
        };
        let ender = t.name.starts_with("Ender Chest");
        let pages = c.room("pages");
        let page = pages.iter().find(|(page, _)| {
            if ender {
                page.starts_with("Ender Chest") && page.contains(&format!("({n}/"))
            } else {
                page.contains("Backpack") && page.contains(&format!("Slot #{n})"))
            }
        });
        let Some(all) = page.and_then(|p| p.1.as_array()).cloned() else {
            return;
        };
        for one in all.iter().take(20) {
            out.push(Line {
                label: one["name"].as_str().unwrap_or("").into(),
                value: long(one["n"].as_f64().unwrap_or(1.)),
                color: WHITE,
            });
        }
        if all.len() > 20 {
            out.push(Line {
                label: format!("and {} more", all.len() - 20),
                ..Line::default()
            });
        }
    }
    fn screen(&mut self, c: &mut Ctx, out: &mut Vec<Row>) {
        field(out, "Name of an item", "Search");
        let pages = c.room("pages").clone();
        if pages.is_empty() {
            nothing(
                out,
                "Open your storage, sacks and chests once, and they are here from then on.",
            );
            return;
        }
        if self.asked.is_empty() {
            if self.open.is_empty() {
                self.open = pages.keys().next().cloned().unwrap_or_default();
            }
            for name in pages.keys() {
                tab(out, name, *name == self.open);
            }
        } else {
            button(out, "Show all pages");
        }
        head(out, &["What", "Where", "How many"]);
        let mut sum = BTreeMap::<(String, String), i64>::new();
        for (page, all) in &pages {
            for one in all.as_array().into_iter().flatten() {
                let here = if self.asked.is_empty() {
                    *page == self.open
                } else {
                    fits(one, &self.asked)
                };
                if here {
                    let name = one["name"].as_str().unwrap_or("").to_string();
                    *sum.entry((name, page.clone())).or_default() += one["n"].as_i64().unwrap_or(1);
                }
            }
        }
        let mut sum: Vec<_> = sum.into_iter().collect();
        sum.sort_by_key(|s| -s.1);
        for ((name, page), n) in sum.into_iter().take(200) {
            cells(out, None, vec![name, page, long(n as f64)]);
        }
        if self.asked.is_empty() {
            field(out, "Another name for this page", "Name it");
        }
    }
    fn press(&mut self, c: &mut Ctx, button: &str, typed: &str) {
        match button {
            "Search" => self.asked = typed.trim().into(),
            "Show all pages" => self.asked.clear(),
            "Name it" => {
                // The storage menu calls it by its place.
                let place =
                    self.open
                        .split(['#', '('])
                        .nth(if self.open.contains('#') { 2 } else { 1 });
                let n = place
                    .unwrap_or("")
                    .split(['/', ')'])
                    .next()
                    .unwrap_or("")
                    .to_string();
                let slot = if self.open.starts_with("Ender") {
                    "Ender Chest Page"
                } else {
                    "Backpack Slot"
                };
                c.room("names")
                    .insert(format!("{slot} {n}"), typed.trim().into());
            }
            page => self.open = page.into(),
        }
    }
}
