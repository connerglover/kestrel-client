//! The main menu shows the spot where the player stopped playing, as `Stage.java` does it for
//! 1.8.9. When they leave, the land around them goes into a file like a replay that is over at
//! once. The menu plays that and flies its own camera through it. `Portal.java`'s part is here
//! too: what lies over the picture while one world makes room for another.
use super::{
    Game, Screen, Vertex,
    control::ControlCamera,
    kestrel_bird::{Bird, Mode, Pet},
    kestrel_tones as tones,
    native_replay::ReplayOrigin,
};
use glam::DVec3;
use horizon_client::{blocks::Fluid, studio::ReplayDriver, title};
use horizon_core::geometry::Vec3;
use horizon_protocol::packets::play;
use kestrel_seam::{self as seam, Ask, Menu, News, Skin, Veil};
use mod_api::CameraType;
use serde_json::json;
use std::{
    cell::{Cell, RefCell},
    path::PathBuf,
    sync::mpsc::{Receiver, channel},
    sync::Arc,
    thread::JoinHandle,
    time::Instant,
};

/// Camera spots as steps from the player's feet, what to look at from there, and the field of
/// view.
type Spot = [f64; 7];
const HOME: Spot = [-1.5, 1.75, 6.9, -1.1, 1.22, 0., 42.];
const YOU: Spot = [0.35, 1.6, 4.2, 0., 0.98, 0., 40.];
const BESIDE: Spot = [0., 2.6, 7.6, 0., 1.7, 0., 44.];
const UP: Spot = [-3., 24., 26., 0., 27., -10., 58.];
const DOWN: Spot = [4., 30., 34., 0., 7., -8., 56.];
const SIDE: Spot = [-3.6, 2.3, 1.2, 0., 1.6, 0.2, 48.];
const BEHIND: Spot = [-0.9, 2.15, -2.5, 0., 1.7, 3., 56.];
/// The least room for the player beside a page, as a part of the picture's height.
const ROOM: f64 = 0.23;
/// Ways to turn the player around, for the first one with room for the camera.
const TURNS: [f64; 10] = [0., 30., -30., 60., -60., 90., -90., 135., -135., 180.];
const BRIGHT: f64 = 1.6;
/// How much of the way to the camera has to be free.
const TIGHT: f64 = 0.6;
/// How many places on the way of the camera are checked for blocks.
const WAY: usize = 6;
/// Half the size of the space that the camera needs around it.
const BODY: f64 = 0.15;
/// How many chunks around the player a place keeps.
pub(super) const REACH: i32 = 8;
/// The portal stays no longer than this once the player could play.
const LONGEST: f64 = 1.2;
/// Servers often send a player on right away. It doesn't open in between.
const SETTLE: f64 = 0.6;
/// The menu waits no longer than this for its place after a server.
const RETURN: f64 = 4.;

#[derive(Clone, Copy, PartialEq)]
enum Ease {
    In,
    Out,
    Both,
}
/// What comes once the camera is there.
#[derive(Clone, Copy, PartialEq)]
enum Then {
    Nothing,
    /// Hidden far above, so another place can come.
    Hidden,
    Settle,
    Go,
}
struct Flight {
    path: Vec<Spot>,
    way: f64,
    seconds: f64,
    ease: Ease,
    then: Then,
}
/// The place on show, and who stands in it.
#[derive(Clone, Default)]
struct Place {
    id: String,
    at: DVec3,
    turn: f64,
    down: f64,
    /// How far up and aside of the figure the player was, if they were in the air.
    lift: DVec3,
    time: i64,
}
type Loaded = (String, Result<Box<ReplayDriver>, String>);

#[derive(Default)]
struct Stage {
    // What the player chose.
    hours: String,
    sounds: bool,
    calm: bool,
    quiet: bool,
    /// "bird", "nobody", or the model of the pet that is there instead.
    beside: String,
    pet: Option<Pet>,

    place: Option<Place>,
    bird: Bird,
    now: Spot,
    flight: Option<Flight>,
    turned: f64,
    /// There is no room for the camera, and whether that was made.
    tight: bool,
    dug: bool,
    /// How far the camera is pulled in, as a part of the way to the player.
    pulled: f64,
    /// Where their body faces, and how far the head is turned from there.
    stood: f64,
    looked: [f64; 2],
    /// From 1 to 0 while they turn all the way around, and what they put on then.
    spin: f64,
    next: Option<Arc<Skin>>,
    lit: f64,
    closed: bool,
    clock: f64,
    ease: [f64; 2],

    /// "", "fly" on the way to another place, or "play" on the way into a world.
    state: &'static str,
    /// What hides the scene: "", "cloud" or "dark".
    veil: &'static str,
    /// Where the camera is, and where the menu wants it.
    spot: String,
    aim: String,
    /// The player just left this world, so its place begins behind their eyes.
    back: bool,
    wanted: Option<String>,
    /// Where the menu starts, as soon as the game is there.
    first: Option<String>,
    /// The chosen place that nothing is kept of. The menu has a picture of its own for it.
    gone: String,
    load: Option<Receiver<Loaded>>,
    waiting: Option<Instant>,
    entered: bool,
    /// What to do at the end of the way, and that it is time.
    goes: Option<Ask>,
    due: bool,
    told: String,
    saving: Option<JoinHandle<()>>,
    /// This session's place is kept already.
    kept: bool,
    here: Option<Instant>,

    // The portal.
    level: f64,
    closing: bool,
    speed: f64,
    /// The menu flies below it and says when to open it again.
    below: bool,
    ready: f64,
    turns: f64,
    held: f64,
    last: Option<Instant>,
    logo: Option<f64>,
    /// How long the menu has been open since the start.
    early: f64,
}
thread_local! {
    static STAGE: RefCell<Stage> = RefCell::default();
    /// The replay that is the menu's place.
    static OPEN: Cell<Option<u64>> = const { Cell::new(None) };
    /// What the player there has on, and how often that changed.
    static WORN: RefCell<Option<(u32, Arc<Skin>)>> = const { RefCell::new(None) };
    static HIDDEN: Cell<bool> = const { Cell::new(false) };
    static LIT: Cell<f32> = const { Cell::new(0.) };
    static HOUR: Cell<Option<i64>> = const { Cell::new(None) };
    static HUSH: Cell<bool> = const { Cell::new(false) };
}

/// The world that is open is only the main menu's.
pub(in crate::game) fn staged() -> bool {
    OPEN.get().is_some()
}
pub(in crate::game) fn worn() -> Option<(u32, Arc<Skin>)> {
    WORN.with_borrow(Clone::clone).filter(|_| staged())
}
/// The camera is inside of the head, where there is nothing to see.
pub(super) fn hidden() -> bool {
    staged() && HIDDEN.get()
}
/// How much brighter the place is than the game would show it, up to 1.
pub(super) fn lit() -> f32 {
    LIT.get()
}
pub(super) fn hour() -> Option<i64> {
    HOUR.get()
}
/// The place has sounds of its own, or the player listens to something else.
pub(super) fn hushed() -> bool {
    staged() && HUSH.get()
}

fn turn(degrees: f64) -> f64 {
    degrees - 360. * ((degrees + 180.) / 360.).floor()
}
fn eye(s: &Spot) -> DVec3 {
    DVec3::new(s[0], s[1], s[2])
}
fn target(s: &Spot) -> DVec3 {
    DVec3::new(s[3], s[4], s[5])
}
fn spot(at: DVec3, to: DVec3, lens: f64) -> Spot {
    [at.x, at.y, at.z, to.x, to.y, to.z, lens]
}
fn curve([a, b, c, d]: [f64; 4], t: f64) -> f64 {
    let (one, two) = (c - a, 2. * a - 5. * b + 4. * c - d);
    0.5 * (2. * b + one * t + two * t * t + (3. * b - a - 3. * c + d) * t * t * t)
}
/// How far a point is from the line between two others.
fn away(p: DVec3, a: DVec3, b: DVec3) -> f64 {
    let long = (b - a).length_squared();
    let t = if long == 0. { 0. } else { ((p - a).dot(b - a) / long).clamp(0., 1.) };
    (p - a - (b - a) * t).length()
}
impl Flight {
    /// A bit further. Where the camera is now, and what comes if it is there.
    fn step(&mut self, dt: f64) -> (Spot, Option<Then>) {
        self.way = (self.way + dt / self.seconds).min(1.);
        let way = self.way;
        let t = match self.ease {
            Ease::In => way * way,
            Ease::Out => 1. - (1. - way).powi(3),
            Ease::Both if way < 0.5 => 4. * way.powi(3),
            Ease::Both => 1. - (2. - 2. * way).powi(3) / 2.,
        };
        let path = &self.path;
        let steps = path.len() - 1;
        let i = ((t * steps as f64) as usize).min(steps - 1);
        let near = [i.saturating_sub(1), i, i + 1, (i + 2).min(steps)];
        let part = t * steps as f64 - i as f64;
        let mut now: Spot = std::array::from_fn(|k| curve(near.map(|n| path[n][k]), part));
        now[6] = path[0][6] + (path[steps][6] - path[0][6]) * t;
        (now, (way >= 1.).then_some(self.then))
    }
}
fn server(id: &str) -> bool {
    id.starts_with("server:")
}
impl Stage {
    fn go(&mut self, seconds: f64, ease: Ease, then: Then, spots: &[Spot]) {
        let mut path = vec![self.now];
        path.extend(spots);
        self.flight = Some(Flight {
            path,
            way: 0.,
            seconds: if self.calm { 0.001 } else { seconds },
            ease,
            then,
        });
    }
    /// Close the portal in this many seconds.
    fn close(&mut self, seconds: f64) {
        (self.closing, self.speed, self.ready) = (true, 1. / seconds, 0.);
    }
    fn open(&mut self) {
        (self.closing, self.below, self.speed) = (false, false, 1. / 1.1);
    }
    /// Steps from the player's feet, turned like the player.
    fn from(&self, x: f64, y: f64, z: f64, turn: f64) -> DVec3 {
        let (sin, cos) = turn.to_radians().sin_cos();
        let at = self.place.as_ref().map_or(DVec3::ZERO, |p| p.at);
        at + DVec3::new(x * cos - z * sin, y, z * cos + x * sin)
    }
    fn turn(&self) -> f64 {
        self.place.as_ref().map_or(0., |p| p.turn) + self.turned
    }
    fn head(&self, high: f64) -> DVec3 {
        self.from(0., high, 0., 0.)
    }
    fn spot(&self, kind: Spot, wide: f64) -> Spot {
        let at = self.from(kind[0], kind[1], kind[2], self.turn());
        let to = self.from(kind[3], kind[4], kind[5], self.turn());
        spot(at, to, kind[6] * if wide < 1.5 { 1.15 } else { 1. })
    }
    /// The player in the middle of the free part on the right. The camera moves to the side
    /// instead of turning, so this also holds when something makes it come nearer.
    fn beside(&self, room: f64, wide: f64) -> Spot {
        let mut kind = BESIDE;
        // Half a player beside a page looks wrong, so they leave the picture then.
        let side = if room * wide < ROOM { 1.3 } else { 1. - room };
        let lens = self.spot(kind, wide)[6];
        let half = (lens / 2.).to_radians().tan() * wide * kind[2];
        kind[0] = -side * half;
        kind[3] = kind[0];
        kind
    }
    /// Through the player's own eyes, as the game will show it.
    fn eyes(&self, fov: f64) -> Spot {
        let Some(p) = &self.place else { return self.now };
        let at = p.at + p.lift + DVec3::Y * 1.62;
        let ((sin, cos), (down, flat)) =
            (p.turn.to_radians().sin_cos(), p.down.to_radians().sin_cos());
        spot(at, at + DVec3::new(-sin * flat, -down, cos * flat) * 10., fov)
    }
    /// The player has their back to the camera.
    fn change(&mut self) {
        if let Some(skin) = self.next.take() {
            WORN.with_borrow_mut(|w| *w = Some((w.as_ref().map_or(0, |w| w.0 + 1), skin)));
        }
    }
    fn forget(&mut self) {
        self.change();
        self.spin = 0.;
        OPEN.set(None);
        LIT.set(0.);
        HOUR.set(None);
        (self.place, self.flight, self.state, self.veil) = (None, None, "", "");
        tones::place("");
        tones::forget();
    }
}

impl Game<'_> {
    fn kestrel_wide(&self) -> f64 {
        let size = self.renderer.as_ref().map(|r| (r.config.width, r.config.height));
        size.map_or(1.8, |(w, h)| f64::from(w) / f64::from(h.max(1)))
    }
    /// Nobody plays, and nothing is on its way.
    fn kestrel_at_home(&self) -> bool {
        let title = { self.title.as_ref() }.is_some_and(|t| matches!(t.mode, title::Mode::Main));
        (title || staged())
            && self.screen == Screen::Playing
            && !self.kestrel_on_way()
            && self.pending_save.is_none()
    }
    /// A world is opening, or a server hasn't let the player in yet.
    fn kestrel_on_way(&self) -> bool {
        self.integrated_starting.is_some()
            || self.pending_entry.is_some()
            || self.title.is_none() && !staged() && self.remote_screen_up()
    }
    fn kestrel_built(&self) -> bool {
        self.sections_to_mesh() < 8
    }
    fn kestrel_place_file(id: &str) -> PathBuf {
        Self::game_dir().join(seam::place_file(id))
    }

    // ---------- Keeping a place ----------

    /// The player leaves this world, or came to a server a moment ago.
    pub(in crate::game) fn kestrel_keeps_place(&mut self) {
        let Some(id) = super::kestrel::place_id().filter(|_| seam::on() && !staged()) else {
            return;
        };
        let known = self.player.is_some() && !self.replay.playing();
        let kept = STAGE.with_borrow_mut(|s| {
            let menu = super::kestrel::last_menu();
            if self.title.is_none() && matches!(menu, Menu::Paused | Menu::Dead) {
                s.held = 1.;
            }
            if server(&id) && s.level == 0. {
                s.close(0.7);
            }
            (s.back, s.gone) = (true, String::new());
            // Nothing from before counts any more.
            (s.wanted, s.load, s.waiting, s.state) = (None, None, None, "");
            s.first = None;
            std::mem::replace(&mut s.kept, true)
        });
        if known && !kept {
            self.kestrel_keep(&id);
        }
    }
    fn kestrel_keep(&mut self, id: &str) {
        use horizon_client::studio::{Metadata, StudioRecorder, configuration};
        let dead = self.player.as_ref().is_none_or(|p| p.health.dead_or_dying());
        let Some(r) = self.remote.as_ref().filter(|_| !dead) else {
            return;
        };
        let to = Self::kestrel_place_file(id);
        let part = to.with_extension("part");
        let _ = to.parent().map(std::fs::create_dir_all);
        let version = horizon_core::release::VERSION.into();
        let about = Metadata::new(id.into(), !server(id), version);
        let known = configuration::packets(&r.registries);
        let recorder = StudioRecorder::start_with_configuration(part.clone(), about, &known);
        let recorder = match recorder {
            Ok(recorder) => recorder.with_own_player(r.profile).with_everyone(false),
            Err(problem) => return log::warn!("This place isn't remembered. {problem}"),
        };
        self.dump_near_snapshot_to_recorder(&recorder, Some(REACH));
        let work = move || {
            let done = recorder.stop().and_then(|_| std::fs::rename(&part, &to));
            if let Err(problem) = done {
                log::warn!("This place isn't remembered. {problem}");
            }
        };
        let work = std::thread::Builder::new().name("kestrel-place".into()).spawn(work);
        STAGE.with_borrow_mut(|s| s.saving = work.ok());
    }
    /// The game ends, so what is still being written has to be done.
    pub(in crate::game) fn kestrel_wait_for_place() {
        if let Some(saving) = STAGE.with_borrow_mut(|s| s.saving.take()) {
            let _ = saving.join();
        }
    }
    /// With every frame of a world. A server's place is where people arrive, and not where they
    /// leave, since that may be gone by then.
    pub(super) fn kestrel_stays(&mut self, plays: bool) {
        let id = super::kestrel::place_id().filter(|_| plays);
        let due = STAGE.with_borrow_mut(|s| {
            let Some(id) = &id else {
                (s.here, s.kept) = (None, s.kept && !plays);
                return false;
            };
            if s.here.is_none() {
                (s.here, s.kept, s.back) = (Some(Instant::now()), false, false);
            }
            let long = s.here.is_some_and(|h| h.elapsed().as_secs() >= 4);
            server(id) && long && !std::mem::replace(&mut s.kept, true)
        });
        if let Some(id) = id.filter(|_| due) {
            self.kestrel_keep(&id);
        }
    }

    // ---------- What the menu asks for ----------

    pub(super) fn kestrel_home(&mut self, words: &[String]) {
        let mut s = STAGE.with_borrow_mut(std::mem::take);
        let word = |at: usize| words.get(at).map_or("", |w| w);
        let first = word(1);
        match word(0) {
            "sound" => {
                if s.sounds {
                    self.kestrel_tone(first);
                }
            }
            "wave" => self.stage_wave(&mut s),
            "go" => self.stage_travel(&mut s, first),
            "first" => s.first = Some(first.into()),
            "look" => self.stage_look(&mut s, first),
            "choice" => {
                s.hours = first.into();
                s.quiet = word(6) == "true";
                s.sounds = word(2) == "true" && !s.quiet;
                s.calm = word(5) == "true";
                if s.beside != word(4) {
                    s.beside = word(4).into();
                    s.pet = s.beside.starts_with('{').then(|| Pet::read(&s.beside)).flatten();
                }
                let loud = word(3).parse().unwrap_or(0.7);
                tones::set(if s.sounds { loud } else { 0. });
                HUSH.set(s.sounds || s.quiet);
            }
            _ => {}
        }
        STAGE.set(s);
    }
    /// Fly to another place, or show the first one.
    fn stage_travel(&mut self, s: &mut Stage, id: &str) {
        let here = s.place.as_ref().map(|p| p.id.clone());
        let there = s.wanted.as_deref().or(here.as_deref()).or(Some(&*s.gone)) == Some(id);
        if s.state == "play" || s.closing && !s.below || there || id.is_empty() {
            return;
        }
        s.wanted = Some(id.into());
        if s.state == "fly" {
            return;
        }
        (s.state, s.waiting) = ("fly", None);
        stage_fetch(s, id);
        if !staged() {
            s.veil = if s.back { "" } else { "cloud" };
            s.waiting = Some(Instant::now());
            return;
        }
        if server(id) || here.as_deref().is_some_and(server) {
            s.below = true;
            s.close(0.8);
        }
        if s.sounds {
            self.kestrel_tone("fly");
            self.kestrel_tone("call");
        }
        s.bird.set(Mode::Lead);
        s.spot = "home".into();
        let up = self.stage_up(s, UP);
        s.go(1.15, Ease::In, Then::Hidden, &[up]);
    }
    /// Far above, or beside the player if there is a roof.
    fn stage_up(&self, s: &Stage, kind: Spot) -> Spot {
        if s.closed {
            self.stage_named(s, "settings")
        } else {
            self.stage_pose(s, kind)
        }
    }
    /// Another skin for the player, who turns around for it if they are on show.
    pub(super) fn kestrel_wears(&mut self, skin: Arc<Skin>, turns: bool) {
        STAGE.with_borrow_mut(|s| {
            s.next = Some(skin);
            if turns && !s.calm && staged() {
                s.spin = 1.;
            } else {
                s.change();
            }
        });
    }
    fn stage_wave(&mut self, s: &mut Stage) {
        if staged() {
            self.swing_arm();
            if s.bird.mode() == Mode::Perch {
                s.bird.set(Mode::Hover);
            }
        }
    }
    /// Where the camera should stand for a page of the menu.
    fn stage_look(&mut self, s: &mut Stage, to: &str) {
        s.aim = to.into();
        if !staged() || !s.state.is_empty() || s.spot == to {
            return;
        }
        // Only the size of the window changed.
        let same = s.spot.starts_with("beside") && to.starts_with("beside");
        s.spot = to.into();
        if !same && s.sounds {
            self.kestrel_tone("glide");
        }
        if to == "you" {
            self.stage_wave(s);
        }
        let end = self.stage_named(s, to);
        let way = self.stage_around(s, end);
        s.go(1.05, Ease::Both, Then::Nothing, &way);
    }
    /// A world opens at the end of a flight. Answers what has to be done now.
    pub(super) fn kestrel_goes(&mut self, ask: Ask) -> Option<Ask> {
        let id = match &ask {
            Ask::Play(folder) => format!("world:{folder}"),
            Ask::Create(new) => format!("world:{}", new.folder),
            Ask::Join { address, .. } => format!("server:{address}"),
            // These need the game's own first screen.
            Ask::Screen(_) => {
                self.kestrel_strikes();
                return Some(ask);
            }
            Ask::View([name, ..]) if matches!(&**name, "replay_watch" | "replay_moment") => {
                self.kestrel_strikes();
                return Some(ask);
            }
            _ => return Some(ask),
        };
        if self.title.is_none() && !staged() {
            return Some(ask);
        }
        let mut s = STAGE.with_borrow_mut(std::mem::take);
        // The portal is also closed after a server, where the next one may be asked for at once.
        if s.goes.is_some() || s.closing && !s.below && self.kestrel_on_way() {
            // It is on its way already.
            STAGE.set(s);
            return None;
        }
        let here = staged() && s.state.is_empty();
        let same = s.place.as_ref().is_some_and(|p| p.id == id);
        s.goes = Some(ask);
        s.first = None;
        s.back = false;
        if here {
            (s.state, s.spot) = ("play", "home".into());
        }
        let tone = if server(&id) {
            // The place on show is where the player left, not where they will be.
            if here {
                s.bird.set(Mode::Hover);
                let side = self.stage_pose(&s, SIDE);
                s.go(1.7, Ease::In, Then::Nothing, &[side]);
            }
            s.below = false;
            s.close(1.5);
            "dive"
        } else if !here {
            s.due = true;
            ""
        } else if same {
            s.bird.set(Mode::Hover);
            let side = self.stage_pose(&s, SIDE);
            let behind = self.stage_pose(&s, BEHIND);
            let eyes = s.eyes(self.settings.fov.into());
            s.go(2.15, Ease::Both, Then::Go, &[side, behind, eyes]);
            "dive"
        } else {
            // Away from here, since the next picture is of another world.
            s.bird.set(Mode::Lead);
            let up = self.stage_up(&s, UP);
            s.go(1.15, Ease::In, Then::Go, &[up]);
            s.veil = "dark";
            "fly"
        };
        if s.sounds && !tone.is_empty() {
            self.kestrel_tone(tone);
        }
        STAGE.set(s);
        None
    }
    /// What the player chose, once the way there is over.
    pub(super) fn kestrel_arrives(&mut self) -> Option<Ask> {
        let ask = STAGE.with_borrow_mut(|s| {
            if !std::mem::take(&mut s.due) {
                return None;
            }
            if staged() {
                s.held = 1.;
            }
            s.goes.take()
        })?;
        self.kestrel_strikes();
        Some(ask)
    }
    /// Give everything back to the game.
    pub(super) fn kestrel_strikes(&mut self) {
        if staged() {
            // It counts as the menu's until it is gone.
            self.close_studio_replay();
            self.kestrel_struck();
        }
    }
    fn kestrel_struck(&mut self) {
        self.control_camera = None;
        if let Some(renderer) = &mut self.renderer {
            renderer.gamma = self.settings.gamma;
        }
        STAGE.with_borrow_mut(|s| {
            s.forget();
            (s.wanted, s.load, s.waiting) = (None, None, None);
        });
    }
    /// The menu opened again and knows nothing.
    pub(super) fn kestrel_stage_forgets(&self) {
        STAGE.with_borrow_mut(|s| s.told.clear());
    }

    // ---------- Places ----------

    /// Something came from the disk, or didn't.
    fn stage_arrive(&mut self, s: &mut Stage) {
        let Some(since) = s.waiting else { return };
        if let Some(load) = &s.load {
            if self.rest_loader.is_some() {
                // The game itself isn't ready.
                let _ = self.poll_world_rest();
                return;
            }
            let Ok((id, driver)) = load.try_recv() else { return };
            s.load = None;
            let wanted = s.wanted.clone().unwrap_or_default();
            if id != wanted {
                // The player changed their mind on the way.
                stage_fetch(s, &wanted);
                return;
            }
            let shown = driver.and_then(|driver| self.stage_enter(s, &id, *driver));
            if let Err(problem) = shown {
                log::info!("The menu shows no place for {id}. {problem}");
                if staged() {
                    self.close_studio_replay();
                    self.kestrel_struck();
                }
                s.forget();
                (s.gone, s.wanted, s.waiting, s.back) = (id, None, None, false);
                if s.below {
                    s.open();
                }
            }
            return;
        }
        let long = since.elapsed().as_secs_f64();
        if !s.entered || long < 0.35 || long < 4. && !self.kestrel_built() {
            return;
        }
        (s.waiting, s.wanted) = (None, None);
        s.veil = "";
        if std::mem::take(&mut s.back) {
            s.state = "play";
            s.bird.set(Mode::Hover);
            if s.sounds {
                self.kestrel_tone("rise");
            }
            s.spot = s.aim.clone();
            let way = [
                self.stage_pose(s, BEHIND),
                self.stage_pose(s, SIDE),
                self.stage_named(s, &s.aim),
            ];
            s.go(1.9, Ease::Both, Then::Settle, &way);
        } else {
            s.spot = s.aim.clone();
            let end = self.stage_named(s, &s.aim);
            s.go(1.65, Ease::Out, Then::Settle, &[end]);
        }
        if s.below {
            s.open();
        }
    }
    fn stage_enter(&mut self, s: &mut Stage, id: &str, driver: ReplayDriver) -> Result<(), String> {
        let origin = ReplayOrigin {
            recording: "kestrel".into(),
            request: 0,
            archive: None,
            replacing: None,
        };
        let opened = self.start_studio_replay(driver, origin, id);
        let opened = opened.map_err(|e| e.to_string())?;
        if opened["ok"] != true {
            return Err(opened["error"].to_string());
        }
        OPEN.set(Some(self.replay.generation));
        let p = self.player.as_ref().ok_or("Nobody is in it.")?.position;
        s.place = Some(Place {
            id: id.into(),
            at: DVec3::new(p.x, p.y, p.z),
            turn: self.yaw.into(),
            down: self.pitch.into(),
            lift: DVec3::ZERO,
            time: self.world.day_time as i64,
        });
        s.gone.clear();
        // By their numbers, because a place doesn't keep anybody's name.
        let others = self.remote.iter().flat_map(|r| {
            r.level_players.iter().filter(|(_, uuid)| **uuid != r.profile).map(|(id, _)| *id as i32)
        });
        let others: Vec<i32> = others.collect();
        self.remove_entities(&others);
        self.keys.clear();
        self.apply_camera_type(CameraType::ThirdPersonBack);
        // Of a spectator only the head would be there.
        self.set_mode_id(0);
        self.stage_land(s);
        let head = s.head(1.6).floor().to_array().map(|n| n as i32);
        s.closed = self.world.light(head[0], head[1], head[2]) >> 4 == 0;
        self.stage_face(s);
        s.looked = [0.; 2];
        s.entered = true;
        s.waiting = Some(Instant::now());
        tones::place(self.stage_sound(s));
        if s.back {
            s.now = s.eyes(self.settings.fov.into());
            (s.stood, s.lit) = (s.turn() - s.turned, 0.);
            // On the shoulder it would fill the picture.
            s.bird.at = s.from(1.5, 2.5, -0.4, s.stood);
            s.bird.set(Mode::Hover);
        } else {
            (s.stood, s.lit) = (s.turn(), 1.);
            s.now = self.stage_up(s, DOWN);
            s.bird.at = eye(&s.now);
            s.bird.set(Mode::Lead);
        }
        Ok(())
    }
    fn stage_sound(&self, s: &Stage) -> &'static str {
        let at = s.head(0.);
        let biome = self.biome_at(at.to_array());
        let has = |all: &[&str]| all.iter().any(|w| biome.contains(w));
        match () {
            () if self.dim == super::Dim::Nether => "embers",
            () if s.closed => "cave",
            () if self.world.weather.rain_level.1 > 0.2 => "rain",
            () if has(&["snow", "frozen", "ice", "grove", "jagged"]) => "snow",
            () if has(&["desert", "badlands", "savanna"]) => "dust",
            () => "flies",
        }
    }
    /// Nobody hovers in the menu. Whoever left in the air stands on the nearest ground below.
    fn stage_land(&mut self, s: &mut Stage) {
        let Some(at) = s.place.as_ref().map(|p| p.at) else { return };
        let [x, y, z] = at.floor().to_array().map(|n| n as i32);
        let facts = self.res.facts().get(self.world.block(x, y, z));
        if facts.fluid != Fluid::None || ["ladder", "vine"].iter().any(|w| facts.name.contains(w)) {
            return;
        }
        let top = f64::from(self.world.bottom_y() + self.world.layout().height() - 1);
        let sky = if self.dim == super::Dim::Nether { at.y } else { top };
        let mut best = None;
        let mut nearest = f64::MAX;
        // Over water or nothing at all, the shore is somewhere else.
        for side in (0..=48i32).step_by(4) {
            if nearest <= f64::from(side * side) {
                break;
            }
            for i in (-side..=side).step_by(4) {
                for k in (-side..=side).step_by(4) {
                    let far = f64::from(i * i + k * k);
                    if i.abs().max(k.abs()) != side || far >= nearest {
                        continue;
                    }
                    let by = DVec3::new(i.into(), 0., k.into());
                    let from = if side == 0 { at.y } else { sky };
                    if let Some(y) = self.stage_ground((at + by).with_y(from), false) {
                        (nearest, best) = (far, Some((at + by).with_y(y)));
                    }
                }
            }
        }
        // Far out at sea they stand in the water.
        let best = best.or_else(|| Some(at.with_y(self.stage_ground(at, true)?)));
        if let (Some(to), Some(p)) = (best, &mut s.place)
            && (nearest > 0. || at.y - to.y > 0.01)
        {
            (p.at, p.lift) = (to, at - to);
        }
    }
    /// How high something to stand on is below this.
    fn stage_ground(&self, from: DVec3, water: bool) -> Option<f64> {
        let [x, y, z] = from.floor().to_array().map(|n| n as i32);
        let low = self.world.bottom_y();
        (low..=y).rev().find_map(|y| {
            let state = self.world.block(x, y, z);
            if self.res.facts().get(state).fluid != Fluid::None {
                return Some(water.then_some(f64::from(y) + 0.4));
            }
            let high = self.stage_shape([x, y, z])?;
            (high <= from.y + 0.01).then_some(Some(high))
        })?
    }
    /// How high what is here goes, if anything stops there.
    fn stage_shape(&self, p: [i32; 3]) -> Option<f64> {
        let binding = self.res.collision();
        let mut world = horizon_client::collisions::SceneCollisions {
            world: &self.world,
            binding,
            subject: None,
        };
        let state = self.world.block(p[0], p[1], p[2]);
        let shape = binding.collision_shape(&mut world, state, p).ok()?;
        let tops = shape.boxes().iter().map(|b| b.max(horizon_core::geometry::Axis::Y));
        Some(tops.reduce(f64::max)? + f64::from(p[1]))
    }
    /// How much of the way between two spots is free, from 0 to 1.
    fn stage_free(&self, from: DVec3, to: DVec3) -> f64 {
        let far = self.kestrel_ray(from, to);
        far.map_or(1., |far| ((far - 0.35) / from.distance(to)).max(0.05))
    }
    /// Turn the player so that the camera in front of them isn't in a wall.
    fn stage_face(&self, s: &mut Stage) {
        let wide = self.kestrel_wide();
        let (mut best, mut found) = (-1., 0.);
        for by in TURNS {
            s.turned = by;
            // For their whole body, so that no tree stands in front of an arm.
            let clear = |kind: Spot| {
                let to = eye(&s.spot(kind, wide));
                let sides = [s.head(1.5), s.from(-0.45, 0.8, 0., s.turn()), s.from(0.45, 0.8, 0., s.turn())];
                sides.map(|from| self.stage_free(from, to)).into_iter().fold(1., f64::min)
            };
            let free = f64::min(clear(HOME), clear(YOU));
            if free > best + 0.05 {
                (best, found) = (free, by);
            }
            if best > 0.95 {
                break;
            }
        }
        (s.turned, s.tight, s.dug, s.pulled) = (found, best < TIGHT, false, 0.);
    }
    /// Someone who stopped in a shaft or a small room would have a wall in front of the camera.
    /// Nobody plays in this world, so it gets a cave from the player to every place where the
    /// camera stands. Their own world stays as it is.
    fn stage_dig(&mut self, s: &mut Stage) {
        s.dug = true;
        let wide = self.kestrel_wide();
        let head = s.head(1.3);
        let feet = (s.head(0.).y + 0.01).floor();
        let mut gone = Vec::new();
        for kind in [HOME, YOU, s.beside(0.2, wide), s.beside(0.5, wide)] {
            let to = if s.tight { s.spot(kind, wide) } else { self.stage_pose(s, kind) };
            let to = eye(&to);
            let low = (head.min(to) - 3.).with_y(feet).floor().as_ivec3();
            let high = (head.max(to) + 3.).floor().as_ivec3();
            for x in low.x..=high.x {
                for y in low.y..=high.y {
                    for z in low.z..=high.z {
                        let state = self.world.block(x, y, z);
                        let facts = self.res.facts();
                        if facts.is_air(state) || facts.get(state).fluid != Fluid::None {
                            continue;
                        }
                        let cell = glam::IVec3::new(x, y, z).as_dvec3() + 0.5;
                        // Rough walls, as in a cave, and the same ones each time.
                        let mix = x.wrapping_mul(73_856_093)
                            ^ y.wrapping_mul(19_349_663)
                            ^ z.wrapping_mul(83_492_791);
                        let rough = f64::from(mix as u32 >> 4 & 7) / 10.;
                        // Plants and leaves only go where they would cover the picture.
                        let goes = if s.tight {
                            away(cell, head, to) < 1.5 + rough
                        } else {
                            let near = cell.distance(to) < 2.4 || away(cell, head, to) < 1.;
                            near && (facts.get(state).name.ends_with("leaves")
                                || self.stage_shape([x, y, z]).is_none())
                        };
                        if goes {
                            gone.push([x, y, z]);
                        }
                    }
                }
            }
        }
        for pos in gone {
            let _ = self.handle_packet(play::Clientbound::BlockUpdate(play::BlockUpdate {
                pos,
                state: 0,
            }));
        }
    }
    /// In front of whatever is in the way.
    fn stage_pose(&self, s: &Stage, kind: Spot) -> Spot {
        let out = s.spot(kind, self.kestrel_wide());
        let head = s.head(1.5);
        let free = if s.tight { 1. } else { self.stage_free(head, eye(&out)) };
        if free >= 1. {
            return out;
        }
        // Nearer, the player would leave the picture without a nearer target.
        let high = kind[4] + (1.5 - kind[4]) * (1. - free);
        let to = s.from(kind[3] * free, high, kind[5], s.turn());
        spot(head.lerp(eye(&out), free), to, out[6])
    }
    fn stage_named(&self, s: &Stage, name: &str) -> Spot {
        if name == "settings" || name.starts_with("beside") {
            // The number in "beside 220" is a part of the picture.
            let room = name.strip_prefix("beside ").and_then(|n| n.parse::<f64>().ok());
            let room = room.map_or(0.2, |n| n.clamp(0., 1000.) / 1000.);
            return self.stage_pose(s, s.beside(room, self.kestrel_wide()));
        }
        self.stage_pose(s, if name == "you" { YOU } else { HOME })
    }
    /// The way to a place. Both ends can be free with a block between them, which the camera
    /// would go through, so it stays in front of that.
    fn stage_around(&self, s: &Stage, end: Spot) -> Vec<Spot> {
        if s.tight {
            return vec![end];
        }
        let head = s.head(1.5);
        let mut blocked = false;
        let way = (1..=WAY).map(|i| {
            let part = i as f64 / WAY as f64;
            let one: Spot = std::array::from_fn(|k| s.now[k] + (end[k] - s.now[k]) * part);
            let free = if i == WAY { 1. } else { self.stage_free(head, eye(&one)) };
            blocked |= free < 1.;
            spot(head.lerp(eye(&one), free), target(&one), one[6])
        });
        let way: Vec<Spot> = way.collect();
        if blocked { way } else { vec![end] }
    }
    fn stage_roomy(&self, at: DVec3) -> bool {
        let [low, high] = [-BODY, BODY].map(|n| (at + n).floor().as_ivec3());
        (low.x..=high.x).all(|x| {
            (low.y..=high.y).all(|y| {
                (low.z..=high.z).all(|z| {
                    let state = self.world.block(x, y, z);
                    let facts = self.res.facts();
                    facts.is_air(state) || facts.get(state).fluid != Fluid::None
                })
            })
        })
    }

    // ---------- Each picture ----------

    /// With every frame, before the camera is placed. True while the main menu has a place.
    pub(super) fn kestrel_stage(&mut self, passed: f64) -> bool {
        let open = OPEN.get();
        if open.is_some() && !(self.replay.playing() && open == Some(self.replay.generation)) {
            // Something else took over.
            self.kestrel_struck();
        }
        if !self.kestrel_at_home() && !staged() {
            return false;
        }
        let mut s = STAGE.with_borrow_mut(std::mem::take);
        if let Some(first) = s.first.take() {
            let free = !staged() && s.goes.is_none() && s.place.is_none();
            if free && s.wanted.is_none() && s.gone.is_empty() {
                // After a server the portal is closed until its place is there.
                s.below = s.closing;
                self.stage_travel(&mut s, &first);
            }
        }
        let covered = !s.closing || s.level >= 1.;
        if covered || staged() {
            self.stage_arrive(&mut s);
        }
        if staged() {
            self.stage_step(&mut s, passed.min(0.05));
        }
        self.kestrel_bed();
        STAGE.set(s);
        staged()
    }
    fn stage_step(&mut self, s: &mut Stage, dt: f64) {
        s.clock += dt;
        if let Some(mut flight) = s.flight.take() {
            let (now, then) = flight.step(dt);
            s.now = now;
            let far = flight.ease == Ease::In && flight.way > 0.45;
            if s.state == "fly" && far && s.level == 0. {
                let sky = !s.closed && self.dim == super::Dim::Overworld;
                s.veil = if sky { "cloud" } else { "dark" };
            }
            match then {
                None => s.flight = Some(flight),
                Some(Then::Nothing) => {}
                Some(Then::Hidden) => {
                    (s.waiting, s.entered) = (Some(Instant::now()), false);
                }
                Some(Then::Settle) => {
                    s.state = "";
                    s.bird.set(Mode::Land);
                    if s.sounds {
                        self.kestrel_tone("arrive");
                    }
                    // Another page may have opened on the way.
                    let aim = s.aim.clone();
                    self.stage_look(s, &aim);
                }
                Some(Then::Go) => s.due = true,
            }
        }
        if !s.dug {
            self.stage_dig(s);
        }
        self.stage_picture(s, dt);
    }
    fn stage_picture(&mut self, s: &mut Stage, dt: f64) {
        let Some(place) = s.place.clone() else { return };
        let size = self.renderer.as_ref().map_or([1, 1], |r| [r.config.width, r.config.height]);
        let [x, y] = self.kestrel_pointer();
        let part = |n: f32, all: u32| f64::from(n) * 2. / f64::from(all.max(1)) - 1.;
        let mouse = [part(x, size[0]), part(y, size[1])];
        for (e, to) in s.ease.iter_mut().zip(mouse) {
            *e += (to.clamp(-1., 1.) - *e) * (dt * 3.5).min(1.);
        }
        let playing = s.state == "play" || s.back;
        let sway = if s.calm || playing { 0. } else { 1. };
        let ahead = (target(&s.now) - eye(&s.now)).normalize_or(DVec3::Z);
        let right = DVec3::new(-ahead.z, 0., ahead.x).normalize_or(DVec3::X);
        let up = right.cross(ahead);
        // The camera drifts a little and leans toward the mouse.
        let side = sway * (s.ease[0] * 0.22 + (s.clock * 0.23).sin() * 0.06);
        let rise = sway * (-s.ease[1] * 0.12 + (s.clock * 0.31).sin() * 0.035);
        let mut cam = eye(&s.now) + right * side + DVec3::Y * rise;
        // Nearer to the player until no block is around it, at once in and slowly out again.
        let head = s.head(1.62);
        let steps = (0..50).map(|n| f64::from(n) * 0.02);
        // Inside a wall all the way: there is nothing better than where it was.
        let need = { steps }.find(|n| self.stage_roomy(cam.lerp(head, *n))).unwrap_or(0.);
        let back = s.pulled + (need - s.pulled) * (dt * 4.).min(1.);
        let near = need > s.pulled || !self.stage_roomy(cam.lerp(head, back));
        s.pulled = if near { need } else { back };
        cam = cam.lerp(head, s.pulled);
        let to = (target(&s.now) - cam).normalize_or(ahead);
        self.control_camera = Some(ControlCamera {
            position: Vec3::new(cam.x, cam.y, cam.z),
            yaw: (-to.x).atan2(to.z).to_degrees() as f32,
            pitch: -to.y.asin().to_degrees() as f32,
            roll: None,
            fov: Some(s.now[6] as f32),
        });

        // The head follows the mouse, as if it were on a pane a little in front of the camera.
        let tall = (s.now[6] / 2.).to_radians().tan();
        let wide = tall * self.kestrel_wide();
        let aim = (ahead + right * s.ease[0] * wide - up * s.ease[1] * tall).normalize();
        let aim = aim * cam.distance(head) * 0.55 + cam - head;
        // Back to how they stood while the camera moves in, and turned again on the way out.
        let body = place.turn + if playing { 0. } else { s.turned };
        s.stood += turn(body - s.stood) * (dt * 5.).min(1.);
        let look = if playing {
            [0., place.down]
        } else {
            let side = turn((-aim.x).atan2(aim.z).to_degrees() - s.stood);
            let down = -aim.y.atan2(aim.x.hypot(aim.z)).to_degrees();
            [side.clamp(-57., 57.), down.clamp(-34., 30.)]
        };
        for (n, to) in s.looked.iter_mut().zip(look) {
            *n += (to - *n) * (dt * 9.).min(1.);
        }
        let mut round = 0.;
        if s.spin > 0. {
            let before = s.spin;
            s.spin = (s.spin - dt * 1.7).max(0.);
            if before > 0.5 && s.spin <= 0.5 {
                s.change();
            }
            let part = 1. - s.spin;
            round = if part < 0.5 { 4. * part.powi(3) } else { 1. - (2. - 2. * part).powi(3) / 2. };
        }
        let body = s.stood + 360. * round;
        let feet = Vec3::new(place.at.x, place.at.y, place.at.z);
        if let Some(p) = &mut self.player {
            (p.position, p.old_position) = (feet, feet);
        }
        if let Some(m) = &mut self.player_model {
            (m.position, m.previous) = (feet, feet);
            (m.yaw, m.previous_yaw) = (body as f32, body as f32);
            (m.body_yaw, m.previous_body_yaw) = (m.yaw, m.yaw);
            m.head_yaw = (body + s.looked[0]) as f32;
            m.previous_head_yaw = m.head_yaw;
            m.head_pitch = s.looked[1] as f32;
            m.previous_head_pitch = m.head_pitch;
            (m.limb_speed, m.previous_limb_speed) = (0., 0.);
            // A cape leans away from where its wearer was.
            let avatar = &mut m.extra.avatar;
            (avatar.cloak, avatar.cloak_o) = (place.at.to_array(), place.at.to_array());
        }
        let off = (cam - head).abs();
        HIDDEN.set(off.x + off.y + off.z < 0.95);
        self.stage_bird(s, dt, [cam, ahead, right, up], look);

        // Nights are bright enough to see the player, and as dark as in the game once the
        // camera is there.
        s.lit += (if playing { 0. } else { 1. } - s.lit) * (dt * 1.6).min(1.);
        LIT.set(s.lit as f32);
        let usual = self.settings.gamma;
        if let Some(renderer) = &mut self.renderer {
            renderer.gamma = usual + (BRIGHT as f32 - usual).max(0.) * s.lit as f32;
        }
        HOUR.set(Some(match &*s.hours {
            "clock" => {
                use chrono::Timelike as _;
                let now = chrono::Local::now();
                i64::from((now.hour() * 1000 + now.minute() * 1000 / 60 + 18000) % 24000)
            }
            "day" => 4000,
            "evening" => 12300,
            "night" => 17000,
            _ => place.time,
        }));
    }
    fn stage_bird(&mut self, s: &mut Stage, dt: f64, view: [DVec3; 4], look: [f64; 2]) {
        let [cam, ahead, right, up] = view;
        let body = s.stood;
        let t = s.clock;
        // A pet with a lantern has no room on the shoulder and stays in the air beside it.
        let mut to = if s.pet.is_none() {
            s.from(0.37, 1.6, 0., body)
        } else {
            let sway = if s.calm { 0. } else { (t * 1.3).sin() * 0.05 };
            s.from(1.05, 2. + sway, -0.2, body)
        };
        match s.bird.mode() {
            Mode::Lead => {
                let x = 0.5 + (t * 2.).sin() * 0.35;
                let y = -0.3 + (t * 2.6).sin() * 0.18;
                to = cam + right * x + up * y + ahead * 3.4;
            }
            Mode::Hover => {
                let (x, y) = (1.5 + (t * 0.8).sin() * 0.25, 2.5 + (t * 1.3).sin() * 0.1);
                to = s.from(x, y, -0.4, body);
                if s.bird.since > 5. && s.state.is_empty() {
                    s.bird.set(Mode::Land);
                }
            }
            Mode::Land => {
                let off = (s.bird.at - to).abs();
                if off.x + off.y + off.z < 0.15 {
                    s.bird.set(Mode::Perch);
                    s.bird.wait = 9. + (t * 7.).sin().abs() * 12.;
                }
            }
            Mode::Perch => {
                if s.bird.since > s.bird.wait && !s.calm && s.state.is_empty() {
                    s.bird.set(Mode::Hover);
                }
            }
        }
        let look = [-look[0].to_radians(), look[1].to_radians()];
        s.bird.step(dt, to, -body.to_radians(), look, s.pet.is_some());
    }
    /// The kestrel, among the world's other creatures.
    pub(super) fn kestrel_bird(&self, camera: DVec3, out: &mut Vec<Vertex>) {
        if !staged() {
            return;
        }
        STAGE.with_borrow(|s| {
            if s.beside == "nobody" || s.place.is_none() {
                return;
            }
            let uv = horizon_client::gfx::lightning::white_uv(&self.gui.atlas.font.white());
            let [x, y, z] = s.bird.at.floor().to_array().map(|n| n as i32);
            let light = u32::from(self.world.light(x, y, z));
            s.bird.draw(camera, uv, (light >> 4) * 16 | ((light & 15) * 16) << 8, out, s.pet.as_ref().map(|p| (p, s.calm)));
        });
    }

    // ---------- Between worlds ----------

    /// A server sends the player to another world.
    pub(super) fn kestrel_hops(&self) {
        STAGE.with_borrow_mut(|s| {
            // shortcut: the world before is gone by now, so the portal is closed at once. A
            // copy of each frame would let it close over that.
            if !s.closing {
                s.close(0.4);
                s.level = 1.;
            }
        });
    }
    /// With every frame, also without a world: what lies over the picture.
    pub(super) fn kestrel_veil(&mut self, menu: Menu, plays: bool) -> Veil {
        let way = self.kestrel_on_way() || self.pending_save.is_some();
        let built = plays && self.kestrel_built();
        let lost = self.kestrel_paper_kind() == Some("lost");
        let veil = STAGE.with_borrow_mut(|s| {
            let now = Instant::now();
            let passed = s.last.replace(now).map_or(0., |l| (now - l).as_secs_f64());
            let dt = passed.min(0.05);
            if lost && s.goes.is_none() {
                // That screen has a light of its own.
                (s.level, s.held, s.closing, s.back) = (0., 0., false, false);
            }
            let coming = s.back && (s.wanted.is_none() || s.waiting.is_some());
            let waits = way || s.goes.is_some() || s.due || coming && !plays;
            s.ready = if waits && !coming { 0. } else { s.ready + dt };
            if s.held > 0. && (!waits || coming && s.ready > RETURN) {
                let there = !plays || built || s.ready > 1.;
                s.held = if there { (s.held - dt / 0.4).max(0.) } else { s.held };
            }
            if s.level > 0. || s.closing {
                if !s.calm {
                    s.turns += dt;
                }
                let by = if s.closing { dt } else { -dt } * s.speed;
                s.level = (s.level + by).clamp(0., 1.);
            }
            if s.closing && s.level >= 1. && !s.below {
                let open = if s.goes.is_some() {
                    s.due = true;
                    false
                } else if way {
                    false
                } else if plays {
                    s.ready > SETTLE && (built || s.ready > LONGEST)
                } else {
                    s.ready > 0.3 && !coming || s.ready > RETURN
                };
                if open {
                    s.open();
                }
            }
            if menu == Menu::Home || s.logo.is_some() {
                // It stays until the place is there, and not for long if there is none.
                s.early += dt;
                let shows = staged() || s.early > if s.load.is_some() { 5. } else { 0.5 };
                let left = s.logo.get_or_insert(1.);
                *left = (*left - if shows { dt / 0.3 } else { 0. }).max(0.);
            }
            Veil {
                keep: staged() || matches!(menu, Menu::Paused | Menu::Dead),
                held: s.held as f32,
                level: s.level as f32,
                clock: s.turns as f32,
                logo: s.logo.unwrap_or(0.) as f32,
            }
        });
        self.kestrel_stage_tells();
        veil
    }
    /// Let the menu know, once something is different.
    fn kestrel_stage_tells(&self) {
        let news = STAGE.with_borrow_mut(|s| {
            let here = s.place.as_ref().map_or(&*s.gone, |p| &*p.id);
            let news = json!({ "stage": {
                "on": staged() || s.held > 0.,
                "id": s.wanted.as_deref().unwrap_or(here),
                "state": s.state,
                "light_top": false,
                "light_low": false,
                // The menu leaves the picture to the logo as well.
                "veil": if s.level > 0. || s.closing || s.logo != Some(0.) { "portal" } else { s.veil },
            }})
            .to_string();
            (news != s.told).then(|| {
                s.told.clone_from(&news);
                news
            })
        });
        if let Some(news) = news {
            seam::with(|k| k.news(News::View(news)));
        }
    }
}

fn stage_fetch(s: &mut Stage, id: &str) {
    let (to, from) = channel();
    let (id, saving) = (id.to_owned(), s.saving.take());
    let file = Game::kestrel_place_file(&id);
    let work = move || {
        if let Some(saving) = saving {
            let _ = saving.join();
        }
        let driver = ReplayDriver::open(&file).map(Box::new);
        let _ = to.send((id, driver.map_err(|e| e.to_string())));
    };
    let _ = std::thread::Builder::new().name("kestrel-place".into()).spawn(work);
    (s.load, s.entered) = (Some(from), false);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_flight_begins_and_ends_where_it_should() {
        let mut flight = Flight {
            path: vec![HOME, SIDE, YOU],
            way: 0.,
            seconds: 1.,
            ease: Ease::Both,
            then: Then::Settle,
        };
        let near = |a: Spot, b: Spot| a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-9);
        assert!(near(flight.step(0.).0, HOME));
        assert!(near(flight.step(0.5).0, [-3.6, 2.3, 1.2, 0., 1.6, 0.2, 41.]));
        let (end, then) = flight.step(2.);
        assert!(near(end, YOU) && then == Some(Then::Settle));
    }
    #[test]
    fn the_shortest_turn_is_taken() {
        assert_eq!([turn(190.), turn(-190.), turn(720.)], [-170., 170., 0.]);
    }
}
