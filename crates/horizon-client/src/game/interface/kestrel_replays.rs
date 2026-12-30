//! Kestrel's replays. Horizon records what a server sends and plays it back
//! (`runtime/replay.rs`). This records worlds and servers by itself, notes their moments, moves
//! the camera and saves videos, as `Tape.java`, `Replay.java` and `Film.java` do for 1.8.9.
use super::{Game, Screen, control::ControlCamera};
use horizon_client::{
    actions::Action,
    export::{ExportClock, ExportFolder, ExportSpec, Format},
};
use horizon_core::geometry::Vec3;
use kestrel_seam::{self as seam, News};
use mod_api::CameraType;
use serde_json::json;
use std::{
    cell::RefCell,
    fs,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};
use winit::{
    event::{ElementState, MouseButton, WindowEvent},
    keyboard::{KeyCode, PhysicalKey},
};

/// How long before a clip's end and before other moments to start, in milliseconds.
const CLIP: f64 = 30_000.;
const LEAD: f64 = 10_000.;
/// Shorter ones aren't kept, in seconds.
const LEAST: u64 = 3;
/// How far away someone can be to follow them with a click.
const SIGHT: f64 = 128.;
/// Blocks a second, sideways and up.
const FAST: [f64; 2] = [10.9, 7.5];
const RATE: u32 = 60;

/// What is being recorded.
struct Tape {
    serial: u64,
    path: PathBuf,
    name: String,
    from: Instant,
    told: u64,
}
#[derive(Clone, Copy, PartialEq)]
enum View {
    /// Through the eyes of the player who recorded it.
    Own,
    Free,
    With(u128),
}
/// Time in milliseconds, x, y, z, yaw and pitch.
type Spot = [f64; 6];
struct Film {
    from: f64,
    to: f64,
    /// Horizon notes there what it saved.
    folder: PathBuf,
    video: PathBuf,
}
/// What is being watched.
struct Show {
    path: PathBuf,
    name: String,
    generation: u64,
    marks: Vec<(u32, String)>,
    way: Vec<Spot>,
    along: bool,
    /// Where the clip ends that the player went to.
    clip: Option<f64>,
    view: View,
    at: [f64; 3],
    turn: [f32; 2],
    pace: [f64; 3],
    film: Option<Film>,
    told: Option<Instant>,
}
#[derive(Default)]
struct State {
    servers: bool,
    worlds: bool,
    keep: usize,
    tape: Option<Tape>,
    /// This one ended. It is only a whole file some time later.
    packing: Option<PathBuf>,
    /// The folder of the last video, with only Horizon's note in it. It holds it a bit longer.
    empty: Option<PathBuf>,
    /// The connection that was seen last, since when, and whether it was tried to be recorded.
    seen: Option<(u64, Instant, bool)>,
    wish: Option<(PathBuf, Option<(f64, String)>)>,
    show: Option<Show>,
}
thread_local! {
    static STATE: RefCell<State> = RefCell::default();
}
fn state<T>(work: impl FnOnce(&mut State) -> T) -> T {
    STATE.with_borrow_mut(work)
}
fn show<T>(work: impl FnOnce(&mut Show) -> T) -> Option<T> {
    state(|s| s.show.as_mut().map(work))
}
fn tell(news: serde_json::Value) {
    seam::with(|k| k.news(News::View(news.to_string())));
}
fn say(text: &str) {
    seam::with(|k| k.news(News::Say(text.into())));
}

fn beside(path: &Path, what: &str) -> PathBuf {
    format!("{}.{what}", path.display()).into()
}
fn marks(path: &Path) -> Vec<(u32, String)> {
    let text = fs::read_to_string(beside(path, "marks")).unwrap_or_default();
    let mark = |line: &str| {
        let (at, kind) = line.split_once(' ')?;
        Some((at.parse().ok()?, kind.to_string()))
    };
    text.lines().filter_map(mark).collect()
}
fn way(path: &Path) -> Vec<Spot> {
    let text = fs::read_to_string(beside(path, "way")).unwrap_or_default();
    let spot = |line: &str| {
        let all: Vec<f64> = { line.split_whitespace() }
            .filter_map(|n| n.parse().ok())
            .collect();
        all.try_into().ok()
    };
    text.lines().filter_map(spot).collect()
}
fn about(path: &Path) -> (u64, String) {
    let text = fs::read_to_string(beside(path, "about")).unwrap_or_default();
    let (seconds, name) = text.trim().split_once(' ').unwrap_or_default();
    (seconds.parse().unwrap_or(0), name.into())
}
fn put(path: &Path, text: impl AsRef<[u8]>) {
    if let Err(problem) = fs::write(path, text) {
        log::warn!("Could not write {}. {problem}", path.display());
    }
}
impl Tape {
    fn note(&mut self) {
        self.told = self.from.elapsed().as_secs();
        let text = format!("{} {}\n", self.told, self.name);
        put(&beside(&self.path, "about"), text);
    }
}
/// Make room for a new one. They are named by date. Those with a clip stay.
fn clean(folder: &Path, keep: usize) {
    let files = fs::read_dir(folder).into_iter().flatten().flatten();
    let mut all: Vec<_> = files
        .map(|f| f.path())
        .filter(|p| p.extension().is_some_and(|e| e == "mcpr"))
        .collect();
    all.sort();
    let mut left = all.len();
    for path in all {
        let short = beside(&path, "about").exists() && about(&path).0 < LEAST;
        let clip = marks(&path).iter().any(|m| m.1 == "clip");
        if !short && (left < keep || clip) {
            continue;
        }
        if let Err(problem) = fs::remove_file(&path) {
            log::warn!("Could not delete {}. {problem}", path.display());
            continue;
        }
        left -= 1;
        for what in ["about", "marks", "way"] {
            let _ = fs::remove_file(beside(&path, what));
        }
    }
}

fn turned(degrees: f64) -> f64 {
    degrees - 360. * (degrees / 360.).round()
}
/// How fast the camera passes this view. It starts and ends at rest.
fn pace(way: &[Spot], i: usize, k: usize) -> f64 {
    if i == 0 || i + 1 == way.len() {
        return 0.;
    }
    let [a, m, b] = [way[i - 1], way[i], way[i + 1]];
    let by = if k == 4 {
        turned(m[k] - a[k]) + turned(b[k] - m[k])
    } else {
        b[k] - a[k]
    };
    by / (b[0] - a[0])
}
/// Where the camera is at this time: a curve through all of its views, of which there is one.
fn between(way: &[Spot], time: f64) -> Spot {
    let last = way.len() - 1;
    let i = way.iter().rposition(|w| w[0] <= time).unwrap_or(0);
    if i == last || time <= way[0][0] {
        return way[i];
    }
    let [a, b] = [way[i], way[i + 1]];
    let whole = b[0] - a[0];
    let t = (time - a[0]) / whole;
    let mut at = [time; 6];
    for k in 1..6 {
        // Turn the short way round.
        let end = if k == 4 { a[k] + turned(b[k] - a[k]) } else { b[k] };
        let (here, there) = (pace(way, i, k), pace(way, i + 1, k));
        at[k] = (1. + 2. * t) * (1. - t).powi(2) * a[k]
            + t * (1. - t).powi(2) * whole * here
            + t * t * (3. - 2. * t) * end
            - t * t * (1. - t) * whole * there;
    }
    at[5] = at[5].clamp(-90., 90.);
    at
}
fn clock(ms: f64) -> String {
    let all = (ms / 1000.) as u64;
    format!("{}:{:02}", all / 60, all % 60)
}
fn ahead([yaw, pitch]: [f32; 2]) -> [f64; 3] {
    let (sin, cos) = f64::from(yaw).to_radians().sin_cos();
    let (up, flat) = f64::from(pitch).to_radians().sin_cos();
    [-sin * flat, -up, cos * flat]
}

impl Game<'_> {
    /// With every frame, right after what servers sent was carried out.
    pub(in crate::game) fn kestrel_tapes(&mut self) {
        if !seam::on() || !self.native_window() {
            return;
        }
        let moments = seam::answer(|a| std::mem::take(&mut a.moments));
        let live = self.remote.as_ref().filter(|_| !self.replay.playing());
        let live = live.map(|r| (r.session.serial(), r.session.address == "local"));
        let wanted = live.is_some_and(|(_, own)| state(|s| if own { s.worlds } else { s.servers }));
        let serial = live.map(|l| l.0);
        let ended = state(|s| s.tape.take_if(|t| Some(t.serial) != serial || !wanted));
        if state(|s| s.packing.take_if(|p| p.exists())).is_some() {
            seam::with(|k| k.news(News::Taped));
        }
        state(|s| {
            s.empty.take_if(|p| {
                let _ = fs::remove_file(p.join("export.json"));
                fs::remove_dir(&p).is_ok() || !p.exists()
            })
        });
        if let Some(mut tape) = ended {
            tape.note();
            state(|s| s.packing = Some(tape.path.clone()));
            if Some(tape.serial) == serial
                && let Some(r) = &self.remote
            {
                r.session.stop_recording_in_background(|done| {
                    if let Err(problem) = done {
                        log::warn!("A replay ends early. {problem}");
                    }
                });
            }
        }
        for kind in moments.lines() {
            let kept = state(|s| {
                let Some(tape) = &s.tape else { return false };
                let mark = format!("{} {kind}\n", tape.from.elapsed().as_millis());
                let mut all = fs::read(beside(&tape.path, "marks")).unwrap_or_default();
                all.extend(mark.bytes());
                put(&beside(&tape.path, "marks"), all);
                true
            });
            if kind == "clip" {
                seam::with(|k| k.news(News::Clip(kept)));
            }
        }
        let Some((serial, own)) = live else {
            state(|s| s.seen = None);
            return;
        };
        let now = Instant::now();
        let ready = state(|s| {
            if let Some(tape) = &mut s.tape {
                if tape.from.elapsed().as_secs() >= tape.told + 5 {
                    tape.note();
                }
                return false;
            }
            let seen = s.seen.filter(|n| n.0 == serial).unwrap_or((serial, now, false));
            // The first chunks are there by then, and nothing waits any more.
            let ready = wanted && !seen.2 && (now - seen.1).as_secs() >= 1;
            s.seen = Some((serial, seen.1, seen.2 || ready && self.player.is_some()));
            ready && self.player.is_some()
        });
        if !ready {
            return;
        }
        let folder = Self::game_dir().join("replays");
        clean(&folder, state(|s| s.keep).max(1));
        let file = chrono::Local::now().format("%Y-%m-%d_%H.%M.%S.mcpr").to_string();
        let name = if own {
            let own = self.integrated.as_ref();
            own.map(|i| i.world_name.clone()).unwrap_or_default()
        } else {
            let [name, address] = self.kestrel_server_name();
            if name.is_empty() { address } else { name }
        };
        match self.begin_studio_recording(&folder, &file) {
            Ok(path) => state(|s| {
                let mut tape = Tape {
                    serial,
                    path,
                    name,
                    from: Instant::now(),
                    told: 0,
                };
                tape.note();
                s.tape = Some(tape);
            }),
            Err(problem) => log::warn!("This world isn't recorded. {problem}"),
        }
    }

    /// What the player asks for in the list of replays and in the bar below one.
    pub(super) fn kestrel_replay_ask(&mut self, [name, what, words]: [String; 3]) {
        match &*name {
            "replays" => {
                return state(|s| {
                    let (worlds, servers) = what.split_once(' ').unwrap_or_default();
                    (s.worlds, s.servers) = (worlds == "true", servers == "true");
                    s.keep = words.parse::<f64>().unwrap_or(20.) as usize;
                });
            }
            "replay_watch" | "replay_moment" => {
                let moment = words.split_once(' ');
                let moment = moment.and_then(|(at, kind)| Some((at.parse().ok()?, kind.into())));
                state(|s| s.wish = Some((PathBuf::from(&what), moment)));
                let opened = self.open_studio_replay(&what);
                if !opened.is_ok_and(|o| o["ok"] == true) {
                    state(|s| s.wish = None);
                    say("This replay can't be opened. It is damaged, or from another version.");
                }
                return;
            }
            _ => {}
        }
        let Some(filming) = show(|s| s.film.is_some()) else {
            return;
        };
        if filming && name != "replay_film" {
            // The video goes on as it began.
            return;
        }
        let number = what.parse::<f64>().unwrap_or(0.);
        let Some(driver) = &mut self.replay.driver else {
            return;
        };
        let (at, long) = (f64::from(driver.position_ms()), driver.duration_ms());
        match &*name {
            "replay_pause" => self.kestrel_replay_pause(),
            "replay_go" => self.kestrel_replay_go(number * f64::from(long)),
            "replay_skip" => self.kestrel_replay_go(at + number * 1000.),
            "replay_to" => {
                let mark = show(|s| s.marks.get(number as usize).cloned()).flatten();
                if let Some((at, kind)) = mark {
                    self.kestrel_replay_before(f64::from(at), &kind);
                }
            }
            "replay_speed" => driver.set_speed(number.clamp(0.125, 8.)),
            "replay_follow" => {
                let all = self.kestrel_replay_players();
                let id = all.iter().find(|p| p.2 == what).map(|p| p.1);
                self.kestrel_replay_view(match id {
                    None if what.is_empty() => View::Free,
                    None => View::Own,
                    Some(id) => View::With(id),
                });
            }
            "replay_view" => self.kestrel_replay_spot(what != "true"),
            "replay_along" => {
                show(|s| (s.along, s.view) = (s.way.len() > 1, View::Free));
            }
            "replay_film" => {
                if let Err(problem) = self.kestrel_films() {
                    log::warn!("The video can't start. {problem}");
                    say("The video can't start. The game's log says why.");
                }
            }
            _ => {}
        }
        show(|s| s.told = None);
    }
    fn kestrel_replay_pause(&mut self) {
        let Some(driver) = &mut self.replay.driver else {
            return;
        };
        driver.toggle_pause();
        if !driver.is_paused() && driver.is_finished() {
            self.kestrel_replay_go(0.);
        }
    }
    fn kestrel_replay_go(&mut self, to: f64) {
        if let Err(problem) = self.seek_studio_replay(to.max(0.) as u32) {
            log::warn!("The replay can't go there. {problem}");
            say("The replay can't go on. The game's log says why.");
        }
    }
    /// Go to shortly before something happened.
    fn kestrel_replay_before(&mut self, when: f64, kind: &str) {
        let clip = kind == "clip";
        show(|s| s.clip = clip.then_some(when));
        if let Some(driver) = &mut self.replay.driver {
            driver.set_paused(false);
        }
        self.kestrel_replay_go(when - if clip { CLIP } else { LEAD });
    }
    fn kestrel_replay_view(&mut self, view: View) {
        // Out of the head that the camera was in, and behind it.
        let from = self.camera_view(1.);
        show(|s| {
            if view == View::Free
                && (s.view != View::Free || s.along)
                && let Some((at, yaw, pitch)) = from
            {
                let back = if s.along { 0. } else { 3. };
                let up = if s.along { 0. } else { 0.5 };
                let to = ahead([yaw, pitch]);
                s.at = [0, 1, 2].map(|i| at[i] - to[i] * back);
                s.at[1] += up;
                (s.turn, s.pace) = ([yaw, pitch], [0.; 3]);
            }
            (s.view, s.along) = (view, false);
        });
    }
    /// Take the camera's place now into its way, or start the way over.
    fn kestrel_replay_spot(&mut self, clear: bool) {
        let at = self.replay.driver.as_ref().map(|d| d.position_ms());
        let (Some(at), Some((eye, yaw, pitch))) = (at, self.kestrel_replay_eye()) else {
            return;
        };
        show(|s| {
            let at = f64::from(at);
            if clear {
                (s.way, s.along) = (Vec::new(), false);
            } else {
                s.way.retain(|w| (w[0] - at).abs() >= 50.);
                let i = s.way.partition_point(|w| w[0] < at);
                let spot = [at, eye.x, eye.y, eye.z, yaw.into(), pitch.into()];
                s.way.insert(i, spot);
            }
            let line = |w: &Spot| w.map(|n| n.to_string()).join(" ") + "\n";
            put(
                &beside(&s.path, "way"),
                s.way.iter().map(line).collect::<String>(),
            );
        });
    }
    fn kestrel_replay_eye(&mut self) -> Option<(glam::DVec3, f32, f32)> {
        match self.control_camera {
            Some(c) => {
                let p = c.position;
                Some((glam::DVec3::new(p.x, p.y, p.z), c.yaw, c.pitch))
            }
            None => self.camera_view(1.),
        }
    }
    /// Everyone but the player who recorded it: their number, who they are, and their name.
    fn kestrel_replay_players(&self) -> Vec<(u32, u128, String)> {
        let all = self.remote.as_ref().map(|r| r.kestrel_seen());
        let mut all = all.unwrap_or_default();
        all.sort_by(|a, b| a.2.cmp(&b.2));
        all
    }
    /// Follow the player whom the camera looks at, also from far away.
    fn kestrel_replay_aimed(&mut self) {
        let Some((from, yaw, pitch)) = self.kestrel_replay_eye() else {
            return;
        };
        let to = glam::DVec3::from_array(ahead([yaw, pitch]));
        let entities = self.camera_entities();
        let far = |id: u32| {
            let at = glam::DVec3::from_array(entities.view(id)?.position);
            let by = at + glam::DVec3::Y - from;
            let along = by.dot(to);
            // Around the middle of the body, a bit more than it is wide.
            let off = by - to * along;
            let hit = off.x.hypot(off.z) < 0.7 && off.y.abs() < 1.2;
            (hit && (0. ..SIGHT).contains(&along)).then_some(along)
        };
        let all = self.kestrel_replay_players();
        let near = all.iter().filter_map(|p| Some((far(p.0)?, p.1)));
        if let Some((_, who)) = near.min_by(|a, b| a.0.total_cmp(&b.0)) {
            self.kestrel_replay_view(View::With(who));
        }
    }

    /// Whether a replay runs that Kestrel shows.
    pub(in crate::game) fn kestrel_watching(&self) -> bool {
        self.replay.playing()
            && (super::kestrel_stage::staged() || state(|s| s.show.is_some()))
    }
    /// The mouse turned the view. True if a replay runs, where only the free camera follows it.
    pub(super) fn kestrel_replay_turns(&self, x: f64, y: f64) -> bool {
        if !self.kestrel_watching() {
            return false;
        }
        show(|s| {
            if s.view == View::Free && !s.along {
                s.turn[0] += x as f32 * 0.15;
                s.turn[1] = (s.turn[1] + y as f32 * 0.15).clamp(-90., 90.);
            }
        });
        true
    }
    /// An event of the window while a replay runs without a menu. True when it was for that.
    pub(super) fn kestrel_replay_event(&mut self, event: &WindowEvent) -> bool {
        if !self.kestrel_watching() || self.screen != Screen::Playing {
            return false;
        }
        match event {
            WindowEvent::MouseInput { state, button, .. } => {
                let down = *state == ElementState::Pressed;
                let free = show(|s| s.view == View::Free && !s.along) == Some(true);
                if !self.captured {
                    self.capture(true);
                } else if down && *button == MouseButton::Left && free {
                    self.kestrel_replay_aimed();
                }
                true
            }
            WindowEvent::MouseWheel { .. } => true,
            WindowEvent::KeyboardInput { event, .. } => {
                let PhysicalKey::Code(key) = event.physical_key else {
                    return true;
                };
                event.state == ElementState::Pressed && self.kestrel_replay_key(key, event.repeat)
            }
            _ => false,
        }
    }
    pub(super) fn kestrel_replay_key(&mut self, key: KeyCode, repeat: bool) -> bool {
        if !self.kestrel_watching() || self.screen != Screen::Playing {
            return false;
        }
        if repeat {
            return true;
        }
        let Some(driver) = &mut self.replay.driver else {
            return false;
        };
        let at = f64::from(driver.position_ms());
        match key {
            KeyCode::Escape => {
                self.keys.clear();
                self.pause_focus = None;
                self.set_screen(Screen::Paused);
                self.pause_menu = true;
                self.capture(false);
                return true;
            }
            KeyCode::KeyK => {
                self.kestrel_replay_spot(false);
                let views = show(|s| s.way.len()).unwrap_or(0);
                let text = format!("View {views} at {}", clock(at));
                self.send_overlay_message(text.as_str().into());
                return true;
            }
            KeyCode::ArrowLeft => self.kestrel_replay_go(at - 10_000.),
            KeyCode::ArrowRight => self.kestrel_replay_go(at + 10_000.),
            KeyCode::Enter => self.kestrel_replay_pause(),
            KeyCode::ArrowUp => driver.set_speed((driver.speed() * 2.).min(8.)),
            KeyCode::ArrowDown => driver.set_speed((driver.speed() / 2.).max(0.125)),
            _ => return false,
        }
        if let Some(d) = &self.replay.driver {
            let [at, long] = [d.position_ms(), d.duration_ms()].map(|n| clock(n.into()));
            let text = match d.speed() {
                _ if d.is_paused() => format!("Paused at {at} of {long}"),
                1. => format!("{at} of {long}"),
                n => format!("{at} of {long}, speed {n}"),
            };
            self.send_overlay_message(text.as_str().into());
        }
        true
    }

    /// With every frame, before the camera is placed. False if no replay runs.
    pub(super) fn kestrel_watches(&mut self, passed: f64) -> bool {
        if self.kestrel_stage(passed) {
            return true;
        }
        if !self.replay.playing() {
            if state(|s| s.show.take()).is_some() {
                self.control_camera = None;
                self.clock.set_rate(20.);
                self.clock.set_frozen(false);
                seam::shared::FILM.set(0);
                tell(json!({ "replay": { "on": false } }));
            }
            return false;
        }
        let generation = self.replay.generation;
        if let Some((path, moment)) = state(|s| s.wish.take()) {
            let new = Show {
                name: about(&path).1,
                generation,
                marks: marks(&path),
                way: way(&path),
                along: false,
                clip: None,
                view: View::Own,
                at: [0.; 3],
                turn: [0.; 2],
                pace: [0.; 3],
                film: None,
                told: None,
                path,
            };
            state(|s| s.show = Some(new));
            self.capture(true);
            if let Some((at, kind)) = moment {
                self.kestrel_replay_before(at, &kind);
            }
        }
        if show(|s| s.generation) != Some(generation) {
            state(|s| s.show = None);
            return true;
        }
        self.kestrel_replay_camera(passed);
        if show(|s| s.film.is_some()) == Some(false)
            && let Some(driver) = &mut self.replay.driver
        {
            if driver.is_finished() {
                driver.set_paused(true);
            }
            // Everyone in it moves at the speed of the replay.
            let (speed, paused) = (driver.speed() as f32, driver.is_paused());
            self.clock.set_rate(20. * speed);
            self.clock.set_frozen(paused);
        }
        if self.screen != Screen::Playing {
            self.kestrel_replay_tells();
        }
        true
    }
    fn kestrel_replay_camera(&mut self, passed: f64) {
        let plays = self.screen == Screen::Playing;
        let held = |a: Action| f64::from(u8::from(plays && self.keys.held(a)));
        let way = |more: Action, less: Action| held(more) - held(less);
        let (on, side) = (
            way(Action::Forward, Action::Back),
            way(Action::Right, Action::Left),
        );
        let (up, down) = (way(Action::Jump, Action::Sneak), held(Action::Sneak) > 0.);
        let quick = 1. + held(Action::Sprint);
        let time = self.replay.export_driver().map(|d| d.position_ms_f64());
        let Some((view, along)) = show(|s| (s.view, s.along)) else {
            return;
        };
        if down && (along || view != View::Free) {
            // Not down at once as well.
            self.keys.clear();
            return self.kestrel_replay_view(View::Free);
        }
        let who = match view {
            View::With(id) => self.remote.as_ref().and_then(|r| r.kestrel_entity(id)),
            _ => None,
        };
        // They are away for a moment, such as after a death: the player's own view then.
        let own = self.own_entity_id() as u32;
        let from = who.unwrap_or(own);
        if self.remote_camera_id().unwrap_or(own) != from {
            self.remote_set_camera(from as i32);
        }
        let posed = show(|s| match time {
            Some(time) if s.along && !s.way.is_empty() => {
                let [_, x, y, z, yaw, pitch] = between(&s.way, time);
                (s.at, s.turn) = ([x, y, z], [yaw as f32, pitch as f32]);
                true
            }
            _ if s.view == View::Free => {
                let fast = FAST[0] * quick / on.hypot(side).max(1.);
                let (sin, cos) = f64::from(s.turn[0]).to_radians().sin_cos();
                let want = [
                    (-sin * on - cos * side) * fast,
                    up * FAST[1] * quick,
                    (cos * on - sin * side) * fast,
                ];
                let near = 1. - (-passed * 12.).exp();
                for i in 0..3 {
                    s.pace[i] += (want[i] - s.pace[i]) * near;
                    s.at[i] += s.pace[i] * passed;
                }
                true
            }
            _ => false,
        });
        let posed = posed == Some(true);
        self.control_camera = show(|s| ControlCamera {
            position: Vec3::new(s.at[0], s.at[1], s.at[2]),
            yaw: s.turn[0],
            pitch: s.turn[1],
            roll: None,
            fov: None,
        })
        .filter(|_| posed);
        // From out there the player's own body shows, and no hand does.
        let kind = if posed {
            CameraType::ThirdPersonBack
        } else {
            CameraType::FirstPerson
        };
        if self.camera_type != kind {
            self.apply_camera_type(kind);
        }
    }
    fn kestrel_replay_tells(&mut self) {
        let now = Instant::now();
        let due = show(|s| {
            let due = s.told.is_none_or(|t| now - t >= Duration::from_millis(100));
            if due {
                s.told = Some(now);
            }
            due
        });
        let Some(driver) = self.replay.driver.as_ref().filter(|_| due == Some(true)) else {
            return;
        };
        let players = self.kestrel_replay_players();
        let recorder = self.remote.as_ref().and_then(|r| r.kestrel_recorder());
        let (at, long) = (f64::from(driver.position_ms()), f64::from(driver.duration_ms()));
        let part = |ms: f64| if long == 0. { 0. } else { (ms / long).min(1.) };
        let news = show(|s| {
            let moment = |(id, (at, kind)): (usize, &(u32, String))| {
                let name = match &**kind {
                    "death" => "Death",
                    "won" => "Win",
                    "lost" => "Defeat",
                    _ => "Clip",
                };
                let when = f64::from(*at);
                json!({
                    "id": id, "kind": kind, "at": part(when),
                    "name": format!("{name} at {}", clock(when)),
                })
            };
            let own = recorder.clone().unwrap_or("The player".into());
            let follow = match s.view {
                View::Own => own.clone(),
                View::Free => String::new(),
                View::With(id) => {
                    let one = players.iter().find(|p| p.1 == id);
                    one.map_or(String::new(), |p| p.2.clone())
                }
            };
            let names = players.iter().map(|p| p.2.clone()).take(40);
            let film = s.film.as_ref();
            let filmed = film.map_or(0., |f| ((at - f.from) / (f.to - f.from)).clamp(0., 1.));
            json!({
                "on": true, "name": s.name, "at": part(at), "time": clock(at),
                "whole": clock(long), "paused": driver.is_paused(), "busy": false,
                "speed": driver.speed(), "views": s.way.len(), "along": s.along,
                "filming": film.is_some(), "filmed": filmed,
                "clip": s.clip.is_some_and(|c| at < c && at >= c - CLIP - 1.),
                "moments": s.marks.iter().enumerate().map(moment).collect::<Vec<_>>(),
                "follow": follow, "players": std::iter::once(own).chain(names).collect::<Vec<_>>(),
            })
        });
        tell(json!({ "replay": news }));
    }

    /// Save a video, or end the one that is being saved.
    fn kestrel_films(&mut self) -> super::Result<()> {
        if self.export.is_some() {
            self.begin_export_drain("stopped");
            return Ok(());
        }
        let driver = self.replay.driver.as_mut().ok_or("no replay")?;
        let long = f64::from(driver.duration_ms());
        let at = f64::from(driver.position_ms());
        let speed = driver.speed();
        driver.set_paused(false);
        let (from, to, path) = show(|s| {
            let from = if at >= long { 0. } else { at };
            let clip = s.clip.filter(|c| from < *c && from >= c - CLIP - 1.);
            let (from, to) = match &s.way[..] {
                [first, .., last] if s.along => (first[0], last[0]),
                _ => (from, clip.unwrap_or(long)),
            };
            (from, to, s.path.clone())
        })
        .ok_or("no replay")?;
        let size = self.renderer.as_ref().ok_or("no renderer")?;
        // Some programs only take even sizes.
        let size = [size.config.width, size.config.height].map(|n| n & !1);
        self.clock.set_rate(20.);
        self.clock.set_frozen(false);
        self.seek_studio_replay(from as u32)?;
        self.replay.seek_report = false;

        let stem = path.with_extension("");
        let free = |i: &u32| {
            let end = if *i == 1 { String::new() } else { format!(" ({i})") };
            let video = PathBuf::from(format!("{}{end}.avi", stem.display()));
            (!video.exists()).then_some(video)
        };
        let video = (1..1000).find_map(|i| free(&i)).ok_or("no free name")?;
        let name = format!("kestrel-{}", chrono::Local::now().format("%Y%m%d%H%M%S%3f"));
        let frames = ((to - from) / 1000. * f64::from(RATE) / speed).ceil();
        let spec = ExportSpec {
            name,
            size,
            fps: (RATE, 1),
            frames: frames.clamp(1., 216_000.) as u32,
            format: Format::PngSequence,
            hud: false,
        };
        let time = ExportClock::new(spec.fps)?;
        let folder = std::sync::Arc::new(ExportFolder::create(&Self::game_dir(), &spec.name)?);
        let film = Film {
            from,
            to,
            folder: folder.path().into(),
            video: video.clone(),
        };
        show(|s| s.film = Some(film));
        seam::shared::FILM.set(1);
        self.start_film(spec, folder, time, video)
    }
    /// The video is done, or it can't go on.
    pub(in crate::game) fn kestrel_filmed(&mut self, event: &serde_json::Value) {
        if seam::shared::FILM.get() == 0 {
            return;
        }
        seam::shared::FILM.set(0);
        let Some(film) = show(|s| (s.told, s.film.take()).1).flatten() else {
            return;
        };
        state(|s| s.empty = Some(film.folder));
        if event["frames_written"] == 0 {
            let _ = fs::remove_file(&film.video);
        }
        if let Some(driver) = &mut self.replay.driver {
            driver.set_paused(true);
        }
        if event["ok"] != true {
            log::warn!("The video ends early. {}", event["error"]);
            say("The video ends early. The game's log says why.");
        } else if event["state"] == "stopped" {
            say("The video ends where you stopped it. It is in the folder replays.");
        } else {
            say("The video is in the folder replays.");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_camera_passes_all_views_and_turns_the_short_way() {
        let way = [
            [0., 0., 0., 0., 170., 0.],
            [1000., 10., 0., 0., -170., 0.],
            [3000., 10., 5., 0., -90., 100.],
        ];
        assert_eq!(between(&way, -5.), way[0]);
        assert_eq!(between(&way, 9000.), way[2]);
        assert_eq!(between(&way, 1000.)[1..4], way[1][1..4]);
        let half = between(&way, 500.);
        assert!((3. ..7.).contains(&half[1]), "{half:?}");
        assert!((170. ..195.).contains(&half[4]), "{half:?}");
        assert_eq!(between(&way, 2990.)[5], 90.);
    }
    #[test]
    fn old_replays_make_room_but_clips_stay() {
        let dir = tempfile::tempdir().unwrap();
        for (i, seconds) in [60, 60, 1, 60].into_iter().enumerate() {
            let path = dir.path().join(format!("2026-12-0{}_10.00.00.mcpr", i + 1));
            fs::write(&path, "PK").unwrap();
            fs::write(beside(&path, "about"), format!("{seconds} Hub\n")).unwrap();
        }
        let first = dir.path().join("2026-12-01_10.00.00.mcpr");
        fs::write(beside(&first, "marks"), "5 clip\n").unwrap();
        clean(dir.path(), 2);
        let left: Vec<_> = (1..5)
            .filter(|i| dir.path().join(format!("2026-12-0{i}_10.00.00.mcpr")).exists())
            .collect();
        assert_eq!(left, [1]);
        assert_eq!((clock(61_500.), about(&first)), ("1:01".into(), (60, "Hub".into())));
    }
}
