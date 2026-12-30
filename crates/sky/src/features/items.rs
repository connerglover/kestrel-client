//! A list of everything in SkyBlock: how to make it, what it is for, and what it costs.
use super::pre::*;
use crate::facts::Way;

#[derive(Default)]
pub struct Items {
    typed: String,
    /// The answer, if a calculation was typed.
    sum: Option<f64>,
    /// What the buttons lead to.
    links: Vec<(String, String)>,
    /// Which item is open, and those before it.
    open: Vec<String>,
}
const SHOWN: usize = 24;

/// What a calculation such as `(2 + 1.5m) * 64` makes.
pub fn sum(text: &str) -> Option<f64> {
    struct Read<'a>(&'a [u8]);
    impl Read<'_> {
        fn next(&mut self, all: &[u8]) -> Option<u8> {
            while self.0.first() == Some(&b' ') {
                self.0 = &self.0[1..];
            }
            let one = *self.0.first().filter(|c| all.contains(c))?;
            self.0 = &self.0[1..];
            Some(one)
        }
        fn add(&mut self, deep: u8) -> Option<f64> {
            let mut n = self.times(deep)?;
            while let Some(sign) = self.next(b"+-") {
                let other = self.times(deep)?;
                n += if sign == b'+' { other } else { -other };
            }
            Some(n)
        }
        fn times(&mut self, deep: u8) -> Option<f64> {
            let mut n = self.power(deep)?;
            while let Some(sign) = self.next(b"*x/%") {
                let other = self.power(deep)?;
                n = match sign {
                    b'/' => n / other,
                    b'%' => n % other,
                    _ => n * other,
                };
            }
            Some(n)
        }
        fn power(&mut self, deep: u8) -> Option<f64> {
            let n = self.one(deep)?;
            if self.next(b"^").is_some() {
                return Some(n.powf(self.power(deep.checked_add(1).filter(|d| *d < 40)?)?));
            }
            Some(n)
        }
        fn one(&mut self, deep: u8) -> Option<f64> {
            if deep > 40 {
                return None;
            }
            if self.next(b"-").is_some() {
                return Some(-self.one(deep + 1)?);
            }
            if self.next(b"(").is_some() {
                let n = self.add(deep + 1)?;
                self.next(b")")?;
                return Some(n);
            }
            let mut digits = String::new();
            while let Some(c) = self.next(b"0123456789.,") {
                if c != b',' {
                    digits.push(c.into());
                }
            }
            let n: f64 = digits.parse().ok()?;
            Some(match self.next(b"kKmMbB").map(|c| c.to_ascii_lowercase()) {
                Some(b'k') => n * 1e3,
                Some(b'm') => n * 1e6,
                Some(_) => n * 1e9,
                None => n,
            })
        }
    }
    let mut read = Read(text.as_bytes());
    let n = read.add(0)?;
    (read.0.iter().all(|c| *c == b' ') && n.is_finite()).then_some(n)
}
/// Items whose name has all of the words, the shortest names first.
pub fn search(c: &Ctx, typed: &str) -> Vec<String> {
    let typed = typed.to_lowercase();
    let words: Vec<&str> = typed.split_whitespace().collect();
    if words.is_empty() {
        return Vec::new();
    }
    let fits = |id: &str, name: &str| {
        words.iter().all(|w| name.contains(w)) || id.eq_ignore_ascii_case(&typed)
    };
    let mut all: Vec<(String, &String)> = { c.facts.items.iter() }
        .map(|(id, i)| (i.name.to_lowercase(), id))
        .filter(|(name, id)| fits(id, name))
        .collect();
    all.sort_by_key(|(name, id)| (!name.starts_with(&typed), name.len(), id.to_string()));
    all.into_iter().take(SHOWN).map(|a| a.1.clone()).collect()
}
/// A name that no other item in this list has.
fn unlike(c: &Ctx, links: &[(String, String)], id: &str) -> String {
    let name = c.name(id);
    if links.iter().any(|l| l.0 == name && l.1 != id) {
        format!("{name} ({})", id.to_lowercase())
    } else {
        name
    }
}
impl Items {
    fn link(&mut self, c: &Ctx, out: &mut Vec<Row>, id: &str) {
        let name = unlike(c, &self.links, id);
        if !self.links.iter().any(|l| l.0 == name) {
            button(out, &name);
            self.links.push((name, id.into()));
        }
    }
    fn page(&mut self, c: &mut Ctx, out: &mut Vec<Row>, id: &str) {
        let Some(item) = c.facts.item(id) else {
            nothing(out, "Nothing is known about it.");
            return;
        };
        let good = c.room("liked").contains_key(id);
        button(out, "Back");
        button(out, if good { "Not a favorite" } else { "Favorite" });
        if !item.wiki.is_empty() {
            button(out, "Copy its wiki page");
        }
        if !item.ways.is_empty() {
            button(out, "Recipe in the game");
            button(out, "Craft it");
        }
        row(out, "Name", &item.name);
        if let Some(rarity) = item.lore.last() {
            row(out, "Kind", text::title(&rarity.to_lowercase()));
        }
        if !item.note.is_empty() {
            row(out, "Needs", &item.note);
        }
        if let Some((island, at)) = &item.at {
            row(
                out,
                "Where",
                format!(
                    "{} at {} {} {}",
                    text::title(&island.to_lowercase()),
                    at[0],
                    at[1],
                    at[2]
                ),
            );
        }
        let have = c.owned(id);
        if have > 0 {
            row(out, "You have", long(have as f64));
        }
        if let Some(g) = c.prices.good(id) {
            row(out, "Buy at once", short(g.buy));
            row(out, "Sell at once", short(g.sell));
        } else if let Some(n) = c.prices.low(id) {
            row(out, "Lowest auction", short(n));
        }
        if c.prices.npc(id) > 0. {
            row(out, "A shop pays", short(c.prices.npc(id)));
        }
        if let Some(n) = crate::value::made(id, c.facts, c.prices) {
            row(out, "Craft cost", short(n));
        }
        for way in item.ways.iter().take(8) {
            let from = match way.way {
                Way::Craft => "Crafting table",
                Way::Forge => "Forge",
                Way::Shop | Way::Trade => "Sold",
                Way::Kat => "Kat",
                Way::Drop => "Dropped",
            };
            let by = if way.by.is_empty() {
                from.to_string()
            } else {
                format!("{from} by {}", c.name(&way.by))
            };
            head(out, &[&by, "How many", "Costs"]);
            for (id, n) in &way.needs {
                let price = c.prices.cost(id).map_or(String::new(), |p| short(p * n));
                cells(out, None, vec![c.name(id), long(*n), price]);
            }
            if way.coins > 0. {
                cells(
                    out,
                    None,
                    vec!["Coins".into(), long(way.coins), String::new()],
                );
            }
            if way.count > 1. {
                cells(
                    out,
                    None,
                    vec!["Makes".into(), long(way.count), String::new()],
                );
            }
            if way.seconds > 0. {
                cells(
                    out,
                    None,
                    vec!["Takes".into(), span(way.seconds), String::new()],
                );
            }
            if !way.chance.is_empty() {
                cells(
                    out,
                    None,
                    vec!["Chance".into(), way.chance.clone(), String::new()],
                );
            }
        }
        let needs: BTreeSet<&String> = item
            .ways
            .iter()
            .take(8)
            .flat_map(|w| w.needs.iter().map(|n| &n.0))
            .collect();
        for id in needs {
            self.link(c, out, id);
        }
        let uses = c.facts.uses(id);
        if !uses.is_empty() {
            head(out, &["Used for", &long(uses.len() as f64)]);
            for id in uses.iter().take(40) {
                self.link(c, out, id);
            }
        }
    }
}
impl Feature for Items {
    fn id(&self) -> &'static str {
        "sky_items"
    }
    fn tick(&mut self, c: &mut Ctx) {
        if !c.hit("see") {
            return;
        }
        // The item under the mouse, or the one in the hand.
        let seen = c.seen;
        let over = seen.over.and_then(|at| match at.checked_sub(MENU) {
            Some(i) => seen.menu.as_ref()?.at(i),
            None => seen.bag.get(at)?.as_deref(),
        });
        let thing = over.or(if seen.menu.is_none() {
            seen.held()
        } else {
            None
        });
        if let Some(id) = thing.map(Thing::id).filter(|id| c.facts.item(id).is_some()) {
            self.open = vec![id];
        }
        c.open();
    }
    fn screen(&mut self, c: &mut Ctx, out: &mut Vec<Row>) {
        self.links.clear();
        if c.facts.empty() {
            nothing(out, "The list of items is still on its way.");
            return;
        }
        if let Some(id) = self.open.last().cloned() {
            self.page(c, out, &id);
            return;
        }
        field(out, "Name, or a calculation like 64 * 1.5k", "Search");
        if let Some(n) = self.sum {
            row(out, &self.typed, long(n));
            return;
        }
        let found = if self.typed.trim().is_empty() {
            c.room("liked").keys().cloned().collect()
        } else {
            search(c, &self.typed)
        };
        if found.is_empty() {
            nothing(
                out,
                if self.typed.is_empty() {
                    "Your favorites stand here."
                } else {
                    "Nothing has that name."
                },
            );
        }
        for id in found {
            self.link(c, out, &id);
        }
    }
    fn press(&mut self, c: &mut Ctx, button: &str, typed: &str) {
        let open = self.open.last().cloned().unwrap_or_default();
        match button {
            "Search" => {
                self.typed = typed.trim().into();
                self.sum = sum(typed);
            }
            "Back" => _ = self.open.pop(),
            "Favorite" => _ = c.room("liked").insert(open, true.into()),
            "Not a favorite" => _ = c.room("liked").remove(&open),
            "Copy its wiki page" => c.copy(c.facts.item(&open).map_or("", |i| &i.wiki)),
            "Recipe in the game" => c.run(format!("/viewrecipe {open}")),
            "Craft it" => super::crafts::want(c, &open, 1),
            _ => {
                if let Some(link) = self.links.iter().find(|l| l.0 == button) {
                    self.open.push(link.1.clone());
                }
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::*;

    #[test]
    fn calculations_have_their_order() {
        assert_eq!(sum("2 + 3 * 4"), Some(14.));
        assert_eq!(sum("(2 + 1.5k) * 2"), Some(3004.));
        assert_eq!(sum("-2^2 + 1,000 / 10"), Some(104.));
        assert_eq!(sum("aspect of the end"), None);
        assert_eq!(sum("1 / 0"), None);
        let mut t = Try::new(&["sky_items"]);
        let sign = |t: &Try, first: &str, second: &str| t.sky.sign(&[first.into(), second.into()]);
        let asks = "^^^^^^^^^^^^^^^";
        assert_eq!(sign(&t, "2.5m*3", asks).as_deref(), Some("7500000"));
        assert_eq!(sign(&t, "10/4", asks).as_deref(), Some("2.5"));
        for (first, second) in [
            ("64", asks),
            ("aote-x", asks),
            ("", asks),
            ("2*3", "a shop"),
        ] {
            assert_eq!(sign(&t, first, second), None);
        }
        t.set("sky_items", "signs", json!(false));
        assert_eq!(sign(&t, "2*3", asks), None);
        assert_eq!(sum(&"(".repeat(500)), None);
        assert_eq!(sum(&"2^".repeat(500)), None);
    }
    #[test]
    fn an_item_leads_to_what_it_is_made_of() {
        let mut t = Try::new(&["sky_items"]);
        let way = crate::facts::Recipe {
            count: 1.,
            needs: vec![("STICK".into(), 1.)],
            ..Default::default()
        };
        for (id, name, ways) in [
            ("STICK", "Stick", vec![]),
            ("SWORD", "Sharp Sword", vec![way]),
        ] {
            t.sky.facts.items.insert(
                id.into(),
                crate::facts::Item {
                    name: name.into(),
                    ways,
                    ..Default::default()
                },
            );
        }
        t.sky.show("sky_items");
        t.tick();
        t.sky.press("sky_items", "Search", "sharp");
        assert!(t.tick().screen("sky_items").contains(&"Sharp Sword".into()));
        t.sky.press("sky_items", "Sharp Sword", "");
        assert!(
            t.tick()
                .screen("sky_items")
                .contains(&"Stick | 1 | ".into())
        );
        t.sky.press("sky_items", "Stick", "");
        assert!(t.tick().screen("sky_items").contains(&"Name: Stick".into()));
    }
}
