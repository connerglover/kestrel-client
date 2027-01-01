//! Online Play: friends, parties and looks through Sparrow's own server. Until the player turns it
//! on, no connection is made and nothing is asked. What it says stands in `talk`.
mod link;
pub mod talk;

use kestrel_store::cosmetics;
use link::{Did, Link};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::{BTreeSet, HashMap, HashSet},
    path::{Path, PathBuf},
};
use talk::{Ask, Friend, Look, Person, Tell};

/// Where Sparrow's server is. A build without it has nowhere to go.
const ADDRESS: Option<&str> = option_env!("KESTREL_ONLINE");
/// How long a message and a question stay, in seconds.
const SAID: f64 = 6.;
const INVITE: f64 = 45.;

/// How long an emote goes on, in seconds.
fn long(emote: &str) -> f64 {
    match emote {
        "sit" => 10.,
        "dance" => 8.,
        _ => cosmetics::get(emote).map_or(3., |c| c.seconds()),
    }
}
/// What stays on this computer.
#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
struct Kept {
    on: bool,
    /// Friends see that the player is online.
    seen: bool,
    /// Friends see on which server.
    place: bool,
    /// Show the looks of others.
    show: bool,
    /// Anyone may ask to be friends.
    open: bool,
    /// Players around see Sparrow's icon by the name.
    icon: bool,
}
impl Default for Kept {
    fn default() -> Self {
        Self {
            on: false,
            seen: true,
            place: false,
            show: true,
            open: true,
            icon: true,
        }
    }
}
#[derive(Clone, Copy, PartialEq)]
enum State {
    Off,
    /// Looking for the server, or asking Mojang.
    Asks,
    On,
    /// Tries again by itself.
    Lost,
}
/// Somebody of the party joined a server.
struct Went {
    name: String,
    address: String,
    until: f64,
}
pub struct Online {
    file: PathBuf,
    address: Option<String>,
    kept: Kept,
    link: Option<Link>,
    state: State,
    why: String,
    you: Option<Person>,
    look: Look,
    /// What belongs to the player, and whether the server just said so.
    owned: (Vec<String>, bool),
    friends: Vec<Friend>,
    asks: Vec<Person>,
    blocked: Vec<Person>,
    party: Vec<Person>,
    invites: Vec<Person>,
    went: Option<Went>,
    said: (String, f64),
    /// Of others, by key.
    looks: HashMap<String, Look>,
    /// Who is on Sparrow right now and lets others see it.
    icons: HashSet<String>,
    emotes: HashMap<String, (String, f64)>,
    keys: HashMap<String, String>,
    near: BTreeSet<String>,
    asked: f64,
    /// Where the player is, or nothing.
    server: String,
    join: Option<String>,
    now: f64,
    new: bool,
}

impl Online {
    pub fn new(folder: &Path) -> Self {
        // Another server only for tests on this computer.
        let own = std::env::var("KESTREL_ONLINE").ok();
        let own = own.filter(|a| a.starts_with("ws://127.0.0.1:"));
        let built = ADDRESS.filter(|a| a.starts_with("wss://"));
        Self::with(folder, own.or(built.map(Into::into)))
    }
    pub fn with(folder: &Path, address: Option<String>) -> Self {
        let file = folder.join("online.json");
        let kept = std::fs::read(&file).ok();
        let kept: Kept = kept
            .and_then(|k| serde_json::from_slice(&k).ok())
            .unwrap_or_default();
        Self {
            file,
            address,
            kept,
            link: None,
            state: State::Off,
            why: String::new(),
            you: None,
            look: Look::default(),
            owned: Default::default(),
            friends: Vec::new(),
            asks: Vec::new(),
            blocked: Vec::new(),
            party: Vec::new(),
            invites: Vec::new(),
            went: None,
            said: Default::default(),
            looks: HashMap::new(),
            icons: HashSet::new(),
            emotes: HashMap::new(),
            keys: HashMap::new(),
            near: BTreeSet::new(),
            asked: f64::NEG_INFINITY,
            server: String::new(),
            join: None,
            now: 0.,
            new: true,
        }
    }
    fn keep(&mut self) {
        self.new = true;
        let bytes = serde_json::to_vec_pretty(&self.kept).unwrap_or_default();
        if let Err(e) = kestrel_store::write_whole(&self.file, &bytes) {
            self.say(format!("Sparrow could not remember this. {e}"));
        }
    }
    fn say(&mut self, text: String) {
        (self.said, self.new) = ((text, self.now + SAID), true);
    }
    fn send(&self, ask: Ask) {
        if let Some(l) = self.link.as_ref().filter(|_| self.state == State::On) {
            l.send(ask);
        }
    }
    fn forget(&mut self) {
        self.link = None;
        self.state = State::Off;
        (self.you, self.look) = (None, Look::default());
        self.friends.clear();
        self.asks.clear();
        self.blocked.clear();
        self.party.clear();
        self.invites.clear();
        self.looks.clear();
        self.icons.clear();
        self.emotes.clear();
        self.near.clear();
        (self.went, self.join, self.new) = (None, None, true);
    }

    /// With every frame: who plays, and whether they are signed in to Minecraft.
    pub fn tick(&mut self, now: f64, name: &str, signed_in: bool) -> bool {
        self.now = now;
        if !self.kept.on || self.address.is_none() {
            if self.link.is_some() {
                self.forget();
            }
            return std::mem::take(&mut self.new);
        }
        // Another account is another player.
        if self.link.as_ref().is_some_and(|l| l.name != name) {
            self.forget();
        }
        if !signed_in || !talk::is_name(name) {
            if self.link.is_some() {
                self.forget();
            }
            let why = "Sign in with Microsoft first. Then Mojang can say who you are.";
            if self.why != why {
                (self.why, self.new) = (why.into(), true);
            }
            return std::mem::take(&mut self.new);
        }
        if self.link.is_none()
            && let Some(address) = &self.address
        {
            let shows = (self.kept.seen, self.kept.open, self.kept.icon);
            self.link = Some(Link::new(address, name, shows));
            (self.state, self.new) = (State::Asks, true);
            self.why.clear();
        }
        while let Some(did) = self.link.as_ref().and_then(Link::next) {
            self.new = true;
            match did {
                Did::Join(hash) => {
                    (self.state, self.join) = (State::Asks, Some(hash));
                }
                Did::Lost(why) => {
                    (self.state, self.why) = (State::Lost, why);
                    self.looks.clear();
                    self.icons.clear();
                    self.near.clear();
                }
                Did::Heard(tell) => self.hear(tell),
            }
        }
        let count = self.emotes.len();
        self.emotes.retain(|_, e| e.1 > now);
        self.new |= count != self.emotes.len();
        if self.went.as_ref().is_some_and(|w| w.until < now) {
            (self.went, self.new) = (None, true);
        }
        if !self.said.0.is_empty() && self.said.1 < now {
            self.said.0.clear();
            self.new = true;
        }
        std::mem::take(&mut self.new)
    }
    /// What Mojang should be told, once. Sparrow answers with `joined`. The sign-in itself stays with
    /// the game: neither this nor the server ever sees it.
    pub fn join(&mut self) -> Option<String> {
        self.join.take()
    }
    pub fn joined(&mut self, well: bool) {
        if let Some(l) = &self.link {
            l.joined(well);
        }
    }

    /// What this computer remembers, until the server says more.
    pub fn owns(&mut self, items: Vec<String>) {
        (self.owned, self.new) = ((items, false), true);
    }
    /// What the server just said that belongs to the player, once.
    pub fn bought(&mut self) -> Option<Vec<String>> {
        std::mem::take(&mut self.owned.1).then(|| self.owned.0.clone())
    }

    fn hear(&mut self, tell: Tell) {
        match tell {
            Tell::Hello { .. } => {}
            Tell::In { you, look } => {
                self.keys.insert(you.id.clone(), talk::key(&you.id));
                (self.you, self.look, self.state) = (Some(you), look, State::On);
                self.why.clear();
                self.place();
            }
            Tell::Owned { items } => {
                let look = std::mem::take(&mut self.look);
                self.look = look.without_others(Some(&items));
                self.owned = (items, true);
            }
            Tell::People {
                friends,
                asks,
                blocked,
            } => {
                (self.friends, self.asks, self.blocked) = (friends, asks, blocked);
                // Those who can do something now come first.
                self.friends
                    .sort_by_key(|f| (!f.online, f.name.to_lowercase()));
            }
            Tell::Party { members, invites } => {
                (self.party, self.invites) = (members, invites);
            }
            Tell::Went { name, address } => {
                if talk::is_public(&address) && talk::is_name(&name) && address != self.server {
                    let until = self.now + INVITE;
                    self.went = Some(Went {
                        name,
                        address,
                        until,
                    });
                }
            }
            Tell::Looks { all } => {
                for (key, look) in all {
                    let look = look.without_others(None);
                    if look != Look::default() {
                        self.looks.insert(key, look);
                    } else {
                        self.looks.remove(&key);
                    }
                }
            }
            Tell::Icons { all } => {
                for (key, has) in all {
                    if has {
                        self.icons.insert(key);
                    } else {
                        self.icons.remove(&key);
                    }
                }
            }
            Tell::Emote { key, name } => {
                if talk::is_emote(&name, None) {
                    let until = self.now + long(&name);
                    self.emotes.insert(key, (name, until));
                }
            }
            Tell::Note { what, name } => {
                if talk::is_name(&name) {
                    self.say(match &*what {
                        "asked" => {
                            format!("{name} gets asked, if they use Online Play and allow it.")
                        }
                        "invited" => format!("{name} is invited to your party."),
                        _ => return,
                    });
                }
            }
            Tell::Deleted => {
                self.forget();
                self.kept.on = false;
                self.keep();
                self.say("Everything about you on the server is deleted.".into());
            }
            Tell::Bye { why } => self.why = why,
        }
    }

    /// The player is on this server now, or in a world of their own. It leaves the computer only
    /// for friends who may see it, or for the party.
    pub fn at(&mut self, server: &str) {
        if self.server == server {
            return;
        }
        self.server = server.into();
        self.place();
        if self.party.len() > 1 && talk::is_public(server) {
            self.send(Ask::Went {
                address: server.into(),
            });
        }
        if self.went.as_ref().is_some_and(|w| w.address == server) {
            (self.went, self.new) = (None, true);
        }
    }
    fn place(&self) {
        let public = self.kept.place && talk::is_public(&self.server);
        let address = if public { &self.server } else { "" };
        self.send(Ask::Place {
            address: address.into(),
        });
    }
    fn key(&mut self, id: &str) -> String {
        let new = || talk::key(id);
        self.keys.entry(id.into()).or_insert_with(new).clone()
    }
    /// The IDs of the players around, now and then.
    pub fn near(&mut self, ids: &[String]) {
        if self.state != State::On || !self.kept.show {
            return;
        }
        if self.keys.len() > 4096 {
            self.keys.clear();
        }
        let mut starts = BTreeSet::new();
        for id in ids.iter().take(talk::NEAR) {
            starts.insert(self.key(id)[..talk::START].to_string());
        }
        // Whoever was near may come back, so asking less can wait. A full lobby comes one by one,
        // and the server closes on whoever asks too often.
        let since = self.now - self.asked;
        if !starts.is_subset(&self.near) && since > 0.5 || since > 30. && starts != self.near {
            self.asked = self.now;
            self.looks.retain(|k, _| starts.contains(&k[..talk::START]));
            self.icons.retain(|k| starts.contains(&k[..talk::START]));
            self.near = starts.clone();
            let starts = starts.into_iter().collect();
            self.send(Ask::Near { starts });
        }
    }
    /// What this player wears, and the emote they do with how long it goes on already.
    pub fn look(&mut self, id: &str) -> Option<(Look, Option<(String, f64)>)> {
        if self.state != State::On || !self.kept.show && !self.is_me(id) {
            return None;
        }
        let key = self.key(id);
        let look = if self.is_me(id) {
            Some(&self.look)
        } else {
            self.looks.get(&key)
        };
        let emote = self.emotes.get(&key);
        let emote = emote.map(|e| (e.0.clone(), long(&e.0) - (e.1 - self.now)));
        let look = look.cloned().unwrap_or_default();
        (look != Look::default() || emote.is_some()).then_some((look, emote))
    }
    /// Whether Sparrow's icon belongs by this player's name.
    pub fn icon(&mut self, id: &str) -> bool {
        if self.state != State::On {
            return false;
        }
        let key = self.key(id);
        if self.is_me(id) {
            self.kept.icon
        } else {
            self.icons.contains(&key)
        }
    }
    /// What the player wears, wherever they are.
    pub fn mine(&mut self) -> Option<(Look, Option<(String, f64)>)> {
        let id = self.you.as_ref()?.id.clone();
        self.look(&id)
    }
    /// Whether this build knows a server.
    pub fn there(&self) -> bool {
        self.address.is_some()
    }
    fn is_me(&self, id: &str) -> bool {
        self.you.as_ref().is_some_and(|y| y.id == id)
    }
    pub fn on(&self) -> bool {
        self.state == State::On
    }

    /// A button. Answers a server to join.
    pub fn press(&mut self, what: &str, which: &str) -> Option<String> {
        let id = || which.to_string();
        self.new = true;
        match what {
            "on" => {
                self.kept.on = !self.kept.on;
                self.why.clear();
                self.said.0.clear();
                self.keep();
            }
            "seen" | "place" | "show" | "open" | "icon" => {
                let k = &mut self.kept;
                let one = match what {
                    "seen" => &mut k.seen,
                    "place" => &mut k.place,
                    "show" => &mut k.show,
                    "icon" => &mut k.icon,
                    _ => &mut k.open,
                };
                *one = !*one;
                let shows = (k.seen, k.open, k.icon);
                if let Some(l) = &self.link {
                    l.shows(shows);
                }
                match what {
                    "place" => self.place(),
                    "show" => {
                        self.looks.clear();
                        self.icons.clear();
                        self.near.clear();
                        if !self.kept.show {
                            self.send(Ask::Near { starts: Vec::new() });
                        }
                    }
                    _ => self.send(Ask::Shows {
                        seen: shows.0,
                        open: shows.1,
                        icon: shows.2,
                    }),
                }
                self.keep();
            }
            "cape" | "hat" | "wings" | "shoulder" | "companion" => {
                let mut look = self.look.clone();
                if let Some(one) = look.part(what) {
                    *one = if *one == which { String::new() } else { id() };
                }
                if self.on() && look.clone().without_others(Some(&self.owned.0)) == look {
                    self.look = look.clone();
                    self.send(Ask::Wear(look));
                }
            }
            "emote" => {
                if let Some(y) = self.you.clone().filter(|_| self.on())
                    && talk::is_emote(which, Some(&self.owned.0))
                {
                    let key = self.key(&y.id);
                    self.emotes.insert(key, (id(), self.now + long(which)));
                    self.send(Ask::Emote { name: id() });
                }
            }
            "befriend" => {
                if talk::is_name(which) {
                    self.send(Ask::Befriend { name: id() });
                } else {
                    self.say("Names have up to 16 letters, numbers and lines like _.".into());
                }
            }
            "accept" => self.send(Ask::Accept { id: id() }),
            "refuse" => self.send(Ask::Refuse { id: id() }),
            "part" => self.send(Ask::Part { id: id() }),
            "block" => self.send(Ask::Block { id: id() }),
            "unblock" => self.send(Ask::Unblock { id: id() }),
            "invite" => self.send(Ask::Invite { id: id() }),
            "come" => self.send(Ask::Come { id: id() }),
            "stay" => self.send(Ask::Stay { id: id() }),
            "remove" => self.send(Ask::Remove { id: id() }),
            "leave" => self.send(Ask::Leave),
            "delete" => self.send(Ask::Delete),
            "follow" => return self.went.take().map(|w| w.address),
            "not_now" => self.went = None,
            _ => {}
        }
        None
    }

    /// For the picture of the running game: the party, and somebody to follow.
    pub fn hud(&self) -> Value {
        if self.state != State::On
            || self.party.len() < 2 && self.went.is_none() && self.invites.is_empty()
        {
            return Value::Null;
        }
        let all = self.data();
        json!({"party": all["party"], "went": all["went"], "invite": self.invites.first().map(|p| &p.name)})
    }
    /// For the theme.
    pub fn data(&self) -> Value {
        let k = &self.kept;
        let me = self.you.as_ref();
        let in_party = |id: &str| self.party.iter().any(|p| p.id == id);
        json!({
            // Without an address the page says so.
            "there": self.address.is_some(),
            "state": match self.state {
                State::Off => if k.on { "asks" } else { "off" },
                State::Asks => "asks",
                State::On => "on",
                State::Lost => "lost",
            },
            "why": self.why,
            "said": self.said.0,
            "me": me.map(|y| &y.name),
            "seen": k.seen, "place": k.place, "show": k.show, "open": k.open, "icon": k.icon,
            "look": self.look,
            // Of the store, what the player can use. Pictures have the name of the item.
            "own": cosmetics::all().iter().filter(|c| c.is_of(&self.owned.0))
                .map(|c| json!({"id": c.id, "name": c.name, "kind": c.kind})).collect::<Value>(),
            "friends": self.friends.iter().map(|f| json!({
                "id": f.id, "name": f.name, "online": f.online, "party": f.party,
                "place": place(&f.place), "with": in_party(&f.id),
            })).collect::<Value>(),
            "asks": self.asks, "blocked": self.blocked, "invites": self.invites,
            "party": self.party.iter().map(|p| json!({
                "id": p.id, "name": p.name, "own": me == Some(p),
            })).collect::<Value>(),
            "leads": self.party.first() == me && me.is_some(),
            "went": self.went.as_ref().map(|w| json!({"name": w.name, "place": place(&w.address)})),
        })
    }
}
/// A server's address as people call it.
fn place(address: &str) -> &str {
    let host = address.split(':').next().unwrap_or_default().to_lowercase();
    if host == "hypixel.net" || host.ends_with(".hypixel.net") {
        "Hypixel"
    } else {
        address
    }
}
