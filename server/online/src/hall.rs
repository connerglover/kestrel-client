//! Who is here and who knows whom. No sockets and no files, so that tests can see all of it.
use kestrel_online::talk::*;
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet, HashMap, HashSet},
    sync::mpsc::SyncSender,
    time::{Duration, Instant},
};

const FRIENDS: usize = 200;
const ASKS: usize = 50;
const BLOCKED: usize = 500;
const INVITE: Duration = Duration::from_secs(300);
/// Somebody whose connection broke keeps their place in the party this long.
const BACK: Duration = Duration::from_secs(60);

/// All that is ever kept about someone, by their Minecraft ID.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Kept {
    pub name: String,
    pub friends: BTreeSet<String>,
    /// Those who asked to be friends.
    pub asks: BTreeSet<String>,
    pub blocked: BTreeSet<String>,
    pub look: Look,
    /// Whether anyone may ask.
    pub open: bool,
}
/// Only in memory, and only while they are connected.
struct Here {
    session: u64,
    tell: SyncSender<Tell>,
    seen: bool,
    /// Players around see Sparrow's icon by the name.
    icon: bool,
    place: String,
    near: HashSet<String>,
    emoted: Option<Instant>,
}
struct Party {
    /// The first one leads.
    members: Vec<String>,
    invited: Vec<(String, String, Instant)>,
}
#[derive(Default)]
pub struct Hall {
    pub all: BTreeMap<String, Kept>,
    /// What the store sold, by Minecraft ID. It stays when somebody deletes the rest.
    pub owned: BTreeMap<String, Vec<String>>,
    names: HashMap<String, String>,
    keys: BTreeMap<String, String>,
    here: HashMap<String, Here>,
    gone: HashMap<String, Instant>,
    parties: Vec<Party>,
    sessions: u64,
    /// Something changed that has to be written down.
    pub new: bool,
}
impl Hall {
    pub fn new(all: BTreeMap<String, Kept>, owned: BTreeMap<String, Vec<String>>) -> Self {
        let names = all
            .iter()
            .map(|(id, k)| (k.name.to_lowercase(), id.clone()));
        Self {
            names: names.collect(),
            keys: all.keys().map(|id| (key(id), id.clone())).collect(),
            all,
            owned,
            ..Self::default()
        }
    }
    fn tell(&mut self, to: &str, what: Tell) {
        if let Some(h) = self.here.get(to)
            && h.tell.try_send(what).is_err()
        {
            // Too slow or gone. Dropping its end closes the connection.
            self.lose(to);
        }
    }
    fn lose(&mut self, id: &str) {
        if self.here.remove(id).is_some_and(|h| h.icon) {
            self.icon(id, false);
        }
    }
    /// Players around learn of a change. Nothing is said about somebody who hides it.
    fn icon(&mut self, id: &str, has: bool) {
        let key = key(id);
        for to in self.around(&key) {
            let all = [(key.clone(), has)].into();
            self.tell(&to, Tell::Icons { all });
        }
    }
    fn note(&mut self, to: &str, what: &str, name: &str) {
        let (what, name) = (what.into(), name.into());
        self.tell(to, Tell::Note { what, name });
    }
    fn person(&self, id: &str) -> Person {
        Person {
            id: id.into(),
            name: self.all.get(id).map_or("", |k| &k.name).into(),
        }
    }
    fn party(&self, id: &str) -> Option<usize> {
        let has = |p: &Party| p.members.iter().any(|m| m == id);
        self.parties.iter().position(has)
    }
    fn people(&mut self, to: &str) {
        let Some(me) = self.all.get(to) else { return };
        let friend = |id: &String| {
            let here = self.here.get(id).filter(|h| h.seen);
            Friend {
                id: id.clone(),
                name: self.person(id).name,
                online: here.is_some(),
                party: here.is_some() && self.party(id).is_some(),
                place: here.map_or("", |h| &h.place).into(),
            }
        };
        let list = |ids: &BTreeSet<String>| ids.iter().map(|id| self.person(id)).collect();
        let all = Tell::People {
            friends: me.friends.iter().map(friend).collect(),
            asks: list(&me.asks),
            blocked: list(&me.blocked),
        };
        self.tell(to, all);
    }
    /// Something about this one changed that friends see.
    fn show(&mut self, id: &str) {
        let friends = self.all.get(id).map(|k| k.friends.clone());
        for f in friends.into_iter().flatten() {
            self.people(&f);
        }
    }
    fn tell_party(&mut self, id: &str) {
        let members = self.party(id).map(|p| self.parties[p].members.clone());
        let invites = self.parties.iter().flat_map(|p| &p.invited);
        let invites = invites.filter(|i| i.0 == id).map(|i| self.person(&i.1));
        let all = Tell::Party {
            members: members.iter().flatten().map(|m| self.person(m)).collect(),
            invites: invites.collect(),
        };
        self.tell(id, all);
    }
    fn tell_all_party(&mut self, members: &[String]) {
        for m in members {
            self.tell_party(m);
            self.show(m);
        }
    }

    /// Somebody whom Mojang confirmed. Answers the number of this connection.
    pub fn enter(
        &mut self,
        id: &str,
        name: &str,
        (seen, open, icon): (bool, bool, bool),
        tell: SyncSender<Tell>,
    ) -> u64 {
        self.sessions += 1;
        let low = name.to_lowercase();
        let me = self.all.entry(id.into()).or_default();
        if me.name != name || me.open != open {
            let old = std::mem::replace(&mut me.name, name.into()).to_lowercase();
            me.open = open;
            self.new = true;
            if self.names.get(&old).is_some_and(|i| i == id) {
                self.names.remove(&old);
            }
        }
        let look = me.look.clone();
        // Somebody else may have had this name before.
        self.names.insert(low, id.into());
        self.keys.insert(key(id), id.into());
        let here = Here {
            session: self.sessions,
            tell,
            seen,
            icon,
            place: String::new(),
            near: HashSet::new(),
            emoted: None,
        };
        // Whoever was connected as this player until now is not any more.
        let old = self.here.insert(id.into(), here);
        if old.is_some_and(|h| h.icon) != icon {
            self.icon(id, icon);
        }
        self.gone.remove(id);
        let you = self.person(id);
        self.tell(id, Tell::In { you, look });
        let items = self.bought(id).to_vec();
        self.tell(id, Tell::Owned { items });
        self.people(id);
        self.tell_party(id);
        self.show(id);
        self.sessions
    }
    fn bought(&self, id: &str) -> &[String] {
        self.owned.get(id).map_or(&[], |o| o)
    }
    /// The store says what belongs to this player now, which is less after a refund.
    pub fn owns(&mut self, id: &str, items: Vec<String>) {
        self.new = true;
        if let Some(k) = self.all.get_mut(id) {
            let look = k.look.clone().without_others(Some(&items));
            if look != k.look {
                k.look = look.clone();
                self.wears(id, look);
            }
        }
        let tell = Tell::Owned {
            items: items.clone(),
        };
        self.tell(id, tell);
        if items.is_empty() {
            self.owned.remove(id);
        } else {
            self.owned.insert(id.into(), items);
        }
    }
    pub fn go(&mut self, id: &str, session: u64, now: Instant) {
        if self.here.get(id).is_none_or(|h| h.session == session) {
            self.lose(id);
            self.gone.insert(id.into(), now);
            self.show(id);
        }
    }
    /// Every second or so.
    pub fn sweep(&mut self, now: Instant) {
        let late = |at: &Instant, much| now.duration_since(*at) > much;
        let gone = self.gone.extract_if(|_, at| late(at, BACK));
        for (id, _) in gone.collect::<Vec<_>>() {
            self.leave(&id);
        }
        let mut old = Vec::new();
        for p in &mut self.parties {
            old.extend(p.invited.extract_if(.., |i| late(&i.2, INVITE)));
        }
        self.parties
            .retain(|p| p.members.len() + p.invited.len() > 1);
        for (id, ..) in old {
            self.tell_party(&id);
        }
    }
    fn leave(&mut self, id: &str) {
        let Some(p) = self.party(id) else { return };
        let party = &mut self.parties[p];
        party.members.retain(|m| m != id);
        let gone: Vec<_> = party.invited.extract_if(.., |i| i.1 == id).collect();
        let left = party.members.clone();
        if left.len() + party.invited.len() < 2 {
            self.parties.remove(p);
        }
        for (to, ..) in gone {
            self.tell_party(&to);
        }
        self.tell_all_party(&left);
        self.tell_party(id);
        self.show(id);
    }
    fn mine(&mut self, id: &str) -> &mut Kept {
        self.new = true;
        self.all.entry(id.into()).or_default()
    }
    fn befriend(&mut self, a: &str, b: &str) {
        for (x, y) in [(a, b), (b, a)] {
            let k = self.mine(x);
            k.asks.remove(y);
            k.friends.insert(y.into());
        }
        self.people(a);
        self.people(b);
    }
    fn part(&mut self, a: &str, b: &str) {
        for (x, y) in [(a, b), (b, a)] {
            if let Some(k) = self.all.get_mut(x) {
                self.new |= k.friends.remove(y);
            }
        }
        self.people(a);
        self.people(b);
    }
    fn friends(&self, a: &str, b: &str) -> bool {
        self.all.get(a).is_some_and(|k| k.friends.contains(b))
    }
    /// Those who may have this player around.
    fn around(&self, key: &str) -> Vec<String> {
        // shortcut: looks at everybody who is online, fine for some thousand players
        let all = self.here.iter();
        all.filter(|(_, h)| h.near.contains(&key[..START]))
            .map(|(id, _)| id.clone())
            .collect()
    }

    pub fn hear(&mut self, me: &str, ask: Ask, now: Instant) {
        if !self.here.contains_key(me) {
            return;
        }
        match ask {
            // Only once, and before the hall.
            Ask::Login { .. } | Ask::Owns { .. } => {}
            Ask::Shows { seen, open, icon } => {
                if self.mine(me).open != open {
                    self.mine(me).open = open;
                }
                if let Some(h) = self.here.get_mut(me) {
                    h.seen = seen;
                    if std::mem::replace(&mut h.icon, icon) != icon {
                        self.icon(me, icon);
                    }
                }
                self.show(me);
            }
            Ask::Place { address } => {
                if let Some(h) = self.here.get_mut(me)
                    && (address.is_empty() || is_public(&address))
                {
                    h.place = address;
                    self.show(me);
                }
            }
            Ask::Went { address } => {
                let Some(p) = self.party(me).filter(|_| is_public(&address)) else {
                    return;
                };
                let name = self.person(me).name;
                for to in self.parties[p].members.clone() {
                    if to != me {
                        let (name, address) = (name.clone(), address.clone());
                        self.tell(&to, Tell::Went { name, address });
                    }
                }
            }
            Ask::Wear(look) => {
                let fits = look.clone().without_others(Some(self.bought(me))) == look;
                if fits && self.all.get(me).is_some_and(|k| k.look != look) {
                    self.mine(me).look = look.clone();
                    self.wears(me, look);
                }
            }
            Ask::Emote { name } => {
                let has = is_emote(&name, Some(self.bought(me)));
                let Some(h) = self.here.get_mut(me) else {
                    return;
                };
                let early = |at: Instant| now.duration_since(at) < Duration::from_millis(700);
                if !has || h.emoted.is_some_and(early) {
                    return;
                }
                h.emoted = Some(now);
                let key = key(me);
                for to in self.around(&key) {
                    let (key, name) = (key.clone(), name.clone());
                    self.tell(&to, Tell::Emote { key, name });
                }
            }
            Ask::Near { starts } => {
                let fits = |s: &String| {
                    s.len() == START && s.bytes().all(|b| b"0123456789abcdef".contains(&b))
                };
                let starts: HashSet<_> = starts.into_iter().take(NEAR).filter(fits).collect();
                let Some(h) = self.here.get_mut(me) else {
                    return;
                };
                let old = std::mem::replace(&mut h.near, starts.clone());
                let (mut all, mut icons) = (BTreeMap::new(), BTreeMap::new());
                for start in starts.difference(&old) {
                    let from = self.keys.range(start.clone()..);
                    let same = from.take_while(|(k, _)| k.starts_with(&**start));
                    let same: Vec<_> = same.collect();
                    let has = |id: &str| self.here.get(id).is_some_and(|h| h.icon);
                    let with = same.iter().filter(|(_, id)| has(id));
                    icons.extend(with.map(|(k, _)| ((*k).clone(), true)));
                    let looks = same
                        .into_iter()
                        .filter_map(|(k, id)| Some((k.clone(), self.all.get(id)?)));
                    let looks = looks.map(|(k, kept)| (k, kept.look.clone()));
                    all.extend(looks.filter(|(_, l)| *l != Look::default()));
                }
                if !all.is_empty() {
                    self.tell(me, Tell::Looks { all });
                }
                if !icons.is_empty() {
                    self.tell(me, Tell::Icons { all: icons });
                }
            }
            Ask::Befriend { name } => {
                // The same answer for all, or it would tell who uses this and who blocked whom.
                self.note(me, "asked", &name);
                let Some(to) = self.names.get(&name.to_lowercase()).cloned() else {
                    return;
                };
                let full = self.all.get(me).is_some_and(|k| k.friends.len() >= FRIENDS);
                if to == me || full || self.friends(me, &to) {
                    return;
                }
                if self.all.get(me).is_some_and(|k| k.asks.contains(&to)) {
                    return self.befriend(me, &to);
                }
                let Some(other) = self.all.get_mut(&to) else {
                    return;
                };
                if other.open && !other.blocked.contains(me) && other.asks.len() < ASKS {
                    self.new |= other.asks.insert(me.into());
                    self.people(&to);
                }
            }
            Ask::Accept { id } => {
                let me_ = self.all.get(me);
                if me_.is_some_and(|k| k.asks.contains(&id) && k.friends.len() < FRIENDS)
                    && self.all.get(&id).is_some_and(|k| k.friends.len() < FRIENDS)
                {
                    self.befriend(me, &id);
                }
            }
            Ask::Refuse { id } => {
                self.mine(me).asks.remove(&id);
                self.people(me);
            }
            Ask::Part { id } => self.part(me, &id),
            Ask::Block { id } => {
                if self.all.contains_key(&id) && id != me && self.mine(me).blocked.len() < BLOCKED {
                    let k = self.mine(me);
                    k.asks.remove(&id);
                    k.blocked.insert(id.clone());
                    self.mine(&id).asks.remove(me);
                    self.part(me, &id);
                    if self.party(me).is_some() && self.party(me) == self.party(&id) {
                        self.leave(me);
                    }
                }
            }
            Ask::Unblock { id } => {
                self.mine(me).blocked.remove(&id);
                self.people(me);
            }
            Ask::Invite { id } => {
                if !self.friends(me, &id) || !self.here.contains_key(&id) {
                    return;
                }
                let p = self.party(me).unwrap_or_else(|| {
                    self.parties.push(Party {
                        members: vec![me.into()],
                        invited: Vec::new(),
                    });
                    self.parties.len() - 1
                });
                let party = &mut self.parties[p];
                let full = party.members.len() + party.invited.len() >= PARTY;
                if full || party.members.contains(&id) || party.invited.iter().any(|i| i.0 == id) {
                    return;
                }
                party.invited.push((id.clone(), me.into(), now));
                let name = self.person(&id).name;
                self.note(me, "invited", &name);
                self.tell_party(&id);
            }
            Ask::Come { id } => {
                let to = |p: &Party| p.invited.iter().any(|i| i.0 == me && i.1 == id);
                if !self.parties.iter().any(to) {
                    return;
                }
                self.leave(me);
                let Some(p) = self.parties.iter_mut().find(|p| to(p)) else {
                    return;
                };
                p.invited.retain(|i| i.0 != me);
                p.members.push(me.into());
                let members = p.members.clone();
                self.tell_all_party(&members);
            }
            Ask::Stay { id } => {
                for p in &mut self.parties {
                    p.invited.retain(|i| i.0 != me || i.1 != id);
                }
                self.tell_party(me);
            }
            Ask::Remove { id } => {
                let leads = |p: usize| self.parties[p].members.first().is_some_and(|m| m == me);
                if id != me
                    && self.party(me).is_some_and(leads)
                    && self.party(me) == self.party(&id)
                {
                    self.leave(&id);
                }
            }
            Ask::Leave => self.leave(me),
            Ask::Delete => self.delete(me),
        }
    }
    fn wears(&mut self, id: &str, look: Look) {
        let key = key(id);
        for to in self.around(&key) {
            let all = [(key.clone(), look.clone())].into();
            self.tell(&to, Tell::Looks { all });
        }
    }
    /// Nothing about this player stays, in nobody's list either.
    fn delete(&mut self, me: &str) {
        self.leave(me);
        for p in &mut self.parties {
            p.invited.retain(|i| i.0 != me);
        }
        self.wears(me, Look::default());
        if let Some(old) = self.all.remove(me) {
            let low = old.name.to_lowercase();
            if self.names.get(&low).is_some_and(|i| i == me) {
                self.names.remove(&low);
            }
        }
        self.keys.remove(&key(me));
        let mut touched = Vec::new();
        for (id, k) in &mut self.all {
            if k.friends.remove(me) | k.asks.remove(me) | k.blocked.remove(me) {
                touched.push(id.clone());
            }
        }
        self.new = true;
        for id in touched {
            self.people(&id);
        }
    }
    /// The connection of someone whose data is gone from the disk too.
    pub fn deleted(&mut self, me: &str) {
        self.tell(me, Tell::Deleted);
        self.lose(me);
        self.gone.remove(me);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::{Receiver, sync_channel};

    fn come(hall: &mut Hall, id: &str) -> (u64, Receiver<Tell>) {
        let (tell, told) = sync_channel(64);
        (hall.enter(id, id, (true, true, true), tell), told)
    }
    #[test]
    fn someone_blocked_can_not_ask_and_does_not_learn_why() {
        let mut hall = Hall::default();
        let now = Instant::now();
        let (_, wren) = come(&mut hall, "wren");
        let (_, finch) = come(&mut hall, "finch");
        let befriend = |name: &str| Ask::Befriend { name: name.into() };
        hall.hear("wren", befriend("FINCH"), now);
        hall.hear("finch", Ask::Accept { id: "wren".into() }, now);
        assert!(hall.friends("wren", "finch"));
        hall.hear("wren", Ask::Invite { id: "finch".into() }, now);
        hall.hear("finch", Ask::Come { id: "wren".into() }, now);
        assert!(hall.party("finch").is_some());
        hall.hear("finch", Ask::Block { id: "wren".into() }, now);
        assert!(!hall.friends("wren", "finch") && !hall.friends("finch", "wren"));
        assert!(hall.party("finch").is_none());
        wren.try_iter().for_each(drop);
        hall.hear("wren", befriend("finch"), now);
        hall.hear("wren", befriend("nobody"), now);
        let said: Vec<_> = wren.try_iter().collect();
        let same = |t: &Tell| matches!(t, Tell::Note { what, .. } if what == "asked");
        assert!(said.len() == 2 && said.iter().all(same));
        assert!(hall.all["finch"].asks.is_empty());
        // Nobody becomes a friend without being asked.
        hall.hear("wren", Ask::Accept { id: "finch".into() }, now);
        assert!(!hall.friends("wren", "finch"));
        drop(finch);
    }
    #[test]
    fn only_those_around_see_the_icon_and_nobody_sees_a_hidden_one() {
        let mut hall = Hall::default();
        let now = Instant::now();
        let shows = |icon| Ask::Shows {
            seen: true,
            open: true,
            icon,
        };
        let icons = |from: &Receiver<Tell>| -> Vec<bool> {
            let all = from.try_iter().filter_map(|t| match t {
                Tell::Icons { all } => all.get(&key("wren")).copied(),
                _ => None,
            });
            all.collect()
        };
        let (_, finch) = come(&mut hall, "finch");
        let (_, owl) = come(&mut hall, "owl");
        let (session, _wren) = come(&mut hall, "wren");
        let starts = vec![key("wren")[..START].to_string()];
        hall.hear("finch", Ask::Near { starts }, now);
        assert_eq!(icons(&finch), [true]);
        hall.hear("wren", shows(false), now);
        hall.go("wren", session, now);
        // Coming back hidden says nothing at all.
        let (tell, _told) = sync_channel(64);
        let session = hall.enter("wren", "wren", (true, true, false), tell);
        assert_eq!(icons(&finch), [false]);
        hall.hear("wren", shows(true), now);
        hall.go("wren", session, now);
        assert_eq!(icons(&finch), [true, false]);
        assert!(icons(&owl).is_empty());
    }
    #[test]
    fn a_party_outlives_a_short_break_and_only_its_leader_removes() {
        let mut hall = Hall::default();
        let now = Instant::now();
        let all = ["wren", "finch", "owl"];
        let told = all.map(|id| come(&mut hall, id));
        for id in ["finch", "owl"] {
            hall.befriend("wren", id);
            hall.hear("wren", Ask::Invite { id: id.into() }, now);
            hall.hear(id, Ask::Come { id: "wren".into() }, now);
        }
        assert_eq!(hall.parties[0].members, all);
        let remove = |id: &str| Ask::Remove { id: id.into() };
        hall.hear("finch", remove("owl"), now);
        assert_eq!(hall.parties[0].members.len(), 3);
        hall.go("owl", told[2].0, now);
        hall.sweep(now + BACK);
        assert_eq!(hall.parties[0].members.len(), 3);
        hall.sweep(now + BACK * 2);
        assert_eq!(hall.parties[0].members, ["wren", "finch"]);
        hall.hear("wren", remove("finch"), now);
        assert!(hall.parties.is_empty());
        // An older connection that ends late takes nobody with it.
        let new = come(&mut hall, "wren");
        hall.go("wren", told[0].0, now);
        assert!(hall.here.contains_key("wren") && new.0 > told[0].0);
    }
}
