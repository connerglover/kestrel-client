//! What things cost, from Hypixel's public lists. Only the player's own computer asks for them.
use crate::{Thing, text};
use kestrel_store::nbt::Nbt;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use std::{
    collections::{BTreeMap, HashMap},
    io::Read,
};

/// One good in the bazaar.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Good {
    /// What someone gets at once, and what someone pays at once.
    pub sell: f64,
    pub buy: f64,
    /// How many of them change hands in a week, by orders to buy and offers to sell.
    pub sold: f64,
    pub bought: f64,
    /// The best orders and offers: the price, how many, and from how many people.
    pub orders: Vec<[f64; 3]>,
    pub offers: Vec<[f64; 3]>,
}
/// Something in the auction house that can be bought at once.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sale {
    pub id: String,
    pub name: String,
    pub price: f64,
    pub rarity: String,
    /// Its own number, for /viewauction.
    pub uuid: String,
    /// Milliseconds since 1970.
    pub ends: f64,
    pub stars: i32,
    pub level: i32,
}
/// What Hypixel says about an item.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Official {
    pub name: String,
    pub npc: f64,
    pub motes: f64,
    pub rarity: String,
    pub museum: bool,
}
/// Prices of the last days, one for each day.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct History(pub BTreeMap<String, Vec<(u32, f64)>>);
/// Days that stay in there.
const DAYS: u32 = 30;
impl History {
    pub fn add(&mut self, id: &str, day: u32, price: f64) {
        if price <= 0. {
            return;
        }
        let days = self.0.entry(id.into()).or_default();
        match days.last_mut().filter(|d| d.0 == day) {
            // Nearer to the newest than to the first of the day.
            Some(last) => last.1 = (last.1 * 3. + price) / 4.,
            None => days.push((day, price)),
        }
        days.retain(|d| d.0 + DAYS >= day);
    }
    /// In the middle over the last days, once there are at least two.
    pub fn usual(&self, id: &str, days: usize) -> Option<f64> {
        let all = self.0.get(id)?;
        let last = &all[all.len().saturating_sub(days)..];
        (last.len() > 1).then(|| last.iter().map(|d| d.1).sum::<f64>() / last.len() as f64)
    }
}

#[derive(Default)]
pub struct Prices {
    pub goods: HashMap<String, Good>,
    /// The cheapest of each in the auction house.
    pub lows: HashMap<String, f64>,
    pub sales: Vec<Sale>,
    pub official: HashMap<String, Official>,
    pub history: History,
    /// Players that were looked up, by their name in small letters.
    pub people: BTreeMap<String, Value>,
    /// Rooms of the Catacombs by the name of their file.
    pub rooms: BTreeMap<String, Value>,
    /// The mayor and the election, as Hypixel says it.
    pub election: Value,
    /// Things count as much as someone gets for them at once.
    pub quick: bool,
    /// When the lists are from, in seconds since 1970.
    pub bazaar_at: f64,
    pub sales_at: f64,
}
impl Prices {
    pub fn good(&self, id: &str) -> Option<&Good> {
        self.goods.get(id)
    }
    pub fn low(&self, id: &str) -> Option<f64> {
        self.lows.get(id).copied()
    }
    pub fn npc(&self, id: &str) -> f64 {
        self.official.get(id).map_or(0., |o| o.npc)
    }
    pub fn worth(&self, id: &str) -> Option<f64> {
        if id == "SKYBLOCK_COIN" {
            return Some(1.);
        }
        let good = self
            .goods
            .get(id)
            .map(|g| if self.quick { g.sell } else { g.buy });
        let one = good.filter(|n| *n > 0.).or_else(|| self.low(id));
        let npc = self.npc(id);
        match one {
            Some(n) => Some(n.max(npc)),
            None => (npc > 0.).then_some(npc),
        }
    }
    /// What someone has to pay for it.
    pub fn cost(&self, id: &str) -> Option<f64> {
        if id == "SKYBLOCK_COIN" {
            return Some(1.);
        }
        let good = self.goods.get(id).map(|g| g.buy).filter(|n| *n > 0.);
        good.or_else(|| self.low(id))
    }
}

/// The bazaar's answer. `names` has the bazaar's own names for some things.
pub fn bazaar(all: &Value, names: &HashMap<String, String>) -> HashMap<String, Good> {
    let one = |(id, g): (&String, &Value)| {
        let list = |name: &str| -> Vec<[f64; 3]> {
            let list = g[name].as_array().into_iter().flatten();
            let of = |o: &Value, n: &str| o[n].as_f64().unwrap_or(0.);
            list.map(|o| [of(o, "pricePerUnit"), of(o, "amount"), of(o, "orders")])
                .collect()
        };
        let quick = |name: &str| g["quick_status"][name].as_f64().unwrap_or(0.);
        // Hypixel names both lists after what someone else does with them.
        let (orders, offers) = (list("sell_summary"), list("buy_summary"));
        let first = |list: &[[f64; 3]], name: &str| list.first().map_or(quick(name), |o| o[0]);
        let good = Good {
            sell: first(&orders, "sellPrice"),
            buy: first(&offers, "buyPrice"),
            sold: quick("sellMovingWeek"),
            bought: quick("buyMovingWeek"),
            orders,
            offers,
        };
        (names.get(id).cloned().unwrap_or_else(|| ours(id)), good)
    };
    all["products"]
        .as_object()
        .into_iter()
        .flatten()
        .map(one)
        .collect()
}
/// The name that items have, for one of the bazaar's.
fn ours(id: &str) -> String {
    if let Some((name, level)) = id
        .strip_prefix("ENCHANTMENT_")
        .and_then(|e| e.rsplit_once('_'))
    {
        return format!("{name};{level}");
    }
    id.replace(':', "-")
}
pub fn official(all: &Value) -> HashMap<String, Official> {
    let one = |i: &Value| {
        let word = |name: &str| i[name].as_str().unwrap_or("").to_string();
        let new = Official {
            name: text::clean(&word("name")),
            npc: i["npc_sell_price"].as_f64().unwrap_or(0.),
            motes: i["motes_sell_price"].as_f64().unwrap_or(0.),
            rarity: word("tier"),
            museum: i["museum"] == true || i["museum_data"].is_object(),
        };
        Some((i["id"].as_str()?.replace(':', "-"), new))
    };
    all["items"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(one)
        .collect()
}
/// One page of the auction house.
pub fn sales(page: &Value) -> impl Iterator<Item = Sale> {
    let all = page["auctions"].as_array().into_iter().flatten();
    all.filter(|a| a["bin"] == true && a["claimed"] != true)
        .filter_map(sale)
}
fn sale(a: &Value) -> Option<Sale> {
    let word = |name: &str| a[name].as_str().unwrap_or("").to_string();
    let bytes = a["item_bytes"]
        .as_str()
        .or(a["item_bytes"]["data"].as_str())?;
    let data = extra(&unpack(bytes, 1 << 20)?)?;
    let thing = Thing {
        name: text::clean(&word("item_name")),
        data,
        count: 1,
        ..Thing::default()
    };
    let price = a["starting_bid"].as_f64().or(a["price"].as_f64())?;
    Some(Sale {
        id: thing.id(),
        price,
        rarity: word("tier"),
        uuid: word("uuid"),
        ends: a["end"].as_f64().unwrap_or(0.),
        stars: thing.stars(),
        level: thing.pet().map_or(0, |p| p.level),
        name: thing.name,
    })
}
/// Letters that stand for bytes, which are packed once more.
fn unpack(text: &str, most: u64) -> Option<Vec<u8>> {
    let packed = unletter(text)?;
    let mut bytes = Vec::new();
    let read = flate2::read::GzDecoder::new(&packed[..])
        .take(most)
        .read_to_end(&mut bytes);
    read.ok().map(|_| bytes)
}
pub fn unletter(text: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(text.len() * 3 / 4);
    let (mut bits, mut have) = (0u32, 0);
    for b in text.bytes().filter(|b| *b != b'=') {
        let six = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            b'\n' | b'\r' => continue,
            _ => return None,
        };
        bits = bits << 6 | u32::from(six);
        have += 6;
        if have >= 8 {
            have -= 8;
            out.push((bits >> have) as u8);
            bits &= (1 << have) - 1;
        }
    }
    Some(out)
}
/// Everything in a bag, the way Hypixel sends it.
pub fn things(text: &str) -> Option<Vec<Thing>> {
    let bytes = unpack(text, 8 << 20)?;
    let mut nbt = Nbt(&bytes);
    let (kind, _) = nbt.next()??;
    let all = value(&mut nbt, kind, 0)?;
    let one = |i: &Value| {
        let (tag, show) = (&i["tag"], &i["tag"]["display"]);
        let lore = show["Lore"].as_array().into_iter().flatten();
        Thing {
            name: text::clean(show["Name"].as_str().unwrap_or("")),
            lore: { lore.filter_map(Value::as_str) }
                .map(text::clean)
                .collect(),
            count: i["Count"].as_i64().unwrap_or(1) as i32,
            data: tag["ExtraAttributes"].clone(),
            ..Thing::default()
        }
    };
    let all = all["i"].as_array()?.iter().filter(|i| i["tag"].is_object());
    Some(all.map(one).collect())
}
/// What SkyBlock keeps on the first item in there.
fn extra(bytes: &[u8]) -> Option<Value> {
    let mut nbt = Nbt(bytes);
    let (kind, _) = nbt.next()??;
    find(&mut nbt, kind, 0)?
}
/// Look for `ExtraAttributes` in all that lies deeper.
fn find(nbt: &mut Nbt, kind: u8, depth: usize) -> Option<Option<Value>> {
    if depth > 16 {
        return None;
    }
    match kind {
        10 => {
            while let Some((kind, name)) = nbt.next()? {
                if name == b"ExtraAttributes" || name == b"minecraft:custom_data" {
                    return Some(Some(value(nbt, kind, 0)?));
                }
                if let Some(found) = find(nbt, kind, depth + 1)? {
                    return Some(Some(found));
                }
            }
            Some(None)
        }
        9 => {
            let (kind, count) = (nbt.take(1)?[0], nbt.number(4)?);
            for _ in 0..count.max(0) {
                if let Some(found) = find(nbt, kind, depth + 1)? {
                    return Some(Some(found));
                }
            }
            Some(None)
        }
        _ => nbt.skip(kind, 0).map(|()| None),
    }
}
pub fn value(nbt: &mut Nbt, kind: u8, depth: usize) -> Option<Value> {
    if depth > 16 {
        return None;
    }
    Some(match kind {
        1 => json!(nbt.number(1)?),
        2 => json!(nbt.number(2)?),
        3 => json!(nbt.number(4)?),
        4 => json!(nbt.number(8)?),
        5 => json!(f32::from_bits(nbt.number(4)? as u32)),
        6 => json!(f64::from_bits(nbt.number(8)? as u64)),
        8 => json!(String::from_utf8_lossy(nbt.text()?)),
        9 => {
            let (kind, count) = (nbt.take(1)?[0], nbt.number(4)?);
            let mut all = Vec::new();
            for _ in 0..count.max(0) {
                all.push(value(nbt, kind, depth + 1)?);
            }
            Value::Array(all)
        }
        10 => {
            let mut all = Map::new();
            while let Some((kind, name)) = nbt.next()? {
                let name = String::from_utf8_lossy(name).into_owned();
                all.insert(name, value(nbt, kind, depth + 1)?);
            }
            Value::Object(all)
        }
        _ => {
            nbt.skip(kind, 0)?;
            Value::Null
        }
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::io::Write;

    fn letters(bytes: &[u8]) -> String {
        const ALL: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let mut out = String::new();
        for three in bytes.chunks(3) {
            let mut bits = [0; 3];
            bits[..three.len()].copy_from_slice(three);
            let bits = u32::from_be_bytes([0, bits[0], bits[1], bits[2]]);
            for i in 0..4 {
                let six = bits >> (18 - i * 6) & 63;
                out.push(if i <= three.len() {
                    ALL[six as usize] as char
                } else {
                    '='
                });
            }
        }
        out
    }
    fn text(out: &mut Vec<u8>, text: &str) {
        out.extend((text.len() as u16).to_be_bytes());
        out.extend(text.as_bytes());
    }
    /// An item with this name and so many stars, the way the auction house sends it.
    pub fn packed(id: &str, stars: i32) -> String {
        let mut n = vec![10, 0, 0, 9];
        text(&mut n, "i");
        n.extend([10, 0, 0, 0, 1, 1]);
        text(&mut n, "Count");
        n.extend([1, 10]);
        text(&mut n, "tag");
        n.push(10);
        text(&mut n, "ExtraAttributes");
        n.push(3);
        text(&mut n, "upgrade_level");
        n.extend(stars.to_be_bytes());
        n.push(8);
        text(&mut n, "id");
        text(&mut n, id);
        n.extend([0, 0, 0, 0]);
        let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
        gz.write_all(&n).unwrap();
        letters(&gz.finish().unwrap())
    }

    #[test]
    fn the_bazaar_and_auctions_become_prices() {
        let all = json!({"products": {
            "ENCHANTED_DIAMOND": {
                "sell_summary": [{"amount": 5, "pricePerUnit": 1500.0, "orders": 1}],
                "buy_summary": [{"amount": 9, "pricePerUnit": 1700.5, "orders": 2}],
                "quick_status": {"sellMovingWeek": 70, "buyMovingWeek": 80}},
            "INK_SACK:3": {"quick_status": {"sellPrice": 2.0, "buyPrice": 3.0}},
            "ENCHANTMENT_ULTIMATE_WISE_5": {"quick_status": {"sellPrice": 9.0}},
            "SHARD_X": {"quick_status": {"buyPrice": 4.0}},
        }});
        let names = HashMap::from([("SHARD_X".to_string(), "ATTRIBUTE_SHARD_X;1".to_string())]);
        let mut prices = Prices {
            goods: bazaar(&all, &names),
            ..Prices::default()
        };
        let good = prices.good("ENCHANTED_DIAMOND").unwrap();
        assert_eq!((good.sell, good.buy, good.sold), (1500., 1700.5, 70.));
        assert_eq!(good.offers, [[1700.5, 9., 2.]]);
        assert_eq!(prices.good("INK_SACK-3").unwrap().buy, 3.);
        assert_eq!(prices.good("ULTIMATE_WISE;5").unwrap().sell, 9.);
        assert_eq!(prices.worth("ATTRIBUTE_SHARD_X;1"), Some(4.));
        prices.quick = true;
        assert_eq!(prices.worth("ENCHANTED_DIAMOND"), Some(1500.));

        let page = json!({"auctions": [
            {"bin": true, "item_name": "Hyperion ✪✪", "starting_bid": 9e8, "item_bytes": packed("HYPERION", 2), "uuid": "abc", "tier": "LEGENDARY"},
            {"bin": false, "item_name": "Bid", "starting_bid": 1, "item_bytes": packed("HYPERION", 0)},
            {"bin": true, "item_name": "Broken", "starting_bid": 1, "item_bytes": "!!"},
        ]});
        let all: Vec<_> = sales(&page).collect();
        assert_eq!(all.len(), 1);
        assert_eq!(
            (&*all[0].id, all[0].stars, all[0].price),
            ("HYPERION", 2, 9e8)
        );

        let items =
            json!({"items": [{"id": "INK_SACK:3", "name": "Cocoa", "npc_sell_price": 3.5}]});
        prices.official = official(&items);
        assert_eq!(prices.worth("INK_SACK-3"), Some(3.5));
        assert_eq!(
            (prices.worth("NOTHING"), prices.worth("SKYBLOCK_COIN")),
            (None, Some(1.))
        );
    }

    #[test]
    fn a_history_has_one_price_for_each_day() {
        let mut all = History::default();
        all.add("A", 100, 10.);
        assert_eq!(all.usual("A", 3), None);
        all.add("A", 100, 14.);
        all.add("A", 101, 20.);
        assert_eq!(all.0["A"], [(100, 11.), (101, 20.)]);
        assert_eq!(all.usual("A", 3), Some(15.5));
        all.add("A", 131, 30.);
        assert_eq!(all.0["A"].len(), 2);
    }
}
