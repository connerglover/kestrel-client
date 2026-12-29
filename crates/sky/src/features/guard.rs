//! Keeps things from being dropped, sold or moved by mistake.
use super::pre::*;
use crate::value;

#[derive(Default)]
pub struct Guard {
    /// The first of two slots that should belong together.
    first: Option<usize>,
    /// The click that was stopped last, and when.
    asked: (String, f64),
}
/// The player's own slots, which stay the same in every menu.
fn own(slot: usize) -> bool {
    slot < 36
}
impl Guard {
    /// The same click again within a few seconds is meant.
    fn sure(&mut self, c: &mut Ctx, what: &str, text: &str) -> bool {
        if self.asked.0 == what && c.now - self.asked.1 < 4. {
            self.asked.0.clear();
            return true;
        }
        self.asked = (what.into(), c.now);
        c.alert_with(text, WARN, "block.note_block.bass");
        false
    }
}
fn listed(all: &Value, one: &Value) -> Option<usize> {
    all.as_array()?.iter().position(|a| a == one)
}
/// Take it out of the list, or put it in.
fn flip(all: &mut Value, one: Value) -> bool {
    if !all.is_array() {
        *all = json!([]);
    }
    let at = listed(all, &one);
    if let Some(list) = all.as_array_mut() {
        match at {
            Some(at) => {
                list.remove(at);
            }
            None => list.push(one),
        }
    }
    at.is_none()
}
/// Menus that take things away for good, or for a price.
fn takes(menu: &Menu) -> bool {
    let named = [
        "Salvage Items",
        "Create BIN Auction",
        "Create Auction",
        "Trades",
        "Offer Pets",
    ];
    named.contains(&&*menu.title)
        || menu.title.starts_with("You  ")
        || menu.slots.len() == 54
            && menu
                .at(49)
                .is_some_and(|t| t.name == "Sell Item" || t.has("to buyback!"))
}
impl Feature for Guard {
    fn id(&self) -> &'static str {
        "sky_guard"
    }
    fn tick(&mut self, c: &mut Ctx) {
        let over = c.seen.over.filter(|s| own(*s));
        if c.hit("lock")
            && let Some(at) = over
        {
            flip(&mut c.kept()["slots"], json!(at));
        }
        if c.hit("protect")
            && let Some(thing) = over.and_then(|at| c.seen.bag[at].clone())
            && !thing.id().is_empty()
        {
            let one = if thing.uuid().is_empty() {
                thing.id()
            } else {
                thing.uuid().into()
            };
            let new = flip(&mut c.kept()["things"], json!(one));
            c.alert_with(
                if new { "Protected" } else { "Not protected" },
                if new { GOOD } else { GRAY },
                "",
            );
        }
        if c.hit("bind")
            && let Some(at) = over
        {
            let key = |n: usize| n.to_string();
            match self.first.take() {
                None if c.kept()["binds"][key(at)].is_u64() => {
                    if let Some(all) = c.kept()["binds"].as_object_mut() {
                        all.remove(&key(at));
                    }
                }
                None => self.first = Some(at),
                // One of them has to be in the hotbar.
                Some(one) if one != at && (one < 9 || at < 9) => {
                    let (bar, bag) = if one < 9 { (one, at) } else { (at, one) };
                    if !c.kept()["binds"].is_object() {
                        c.kept()["binds"] = json!({});
                    }
                    c.kept()["binds"][key(bag)] = json!(bar);
                }
                Some(_) => {}
            }
        }
        if c.seen.menu.is_none() && c.seen.over.is_none() {
            self.first = None;
        }
        if !c.on("show") {
            return;
        }
        let kept = c.kept().clone();
        for at in kept["slots"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_u64)
        {
            c.paint(at as usize, 0x702020);
        }
        for (at, thing) in c.seen.bag.iter().enumerate().take(36) {
            if thing.as_ref().is_some_and(|t| protected(&kept, t)) {
                let slot = c.slot(at);
                (slot.back, slot.low) = (0x8060_4000, "🔒".into());
            }
        }
        let key = c.color("tint");
        if let Some(over) = over {
            for (bag, bar) in kept["binds"].as_object().into_iter().flatten() {
                let (bag, bar) = (
                    bag.parse().unwrap_or(99),
                    bar.as_u64().unwrap_or(99) as usize,
                );
                if over == bag || over == bar {
                    c.paint(bag, key);
                    c.paint(bar, key);
                }
            }
        }
        if let Some(first) = self.first {
            c.paint(first, key);
        }
    }
    fn click(&mut self, c: &mut Ctx, press: &Press) -> bool {
        let kept = c.kept().clone();
        let slot = press.slot.unwrap_or(999);
        let own = own(slot);
        let locked = |at: usize| listed(&kept["slots"], &json!(at)).is_some();
        let bar = if let How::Number(n) = press.how {
            Some(n)
        } else {
            None
        };
        if own && locked(slot) || bar.is_some_and(locked) {
            c.alert_with("This slot is locked", BAD, "block.note_block.bass");
            return true;
        }
        if press.how == How::Shift && own {
            let all = &kept["binds"];
            let to = all[slot.to_string()]
                .as_u64()
                .map(|bar| (slot, bar as usize));
            let from = || {
                let mut all = all.as_object()?.iter();
                Some((
                    all.find(|b| b.1.as_u64() == Some(slot as u64))?
                        .0
                        .parse()
                        .ok()?,
                    slot,
                ))
            };
            if let Some(swap) = to.or_else(from) {
                c.out.shown.swap = Some(swap);
                return true;
            }
        }
        let menu = c.seen.menu.as_ref();
        let goes = matches!(press.how, How::Drop | How::Outside)
            || own && press.how != How::Middle && menu.is_some_and(takes);
        let Some(thing) = &press.thing else {
            return false;
        };
        if goes && protected(&kept, thing) {
            c.alert_with("This is protected", BAD, "block.note_block.bass");
            return true;
        }
        // Drops do nothing in a dungeon but use the ability of the class.
        let drops = matches!(press.how, How::Drop | How::Outside);
        if goes && c.seen.floor().is_empty() {
            let least = c.num("least") * 1e6;
            let worth = || value::whole(thing, c.facts, c.prices);
            let dear = thing.dear() || thing.rarity() >= Some(4) && !thing.uuid().is_empty();
            if (dear && c.on("rare") || least > 0. && worth() >= least) && !thing.id().is_empty() {
                let verb = if drops { "drop" } else { "give away" };
                let text = format!("Again to {verb} {}", thing.name);
                return !self.sure(c, &format!("{verb} {}", thing.id()), &text);
            }
        }
        let Some(menu) = menu.filter(|_| !own) else {
            return false;
        };
        self.market(c, menu, thing)
    }
}
impl Guard {
    /// True if a price is far from what others pay.
    fn market(&mut self, c: &mut Ctx, menu: &Menu, thing: &Thing) -> bool {
        let far = 1. + c.num("far") / 100.;
        if far <= 1. {
            return false;
        }
        let ask = match &*menu.title {
            "BIN Auction View" if thing.name.starts_with("Buy Item Right Now") => {
                let item = menu.at(13);
                let price = thing.line("Price: ").and_then(text::num);
                item.zip(price).and_then(|(item, price)| {
                    let worth = value::whole(item, c.facts, c.prices);
                    (worth > 0. && price > worth * far).then_some((price, worth, "costs"))
                })
            }
            "Create BIN Auction" if thing.name == "Create BIN Auction" => {
                let item = menu.at(13);
                let price = thing.line("Item price: ").and_then(text::num);
                item.zip(price).and_then(|(item, price)| {
                    let worth = value::whole(item, c.facts, c.prices);
                    (price * far < worth).then_some((price, worth, "sells for"))
                })
            }
            "Confirm Buy Order" | "Confirm Instant Buy" | "Confirm Sell Offer" => {
                let price = thing.line("Price per unit: ").and_then(text::num);
                let item = thing.lore.iter().find_map(|l| Some(l.split_once("x ")?.1));
                let good = item.and_then(|n| c.prices.good(c.facts.find(n)?));
                price.zip(good).and_then(|(price, good)| {
                    let usual = if good.buy > 0. { good.buy } else { good.sell };
                    let bad = if menu.title.contains("Sell") {
                        price * far < good.sell
                    } else {
                        price > usual * far
                    };
                    bad.then_some((price, usual, "is"))
                })
            }
            _ => None,
        };
        let Some((price, worth, verb)) = ask else {
            return false;
        };
        let text = format!("It {verb} {}, others pay {}", short(price), short(worth));
        !self.sure(c, &format!("market {price}"), &text)
    }
}
fn protected(kept: &Value, thing: &Thing) -> bool {
    let id = if thing.uuid().is_empty() {
        thing.id()
    } else {
        thing.uuid().into()
    };
    !id.is_empty() && listed(&kept["things"], &json!(id)).is_some()
}
