//! The player's own orders in the bazaar, and what the market looks like.
use super::pre::*;
use crate::prices::Good;

#[derive(Default)]
pub struct Bazaar {
    /// Orders that were already said to be beaten.
    told: BTreeSet<String>,
    asked: String,
}
/// One of the player's orders, as the menu says it.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
struct Order {
    id: String,
    buys: bool,
    all: f64,
    filled: f64,
    price: f64,
}
impl Order {
    fn read(c: &Ctx, t: &Thing) -> Option<Self> {
        let (kind, name) = t.name.split_once(' ')?;
        let buys = match kind {
            "BUY" => true,
            "SELL" => false,
            _ => return None,
        };
        let all = t
            .line("Order amount: ")
            .or(t.line("Offer amount: "))
            .and_then(text::num)?;
        let filled = t
            .line("Filled: ")
            .and_then(|l| text::num(l.split('/').next()?));
        Some(Self {
            id: c.facts.find(name)?.into(),
            buys,
            all,
            // What is filled can be written as 1.2k, and the last step is 100%.
            filled: if t.has("100%!") || t.has(" 100%") {
                all
            } else {
                filled.unwrap_or(0.)
            },
            price: t.line("Price per unit: ").and_then(text::num)?,
        })
    }
    fn key(&self) -> String {
        format!("{} {} {}", self.buys, self.id, self.price)
    }
    /// The best price there is, if it isn't this one.
    fn beaten(&self, good: &Good) -> Option<f64> {
        let best = if self.buys {
            good.orders.first()
        } else {
            good.offers.first()
        }?[0];
        let worse = if self.buys {
            best > self.price + 0.05
        } else {
            best < self.price - 0.05
        };
        worse.then_some(best)
    }
}
impl Bazaar {
    fn orders(c: &mut Ctx) -> Vec<Order> {
        serde_json::from_value(c.kept()["orders"].clone()).unwrap_or_default()
    }
}
fn book(out: &mut Vec<Line>, name: &str, all: &[[f64; 3]], most: usize) {
    for (i, [price, n, people]) in all.iter().take(most).enumerate() {
        out.push(Line {
            label: if i == 0 { name.into() } else { "  then".into() },
            value: format!("{} for {} ({people:.0})", short(*price), short(*n)),
            color: GRAY,
        });
    }
}
impl Feature for Bazaar {
    fn id(&self) -> &'static str {
        "sky_bazaar"
    }
    fn tick(&mut self, c: &mut Ctx) {
        if c.now % 1. > 0.05 {
            return;
        }
        for o in Self::orders(c) {
            let best = c.prices.good(&o.id).and_then(|g| o.beaten(g));
            match best {
                None => {
                    self.told.remove(&o.key());
                }
                Some(best) if o.filled < o.all && self.told.insert(o.key()) && c.on("beaten") => {
                    let what = if o.buys { "Outbid" } else { "Undercut" };
                    c.alert(format!("{what}: {}, {}", c.name(&o.id), short(best)), WARN);
                }
                Some(_) => {}
            }
        }
    }
    fn menu(&mut self, c: &mut Ctx, menu: &Menu) {
        if menu.title.ends_with("Bazaar Orders") {
            let all: Vec<_> = { menu.all() }
                .filter_map(|(i, t)| Some((i, Order::read(c, t)?)))
                .collect();
            for (i, o) in &all {
                let good = c.prices.good(&o.id);
                if o.filled >= o.all {
                    c.paint(MENU + i, GOOD);
                } else if good.and_then(|g| o.beaten(g)).is_some() {
                    c.paint(MENU + i, BAD);
                }
            }
            let all: Vec<Order> = all.into_iter().map(|a| a.1).collect();
            c.kept()["orders"] = json!(all);
        }
        // The order that is about to go: what is left of it can be ordered again.
        if menu.title == "Order options" && c.on("left") {
            for (_, t) in menu.all() {
                let left = t.lore.iter().find_map(|l| {
                    let form = "*from *x missing items.";
                    text::num(like(l.trim(), form)?[1].rsplit(' ').next()?)
                });
                if let Some(n) = left {
                    c.kept()["left"] = n.into();
                }
            }
        }
    }
    fn tip(&mut self, c: &mut Ctx, t: &Thing, out: &mut Vec<Line>) {
        let id = t.id();
        let in_market = c
            .seen
            .menu
            .as_ref()
            .is_some_and(|m| m.title.starts_with("Bazaar"));
        let id = if id.is_empty() && in_market {
            c.facts.find(&t.name).map(Into::into).unwrap_or_default()
        } else {
            id
        };
        let Some(good) = c.prices.good(&id).cloned() else {
            return;
        };
        let mut line = |label: &str, value: String, color: u32| {
            out.push(Line {
                label: label.into(),
                value,
                color,
            });
        };
        if c.on("best") {
            let npc = c.prices.npc(&id);
            let (way, price) = [
                ("sell offer", good.buy),
                ("sell at once", good.sell),
                ("shop", npc),
            ]
            .into_iter()
            .fold(("", 0.), |a, b| if b.1 > a.1 { b } else { a });
            // Nobody waits days for an offer that is only a little better.
            let slow = good.sold < 1000. && way == "sell offer" && good.sell > good.buy * 0.95;
            let (way, price) = if slow {
                ("sell at once", good.sell)
            } else {
                (way, price)
            };
            line("Sell it with", format!("{way}, {}", short(price)), GOOD);
        }
        if c.on("traded") {
            line(
                "Traded in a week",
                format!("{} and {}", short(good.sold), short(good.bought)),
                GRAY,
            );
        }
        let most = c.num("book") as usize;
        book(out, "Orders", &good.orders, most);
        book(out, "Offers", &good.offers, most);
    }
    fn chat(&mut self, c: &mut Ctx, text: &str) {
        let Some(rest) = text.strip_prefix("[Bazaar] ") else {
            return;
        };
        if let Some(l) = like(rest, "Your * for *x * was filled!")
            && c.on("filled")
        {
            c.alert_with(
                format!("{} filled: {}", l[0], l[2]),
                GOOD,
                "entity.player.levelup",
            );
            let id = c.facts.find(l[2]).unwrap_or("").to_string();
            let buys = l[0].starts_with("Buy");
            let mut all = Self::orders(c);
            for o in all.iter_mut().filter(|o| o.id == id && o.buys == buys) {
                o.filled = o.all;
            }
            c.kept()["orders"] = json!(all);
        }
        for form in [
            "Bought *x * for * coins*",
            "Sold *x * for * coins*",
            "Buy Order Setup! *x * for * coins*",
            "Sell Offer Setup! *x * for * coins*",
        ] {
            if let Some(l) = like(rest, form) {
                let day = (c.seen.clock / 86400.).floor();
                let coins = text::num(l[2]).unwrap_or(0.);
                if c.kept()["day"].as_f64() != Some(day) {
                    c.kept()["day"] = day.into();
                    c.kept()["spent"] = 0.0.into();
                }
                let spent = c.kept()["spent"].as_f64().unwrap_or(0.);
                c.kept()["spent"] = (spent + coins).into();
            }
        }
        if rest.starts_with("Cancelled!")
            && c.on("left")
            && let Some(n) = c.kept()["left"].as_f64()
        {
            c.copy(format!("{n:.0}"));
            c.say(format!(
                "{} were left of that order. The number is copied.",
                long(n)
            ));
        }
    }
    fn rows(&mut self, c: &mut Ctx, out: &mut Vec<Row>) {
        if c.on("orders") {
            for o in Self::orders(c) {
                let name = format!("{} {}", if o.buys { "Buy" } else { "Sell" }, c.name(&o.id));
                let best = c.prices.good(&o.id).and_then(|g| o.beaten(g));
                let part = o.filled / o.all.max(1.) * 100.;
                if o.filled >= o.all {
                    tinted(out, GOOD_ROW, &name, "Filled");
                } else if let Some(best) = best {
                    tinted(
                        out,
                        WARN_ROW,
                        &name,
                        format!("{part:.0}%, best {}", short(best)),
                    );
                } else {
                    row(out, &name, format!("{part:.0}%"));
                }
            }
        }
        let limit = c.facts.table("sh/Bazaar")["daily_limit"]
            .as_f64()
            .unwrap_or(0.);
        let spent = c.kept()["spent"].as_f64().unwrap_or(0.);
        if c.on("limit") && limit > 0. && spent > limit * 0.05 {
            row(
                out,
                "Bazaar today",
                format!("{} of {}", short(spent), short(limit)),
            );
        }
    }
    fn screen(&mut self, c: &mut Ctx, out: &mut Vec<Row>) {
        field(out, "Name of an item", "Keep an eye on it");
        let all: Vec<String> = c.room("marked").keys().cloned().collect();
        if all.is_empty() {
            nothing(out, "Add what you often buy or sell.");
            return;
        }
        head(out, &["Item", "Buy", "Sell"]);
        for id in &all {
            let good = c.prices.good(id).cloned().unwrap_or_default();
            cells(
                out,
                None,
                vec![c.name(id), short(good.buy), short(good.sell)],
            );
        }
        for id in &all {
            let name = c.name(id);
            button(out, &format!("Open {name}"));
            button(out, &format!("Remove {name}"));
        }
        if !self.asked.is_empty() {
            nothing(out, &self.asked);
        }
    }
    fn press(&mut self, c: &mut Ctx, button: &str, typed: &str) {
        self.asked.clear();
        if let Some(name) = button.strip_prefix("Open ") {
            c.run(format!("/bz {name}"));
        } else if let Some(name) = button.strip_prefix("Remove ") {
            let id = c.facts.find(name).unwrap_or(name).to_string();
            c.room("marked").remove(&id);
        } else if let Some(id) = c.facts.find(typed.trim()).map(String::from) {
            c.room("marked").insert(id, true.into());
        } else {
            self.asked = "No item has this name.".into();
        }
    }
}
