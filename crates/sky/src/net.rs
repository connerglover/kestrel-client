//! Gets lists from the internet in the background, only while a plugin that needs them is on
//! and the player is on SkyBlock. Nothing about the player is ever sent. A name that someone looks
//! up goes to Sparrow's own server.
use crate::{
    Settings,
    facts::Facts,
    prices::{self, Good, History, Official, Prices, Sale},
};
use serde_json::Value;
use std::{
    collections::HashMap,
    fs,
    io::{Cursor, Read},
    path::{Path, PathBuf},
    sync::mpsc::{self, Receiver, Sender},
    time::{Duration, SystemTime},
};

const HYPIXEL: &str = "https://api.hypixel.net/v2/skyblock/";
const ITEMS: &str = "https://api.hypixel.net/v2/resources/skyblock/items";
const ELECTION: &str = "https://api.hypixel.net/v2/resources/skyblock/election";
const PACKS: [(&str, &str); 2] = [
    (
        "neu",
        "https://codeload.github.com/NotEnoughUpdates/NotEnoughUpdates-REPO/zip/refs/heads/master",
    ),
    (
        "sh",
        "https://codeload.github.com/SkyHanniStudios/SkyHanni-REPO/zip/refs/heads/main",
    ),
];
/// Sparrow's own server, `server/profiles`. A build without it can't look up players.
const PEOPLE: Option<&str> = option_env!("KESTREL_PROFILES");
pub const PEOPLE_KNOWN: bool = PEOPLE.is_some();
/// The most that one answer may have.
const MOST: u64 = 96 << 20;
/// What people of Skyblocker wrote down about each room of the Catacombs. Only the rooms that the
/// player comes into are looked at, one by one, and it stays on their computer.
const ROOMS: &str = "https://raw.githubusercontent.com/SkyblockerMod/Skyblocker/main/src/main/resources/assets/skyblocker/dungeons/catacombs/";
/// Changes with the shape of the kept file.
const KEPT: &str = "facts-1.json";
const DAY: f64 = 86400.;

/// What to get.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Want {
    Facts,
    Bazaar,
    Items,
    Election,
    Sales,
}
/// Each with the plugins that need it, and how many seconds later it is looked at again.
const ALL: [(Want, &[&str], f64); 5] = [
    (Want::Facts, &[], DAY),
    (Want::Bazaar, PRICED, 120.),
    (Want::Items, PRICED, DAY),
    (
        Want::Election,
        &["sky_hud", "sky_timers", "sky_seasons"],
        1800.,
    ),
    (Want::Sales, PRICED, 3600.),
];
const PRICED: &[&str] = &[
    "sky_prices",
    "sky_bazaar",
    "sky_auctions",
    "sky_coins",
    "sky_slayer",
    "sky_loot",
    "sky_garden",
    "sky_mines",
    "sky_fishing",
    "sky_diana",
    "sky_kuudra",
    "sky_crafts",
    "sky_items",
    "sky_foraging",
    "sky_guard",
    "sky_bosses",
    "sky_pet",
    "sky_profiles",
];

enum New {
    Facts(Box<Facts>),
    Bazaar(HashMap<String, Good>),
    Items(HashMap<String, Official>),
    Election(Value),
    Sales(Vec<Sale>),
    History(History),
    Person(String, Value),
    Room(String, Value),
    Failed(Want),
}
pub struct Net {
    asks: Sender<(Want, HashMap<String, String>)>,
    new: Receiver<New>,
    /// When something was asked for last.
    asked: HashMap<Want, f64>,
    facts: Option<Box<Facts>>,
    /// The bazaar's own names, once the facts are there.
    names: HashMap<String, String>,
    rest: Vec<New>,
    folder: PathBuf,
    send: Sender<New>,
    /// Who was looked up, and when.
    people: HashMap<String, f64>,
    /// The same for rooms of the Catacombs.
    rooms: HashMap<String, f64>,
    /// Not everything could be reached.
    pub failed: bool,
}
impl Net {
    pub fn new(folder: &Path) -> Self {
        let (asks, wanted) = mpsc::channel();
        let (send, new) = mpsc::channel();
        let folder = folder.to_path_buf();
        let (own, back) = (folder.clone(), send.clone());
        // It ends when the other end is gone. Without it, there just are no prices.
        let _ = std::thread::Builder::new()
            .name("kestrel-skyblock".into())
            .spawn(move || {
                work(&folder, &wanted, &send);
            });
        Self {
            asks,
            new,
            asked: HashMap::new(),
            facts: None,
            names: HashMap::new(),
            rest: Vec::new(),
            folder: own,
            send: back,
            people: HashMap::new(),
            rooms: HashMap::new(),
            failed: false,
        }
    }
    /// Ask for what is missing or old.
    pub fn look(&mut self, settings: &Settings, now: f64) {
        for (want, by, pace) in ALL {
            let needed = by.is_empty() && !settings.is_empty()
                || by.iter().any(|p| settings.contains_key(*p));
            let sales = settings.get("sky_prices").and_then(|s| s.get("auctions"));
            let refused = want == Want::Sales && sales == Some(&Value::Bool(false));
            let due = self.asked.get(&want).is_none_or(|at| now - at >= pace);
            // The bazaar's names come with the facts.
            let early =
                want == Want::Bazaar && self.names.is_empty() && self.asked.len() == 1 && now < 20.;
            if needed && !refused && due && !early {
                self.asked.insert(want, now);
                let _ = self.asks.send((want, self.names.clone()));
            }
        }
        while let Ok(new) = self.new.try_recv() {
            match new {
                New::Facts(facts) => {
                    self.names.clone_from(&facts.goods);
                    self.facts = Some(facts);
                }
                New::Failed(want) => {
                    self.failed = true;
                    // Again in a few minutes.
                    self.asked.insert(
                        want,
                        now - ALL.iter().find(|a| a.0 == want).map_or(0., |a| a.2) + 300.,
                    );
                }
                other => self.rest.push(other),
            }
        }
    }
    /// Look at the auction house again before it is due.
    pub fn sales_now(&mut self, now: f64) {
        if self
            .asked
            .get(&Want::Sales)
            .is_some_and(|at| now - at > 60.)
        {
            self.asked.remove(&Want::Sales);
        }
    }
    /// Ask about a player whose name someone typed. The answer is good for hours.
    pub fn person(&mut self, name: &str, now: f64) {
        let Some(server) = PEOPLE else {
            return;
        };
        if self.people.get(name).is_some_and(|at| now - at < 60.) {
            return;
        }
        self.people.insert(name.into(), now);
        let name = name.to_string();
        let url = format!("{server}/v1/player/{name}");
        self.aside(move |web| {
            let all = web.json(&url, &format!("player-{name}.json"));
            New::Person(name, all.unwrap_or(Value::Null))
        });
    }
    /// Ask where the secrets of a room are, by the name of its file such as `1x1/andesite-2`.
    pub fn room(&mut self, name: &str, now: f64) {
        if self.rooms.get(name).is_some_and(|at| now - at < 300.) {
            return;
        }
        self.rooms.insert(name.into(), now);
        let name = name.to_string();
        self.aside(move |web| {
            let plain = format!("{}.json", name.replace('/', "-"));
            let file = web.folder.join("rooms").join(&plain);
            let kept = fs::read(&file).ok().filter(|_| young(&file, 30. * DAY));
            let kept = kept.and_then(|b| serde_json::from_slice(&b).ok());
            let all = kept.or_else(|| {
                let bytes = web.bytes(&format!("{ROOMS}{name}.json"), &plain)?;
                let all = serde_json::from_slice(&bytes).ok()?;
                let _ = fs::create_dir_all(file.parent()?);
                let _ = kestrel_store::write_whole(&file, &bytes);
                Some(all)
            });
            New::Room(name, all.unwrap_or(Value::Null))
        });
    }
    /// The other thread can be busy with the auction house for a while.
    fn aside(&self, work: impl FnOnce(&Web) -> New + Send + 'static) {
        let (send, folder) = (self.send.clone(), self.folder.clone());
        let _ = std::thread::Builder::new()
            .name("kestrel-aside".into())
            .spawn(move || {
                let web = Web {
                    agent: agent(),
                    folder,
                };
                let _ = send.send(work(&web));
            });
    }
    pub fn facts(&mut self) -> Option<Facts> {
        self.facts.take().map(|f| *f)
    }
    pub fn prices(&mut self, to: &mut Prices) {
        let now = clock();
        for new in self.rest.drain(..) {
            self.failed = false;
            match new {
                New::Bazaar(goods) => (to.goods, to.bazaar_at) = (goods, now),
                New::Items(all) => to.official = all,
                New::Election(all) => to.election = all,
                New::Sales(all) => {
                    to.lows.clear();
                    for sale in &all {
                        let low = to.lows.entry(sale.id.clone()).or_insert(sale.price);
                        *low = low.min(sale.price);
                    }
                    (to.sales, to.sales_at) = (all, now);
                }
                New::History(all) => to.history = all,
                New::Person(name, all) => _ = to.people.insert(name, all),
                New::Room(name, all) => _ = to.rooms.insert(name, all),
                New::Facts(_) | New::Failed(_) => {}
            }
        }
    }
}
pub fn clock() -> f64 {
    let since = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH);
    since.map_or(0., |d| d.as_secs_f64())
}

fn agent() -> ureq::Agent {
    let tls = ureq::tls::TlsConfig::builder()
        .provider(ureq::tls::TlsProvider::NativeTls)
        .root_certs(ureq::tls::RootCerts::PlatformVerifier)
        .build();
    ureq::Agent::config_builder()
        .tls_config(tls)
        .https_only(true)
        .max_redirects(2)
        .user_agent("kestrel-client")
        .timeout_global(Some(Duration::from_secs(120)))
        .build()
        .into()
}
struct Web {
    agent: ureq::Agent,
    folder: PathBuf,
}
impl Web {
    /// A file with this name in `made-up` stands in for the internet, for trying things out.
    fn bytes(&self, url: &str, made_up: &str) -> Option<Vec<u8>> {
        let folder = self.folder.join("made-up");
        if folder.is_dir() {
            return fs::read(folder.join(made_up)).ok();
        }
        let mut answer = self.agent.get(url).call().ok()?;
        let mut bytes = Vec::new();
        answer
            .body_mut()
            .as_reader()
            .take(MOST)
            .read_to_end(&mut bytes)
            .ok()?;
        Some(bytes)
    }
    fn json(&self, url: &str, made_up: &str) -> Option<Value> {
        serde_json::from_slice(&self.bytes(url, made_up)?).ok()
    }
}

/// Whether a file was written less than so many seconds ago.
fn young(file: &Path, most: f64) -> bool {
    let at = fs::metadata(file).and_then(|m| m.modified()).ok();
    at.and_then(|t| t.elapsed().ok())
        .is_some_and(|d| d.as_secs_f64() < most)
}

fn work(folder: &Path, wanted: &Receiver<(Want, HashMap<String, String>)>, send: &Sender<New>) {
    let web = Web {
        agent: agent(),
        folder: folder.into(),
    };
    let _ = fs::create_dir_all(folder);
    let kept = fs::read(folder.join("history.json")).unwrap_or_default();
    let mut history: History = serde_json::from_slice(&kept).unwrap_or_default();
    let _ = send.send(New::History(history.clone()));
    while let Ok((want, names)) = wanted.recv() {
        let new = match want {
            Want::Facts => facts(&web, send),
            Want::Bazaar => web
                .json(&format!("{HYPIXEL}bazaar"), "bazaar.json")
                .map(|all| {
                    let goods = prices::bazaar(&all, &names);
                    let all = goods.iter().map(|(id, g)| (&**id, g.buy));
                    remember(&web, &mut history, all);
                    New::Bazaar(goods)
                }),
            Want::Items => web
                .json(ITEMS, "items.json")
                .map(|all| New::Items(prices::official(&all))),
            Want::Election => web.json(ELECTION, "election.json").map(New::Election),
            Want::Sales => sales(&web).map(|all| {
                let mut lows = HashMap::new();
                for sale in &all {
                    let low = lows.entry(&*sale.id).or_insert(sale.price);
                    *low = sale.price.min(*low);
                }
                remember(&web, &mut history, lows.into_iter());
                let _ = send.send(New::History(history.clone()));
                New::Sales(all)
            }),
        };
        if send.send(new.unwrap_or(New::Failed(want))).is_err() {
            return;
        }
    }
}
fn remember<'a>(web: &Web, history: &mut History, all: impl Iterator<Item = (&'a str, f64)>) {
    let day = (clock() / DAY) as u32;
    all.for_each(|(id, price)| history.add(id, day, price));
    let bytes = serde_json::to_vec(history).unwrap_or_default();
    // Without the file, the history begins again with the next game.
    let _ = kestrel_store::write_whole(&web.folder.join("history.json"), &bytes);
}
/// Every page of the auction house, one after the other and not too fast.
fn sales(web: &Web) -> Option<Vec<Sale>> {
    let mut all = Vec::new();
    let mut pages = 1;
    let mut at = 0;
    while at < pages {
        let page = web.json(
            &format!("{HYPIXEL}auctions?page={at}"),
            &format!("auctions-{at}.json"),
        )?;
        pages = page["totalPages"].as_u64()?.min(200);
        all.extend(prices::sales(&page));
        at += 1;
        std::thread::sleep(Duration::from_millis(250));
    }
    Some(all)
}
/// From the last time if that isn't long ago, and else from both collections.
fn facts(web: &Web, send: &Sender<New>) -> Option<New> {
    let file = web.folder.join(KEPT);
    let load = || serde_json::from_slice::<Facts>(&fs::read(&file).ok()?).ok();
    let old = load();
    if young(&file, 3. * DAY)
        && let Some(old) = old
    {
        return Some(New::Facts(Box::new(old.ready())));
    }
    if let Some(old) = old {
        // Good enough until the new ones are there.
        let _ = send.send(New::Facts(Box::new(old.ready())));
    }
    let mut packs = Vec::new();
    for (name, url) in PACKS {
        packs.push((name, Cursor::new(web.bytes(url, &format!("{name}.zip"))?)));
    }
    let new = Facts::read(packs)?;
    let _ = kestrel_store::write_whole(&file, &serde_json::to_vec(&new).ok()?);
    Some(New::Facts(Box::new(new.ready())))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{facts, prices::tests::packed};
    use serde_json::json;
    use std::collections::BTreeMap;

    #[test]
    fn lists_come_once_a_plugin_needs_them() {
        let folder = tempfile::tempdir().unwrap();
        let made_up = folder.path().join("made-up");
        fs::create_dir(&made_up).unwrap();
        let put = |name: &str, all: Value| fs::write(made_up.join(name), all.to_string()).unwrap();
        let item = json!({"internalname": "DIAMOND", "displayname": "Diamond"});
        for name in ["neu", "sh"] {
            let pack = facts::tests::pack(&[("items/DIAMOND", item.clone())]);
            fs::write(made_up.join(format!("{name}.zip")), pack.into_inner()).unwrap();
        }
        put(
            "bazaar.json",
            json!({"products": {"DIAMOND": {"quick_status": {"buyPrice": 8.0}}}}),
        );
        let sale = |price: i32| json!({"bin": true, "starting_bid": price, "item_bytes": packed("HYPERION", 0)});
        put(
            "auctions-0.json",
            json!({"totalPages": 2, "auctions": [sale(9)]}),
        );
        put(
            "auctions-1.json",
            json!({"totalPages": 2, "auctions": [sale(7)]}),
        );

        let mut net = Net::new(folder.path());
        let mut prices = Prices::default();
        net.look(&Settings::new(), 1.);
        assert!(net.asked.is_empty());
        let settings = Settings::from([("sky_prices".into(), BTreeMap::new())]);
        let (mut facts, mut now) = (None, 1.);
        while facts.is_none() || prices.goods.is_empty() || prices.lows.is_empty() {
            now += 1.;
            assert!(now < 200., "It takes too long.");
            net.look(&settings, now);
            facts = facts.or(net.facts());
            net.prices(&mut prices);
            std::thread::sleep(Duration::from_millis(20));
        }
        assert_eq!(facts.unwrap().find("diamond"), Some("DIAMOND"));
        assert_eq!(
            (prices.worth("DIAMOND"), prices.low("HYPERION")),
            (Some(8.), Some(7.))
        );
        // There is no list of items in there, so it is tried again later.
        assert!(prices.official.is_empty() && folder.path().join(KEPT).is_file());
    }
}
