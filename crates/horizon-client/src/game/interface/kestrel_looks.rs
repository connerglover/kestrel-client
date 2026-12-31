//! Online Play in the game: what Mojang is told for the sign-in, and the capes, hats, wings and
//! emotes on players. Kestrel's `crates/online` talks to the server and knows who wears what.
//! Horizon's own cosmetics stay left out, only their models and poses are used.
use super::{Game, Screen, cosmetics};
use horizon_cosmetics::{Item, Playing, Slot};
use horizon_hooks::players::{
    Bone, Frame, Kind, Look, Mesh, PlayerDraw, PlayerModel, PlayerModels, SpriteStore,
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
/// Between two times that Kestrel is asked who wears what.
const EVERY: Duration = Duration::from_millis(50);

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
    let cape = |(name, file): (&String, &serde_json::Value)| {
        let file = { base64::engine::general_purpose::STANDARD }.decode(file.as_str()?).ok()?;
        Some((name.clone(), horizon_client::skins::read_cape(&file)?))
    };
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
            log::error!("One of Kestrel's looks can't be read. {problem}");
            None
        }
    };
    Art {
        capes: { all["capes"].as_object().into_iter().flatten() }.filter_map(cape).collect(),
        things: { all["items"].as_array().into_iter().flatten().enumerate() }.filter_map(thing).collect(),
    }
});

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
    join: Option<Receiver<bool>>,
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

/// A cape from Kestrel, or None for no cape at all, because wings are in its place.
pub(in crate::game) fn cape(uuid: u128, own: bool) -> Option<Option<(String, &'static [u8])>> {
    let s = state();
    let wears = if own { s.mine.as_ref() } else { s.all.get(&uuid) }?;
    if !wears.wings.is_empty() {
        return Some(None);
    }
    let rgba = ART_OF.capes.get(&wears.cape)?;
    Some(Some((format!("capes/online-{}", wears.cape), rgba)))
}

struct Hooks;
static HOOKS: Hooks = Hooks;
pub(super) fn register() -> Result<(), horizon_hooks::TooLate> {
    horizon_hooks::register(&HOOKS)
}

impl horizon_hooks::Hooks for Hooks {
    fn frame(&self, _: &Frame, sprites: &mut dyn SpriteStore) {
        let s = state();
        let worn = s.mine.iter().chain(s.all.values()).flat_map(things);
        for thing in worn {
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
                let item = &ART_OF.things.get(&format!("emote_{}", e.name))?.item;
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

    fn player_layers(&self, m: &PlayerModel, draw: &mut dyn PlayerDraw) {
        if m.invisible {
            return;
        }
        let s = state();
        let wears = match (m.kind, m.uuid) {
            (Kind::Own, _) => s.mine.as_ref(),
            (Kind::Player, Some(id)) => s.all.get(&id),
            _ => None,
        };
        let ticks = draw.ticks();
        for thing in wears.into_iter().flat_map(things) {
            // A helmet or an elytra is in the way.
            if thing.item.slot == Slot::Head && m.gear.head || thing.item.slot == Slot::Back && m.gear.back {
                continue;
            }
            let Some(uv) = draw.sprite(thing.sprite) else {
                continue;
            };
            for (bone, mesh) in &thing.meshes {
                let Some(at) = draw.bone(*bone) else { continue };
                draw.draw(mesh, at, Look::new(uv), &mut |parts| {
                    thing.item.animate(ticks, |name, pose| *parts.pose(name) = pose);
                });
            }
        }
    }
}
/// The hat and the wings of somebody.
fn things(wears: &Wears) -> impl Iterator<Item = &'static Thing> + use<> {
    let ids = [format!("hat_{}", wears.hat), format!("wings_{}", wears.wings)];
    ids.into_iter().filter_map(|id| ART_OF.things.get(&id))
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
        let near = std::mem::take(&mut s.near);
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
            self.play_emote(&format!("emote_{name}"));
        }
    }
    /// The key for emotes went down.
    pub(super) fn kestrel_emote_key(&mut self) {
        if self.screen == Screen::Playing && there() {
            seam::with(|k| k.open("emotes"));
        }
    }
}
