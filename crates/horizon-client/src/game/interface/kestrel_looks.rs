//! Online Play in the game: what Mojang is told for the sign-in, and the capes, hats, wings and
//! emotes on players. Sparrow's `crates/online` talks to the server and knows who wears what.
//! Horizon's own cosmetics stay left out, only their models and poses are used.
use super::{Game, Screen, cosmetics};
use horizon_cosmetics::{Item, Playing, Slot};
use horizon_hooks::players::{
    Bone, Frame, Kind, Look, Mark, Mesh, NameDecoration, PlayerDraw, PlayerModel, PlayerModels,
    SpriteStore, Sprites,
};
use kestrel_seam::{self as seam, Wears};
use std::{
    cell::Cell,
    collections::HashMap,
    sync::{
        Arc, LazyLock, Mutex, MutexGuard, PoisonError,
        mpsc::{Receiver, channel},
    },
    time::{Duration, Instant},
};

const ART: &str = include_str!("../../../../../kestrel/crates/online/looks/all.json");
/// What Sparrow's store sells. Menu pets are in `kestrel_bird`.
const STORE: &str = include_str!("../../../../../kestrel/crates/store/looks/cosmetics.json");
/// Between two times that Sparrow is asked who wears what.
const EVERY: Duration = Duration::from_millis(50);
const RUST: u32 = 0xffe0_7a45;
/// The bird of Sparrow's logo, 11 by 8, by the names of those who are on Sparrow.
const ICON: Mark = &{
    const C: u32 = RUST;
    [
        (0, 0, 2, 1, C), (9, 0, 2, 1, C), (0, 1, 4, 1, C), (7, 1, 4, 1, C), (1, 2, 4, 1, C),
        (6, 2, 4, 1, C), (2, 3, 7, 1, C), (3, 4, 5, 1, C), (4, 5, 3, 1, C), (5, 6, 1, 2, C),
    ]
};
/// The game's own list of players has room for 8 by 8.
const SMALL: Mark = &{
    const C: u32 = RUST;
    [
        (0, 0, 1, 1, C), (6, 0, 1, 1, C), (0, 1, 2, 1, C), (5, 1, 2, 1, C), (1, 2, 2, 1, C),
        (4, 2, 2, 1, C), (1, 3, 5, 1, C), (2, 4, 3, 1, C), (3, 5, 1, 2, C),
    ]
};

struct Thing {
    item: Arc<Item>,
    /// Its picture's number. The game makes a name of it.
    sprite: u64,
    meshes: Vec<(Bone, Arc<Mesh>)>,
}
struct Art {
    capes: HashMap<String, Vec<u8>>,
    things: HashMap<String, Thing>,
}
static ART_OF: LazyLock<Art> = LazyLock::new(|| {
    use base64::Engine;
    let all: serde_json::Value = serde_json::from_str(ART).unwrap_or_default();
    let store: serde_json::Value = serde_json::from_str(STORE).unwrap_or_default();
    let store = || store.as_array().into_iter().flatten().map(|c| &c["model"]);
    let sold = || store().filter(|m| m["slot"] == "cape");
    let sold = || sold().filter_map(|m| Some((m["id"].as_str()?, m["texture"]["png"].as_str()?)));
    let own = || all["capes"].as_object().into_iter().flatten();
    let own = || own().filter_map(|(name, file)| Some((&**name, file.as_str()?)));
    let cape = |(name, file): (&str, &str)| {
        let file = { base64::engine::general_purpose::STANDARD }.decode(file).ok()?;
        Some((name.to_string(), horizon_client::skins::read_cape(&file)?))
    };
    let worn = store().filter(|m| m["slot"] != "cape" && m["slot"] != "menu");
    let worn = all["items"].as_array().into_iter().flatten().chain(worn);
    let thing = |(n, file): (usize, &serde_json::Value)| match Item::parse(file.to_string().as_bytes()) {
        Ok(item) => {
            let meshes = item.roots().map(|(bone, part)| (cosmetics::bone(bone), Arc::new(cosmetics::mesh(part))));
            let thing = Thing {
                meshes: meshes.collect(),
                // Far from the numbers that others count up from 1.
                sprite: 0x6b65_7374_0000 + n as u64,
                item: Arc::new(item),
            };
            Some((thing.item.id.clone(), thing))
        }
        Err(problem) => {
            log::error!("One of Sparrow's looks can't be read. {problem}");
            None
        }
    };
    Art {
        capes: own().chain(sold()).filter_map(cape).collect(),
        things: worn.enumerate().filter_map(thing).collect(),
    }
});
/// By its short name for what everybody has, or by its whole name in the store.
fn thing(kind: &str, name: &str) -> Option<&'static Thing> {
    let all = &ART_OF.things;
    all.get(&format!("{kind}_{name}")).or_else(|| all.get(name))
}

/// An emote of somebody else.
struct Emote {
    name: String,
    began: Instant,
    /// They walked away from it.
    over: bool,
}
#[derive(Default)]
struct State {
    asked: Option<Instant>,
    there: bool,
    on: bool,
    mine: Option<Wears>,
    all: HashMap<u128, Wears>,
    emotes: HashMap<u128, Emote>,
    /// How long the player's own emote goes on, so that a new one is noticed.
    own: Option<(String, f32)>,
    near: Vec<u128>,
    /// Who stands in the list of players while it shows.
    listed: Vec<u128>,
    join: Option<Receiver<bool>>,
    /// Where companions float.
    fx: cosmetics::fx::Fx,
}
static STATE: LazyLock<Mutex<State>> = LazyLock::new(Mutex::default);
fn state() -> MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(PoisonError::into_inner)
}
thread_local! {
    /// How far the player in a menu is turned, in degrees, if they don't look at the pointer.
    static TURN: Cell<Option<f32>> = const { Cell::new(None) };
}
pub(super) fn turned() -> Option<f32> {
    TURN.get()
}
pub(super) fn turn(degrees: Option<f32>) {
    TURN.set(degrees);
}
/// Whether this build knows a server, and whether the player is signed in there.
pub(super) fn there() -> bool {
    state().there
}
pub(super) fn on() -> bool {
    state().on
}

/// Whether Sparrow's icon goes by this name.
pub(in crate::game) fn icon(uuid: u128, own: bool) -> bool {
    let s = state();
    let wears = if own { s.mine.as_ref() } else { s.all.get(&uuid) };
    wears.is_some_and(|w| w.icon)
}
pub(super) fn listed(all: impl Iterator<Item = u128>) {
    let listed = &mut state().listed;
    listed.clear();
    // The list shows no more.
    listed.extend(all.take(80));
}

/// A cape from Sparrow, or None for no cape at all, because wings are in its place.
pub(in crate::game) fn cape(uuid: u128, own: bool) -> Option<Option<(String, &'static [u8])>> {
    let s = state();
    let wears = if own { s.mine.as_ref() } else { s.all.get(&uuid) }?;
    if !wears.wings.is_empty() {
        return Some(None);
    }
    let rgba = ART_OF.capes.get(&wears.cape)?;
    Some(Some((format!("capes/online-{}", wears.cape), rgba)))
}

/// An emote with things of its own, such as a guitar, is in the player's hands.
pub(in crate::game) fn hands_full(m: &horizon_client::mobs::Mob) -> bool {
    let played = cosmetics::emotes::pose_playing(m.emote.as_ref());
    played.is_some_and(|p| p.item.vertices > 0)
}

struct Hooks;
static HOOKS: Hooks = Hooks;
pub(super) fn register() -> Result<(), horizon_hooks::TooLate> {
    horizon_hooks::register(&HOOKS)
}

impl horizon_hooks::Hooks for Hooks {
    fn frame(&self, _: &Frame, sprites: &mut dyn SpriteStore) {
        let mut s = state();
        s.fx.frame();
        let worn = s.mine.iter().chain(s.all.values()).flat_map(things);
        let played = s.emotes.values().map(|e| &e.name).chain(s.own.iter().map(|o| &o.0));
        let played = played.filter_map(|name| thing("emote", name));
        for thing in worn.chain(played.filter(|t| t.item.vertices > 0)) {
            if !sprites.has(thing.sprite) {
                sprites.put(thing.sprite, cosmetics::slot_image(&thing.item));
            }
        }
    }

    fn tick(&self, models: &mut dyn PlayerModels) {
        let mut s = state();
        if !s.on {
            // Whoever was in the middle of one stands still again.
            if s.emotes.is_empty() {
                return;
            }
            s.emotes.clear();
        }
        let mut seen = Vec::new();
        models.for_each(&mut |m| {
            if m.kind == Kind::Player {
                seen.push(m);
            }
        });
        s.near = seen.iter().filter_map(|m| m.uuid).collect();
        for m in seen {
            let emote = m.uuid.and_then(|id| s.emotes.get_mut(&id));
            let next = emote.and_then(|e| {
                e.over |= m.moved;
                let item = &thing("emote", &e.name)?.item;
                (!e.over).then(|| (item.clone(), m.age as f32 - e.began.elapsed().as_secs_f32() * 20.))
            });
            let now = cosmetics::emotes::pose_playing(models.body_pose(m.id));
            let next = match (now, next) {
                // The clocks differ a little from tick to tick.
                (Some(now), Some((item, start)))
                    if Arc::ptr_eq(&now.item, &item) && (now.start - start).abs() < 10. =>
                {
                    continue;
                }
                (_, Some((item, start))) => Some(Playing { item, start, stop: None }),
                (Some(now), None) if now.stop.is_none() => {
                    Some(Playing { stop: Some(m.age as f32), ..now.clone() })
                }
                (Some(now), None) if now.at(m.age as f32).is_some() => continue,
                _ => None,
            };
            cosmetics::emotes::set_model_playing(models, m.id, next);
        }
    }

    fn name_decoration(&self, m: &PlayerModel, _: &dyn Sprites) -> Option<NameDecoration> {
        let own = m.kind == Kind::Own;
        let named = own || m.kind == Kind::Player;
        let has = named && icon(m.uuid.unwrap_or_default(), own);
        has.then(|| NameDecoration::new(Some(ICON), None, None))
    }
    fn player_mark(&self, uuid: u128) -> Option<Mark> {
        icon(uuid, false).then_some(SMALL)
    }

    fn player_layers(&self, m: &PlayerModel, draw: &mut dyn PlayerDraw) {
        if m.invisible {
            return;
        }
        let s = &mut *state();
        let wears = match (m.kind, m.uuid) {
            (Kind::Own, _) => s.mine.as_ref(),
            (Kind::Player, Some(id)) => s.all.get(&id),
            _ => None,
        };
        let ticks = draw.ticks();
        // What the emote holds grows in and out with it.
        let played = cosmetics::emotes::pose_playing(draw.body_pose());
        let played = played.and_then(|p| Some((ART_OF.things.get(&p.item.id)?, p.at(ticks)?)));
        if let Some((thing, (t, weight))) = played
            && let (Some(emote), Some(slot)) = (&thing.item.emote, draw.sprite(thing.sprite))
        {
            let uv = cosmetics::corner(&thing.item, slot);
            for (bone, mesh) in &thing.meshes {
                let Some(at) = draw.bone(*bone) else { continue };
                draw.draw(mesh, at, Look::new(uv), &mut |parts| {
                    emote.pose_props(t, |n| thing.item.rest(n), |n, pose| *parts.pose(n) = pose);
                    for size in &mut parts.pose(&mesh.name)[6..9] {
                        *size *= weight;
                    }
                });
            }
        }
        for thing in wears.into_iter().flat_map(things) {
            // A helmet or an elytra is in the way.
            if thing.item.slot == Slot::Head && m.gear.head || thing.item.slot == Slot::Back && m.gear.back {
                continue;
            }
            let Some(slot) = draw.sprite(thing.sprite) else {
                continue;
            };
            let uv = cosmetics::corner(&thing.item, slot);
            if let (Slot::Companion, [(_, mesh)]) = (thing.item.slot, &*thing.meshes) {
                let key = if m.kind == Kind::Own { cosmetics::fx::OWN } else { m.id };
                s.fx.companion(key, &thing.item, mesh, uv, draw);
                continue;
            }
            for (bone, mesh) in &thing.meshes {
                let Some(at) = draw.bone(*bone) else { continue };
                draw.draw(mesh, at, Look::new(uv), &mut |parts| {
                    thing.item.animate(ticks, |name, pose| *parts.pose(name) = pose);
                });
            }
        }
    }
}
/// What somebody wears besides a cape.
fn things(w: &Wears) -> impl Iterator<Item = &'static Thing> + use<> {
    let all = [("hat", &w.hat), ("wings", &w.wings), ("", &w.shoulder), ("", &w.companion)];
    all.map(|(kind, name)| thing(kind, name)).into_iter().flatten()
}

impl Game<'_> {
    /// With every frame, in menus too.
    pub(super) fn kestrel_online(&mut self, plays: bool) {
        let mut s = state();
        if s.asked.is_some_and(|a| a.elapsed() < EVERY) {
            return;
        }
        s.asked = Some(Instant::now());
        if let Some(well) = s.join.as_ref().and_then(|j| j.try_recv().ok()) {
            s.join = None;
            seam::with(|k| k.joined(well));
        }
        let session = horizon_client::auth::current();
        let mut near = std::mem::take(&mut s.near);
        near.extend(&s.listed);
        let address = if plays { self.kestrel_address() } else { String::new() };
        let now = seam::with(|k| k.online(session.as_ref().map(|s| &*s.name), &near, &address));
        let now = now.unwrap_or_default();
        if s.there != now.there {
            s.there = now.there;
            drop(s);
            // Its key shows among the others only then.
            self.kestrel_options();
            s = state();
        }
        s.on = now.on;
        if let (Some(hash), Some(session)) = (now.join, session) {
            let (tell, told) = channel();
            s.join = Some(told);
            // The token goes to Mojang and nowhere else.
            let ask = move || {
                let done = horizon_client::auth::join_server(&session, &hash);
                if let Err(problem) = &done {
                    log::warn!("Mojang didn't confirm the player for Online Play. {problem:?}");
                }
                _ = tell.send(done.is_ok());
            };
            _ = std::thread::Builder::new().name("Online Play sign-in".into()).spawn(ask);
        }
        s.all = now.all.into_iter().map(|w| (w.id, w)).collect();
        let mut emotes = std::mem::take(&mut s.emotes);
        emotes.retain(|id, _| s.all.get(id).is_some_and(|w| w.emote.is_some()));
        for (id, wears) in &s.all {
            let Some((name, since)) = &wears.emote else { continue };
            let known = emotes.get(id).is_some_and(|e| {
                e.name == *name && (e.began.elapsed().as_secs_f32() - since).abs() < 0.5
            });
            if !known {
                let began = Instant::now() - Duration::from_secs_f32(since.max(0.));
                emotes.insert(*id, Emote { name: name.clone(), began, over: false });
            }
        }
        s.emotes = emotes;
        let own = now.mine.as_ref().and_then(|m| m.emote.clone());
        let before = std::mem::replace(&mut s.own, own.clone());
        s.mine = now.mine;
        drop(s);
        if let Some((name, since)) = own
            && before.is_none_or(|b| b.0 != name || b.1 > since)
        {
            if self.cosmetics.emotes.owned.is_empty() {
                let all = ART_OF.things.values().map(|t| &t.item);
                let all = all.filter(|i| i.slot == Slot::Emote).cloned();
                self.cosmetics.emotes.owned = all.collect();
            }
            if let Some(emote) = thing("emote", &name) {
                self.play_emote(&emote.item.id);
            }
        }
    }
    /// The key for emotes went down.
    pub(super) fn kestrel_emote_key(&mut self) {
        if self.screen == Screen::Playing && there() {
            seam::with(|k| k.open("emotes"));
        }
    }
}
