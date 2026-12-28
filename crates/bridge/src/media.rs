//! What plays on this computer, for the media player in the pause menu. Windows or the
//! Linux desktop tells and controls it, on a thread that only runs while something needs to know.
//! Nothing about it is kept, logged or shown to plugins.
#![cfg_attr(target_os = "macos", allow(dead_code, unused_imports))]
use kestrel_interface::{Value, theme::Picture};
use std::{
    sync::{
        Arc, Mutex, Weak,
        atomic::{AtomicBool, Ordering::Relaxed},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};

/// Seconds between two looks.
const LOOK: Duration = Duration::from_millis(250);
/// The same while nothing shows it.
const REST: Duration = Duration::from_secs(1);
/// Seconds of silence before anything else may play again, since apps pause between songs.
const SILENCE: Duration = Duration::from_secs(4);
/// How long a place or volume the player chose counts more than what Windows says.
const KEEP: Duration = Duration::from_millis(900);
/// Some apps say where they are every five seconds only, also after a jump.
const SLOW: Duration = Duration::from_secs(8);

#[derive(Clone, Debug, PartialEq)]
enum Do {
    App(String),
    Toggle,
    Next,
    Previous,
    Shuffle,
    Repeat,
    /// From 0 to 1, like the volume.
    Seek(f64),
    Volume(f32),
}

/// What the app in use allows.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Can {
    toggle: bool,
    next: bool,
    previous: bool,
    seek: bool,
    shuffle: bool,
    repeat: bool,
}
#[derive(Clone, Default)]
struct Now {
    /// The id and name of each app that plays something.
    apps: Vec<(String, String)>,
    app: String,
    title: String,
    artist: String,
    playing: bool,
    /// When any app last played something.
    loud: Option<Instant>,
    shuffle: bool,
    repeat: bool,
    can: Can,
    /// In seconds, and when that was.
    at: f64,
    since: Option<Instant>,
    long: f64,
    volume: Option<f32>,
    /// Goes up with each new picture.
    cover: u32,
    picture: Option<Arc<Picture>>,
    /// When the player last moved a slider.
    chosen: Option<Instant>,
    /// When the app last said where it is, in Windows' time.
    told: i64,
    /// When the player chose a place, and `told` back then.
    sought: Option<(Instant, i64)>,
}
impl Now {
    fn place(&self) -> f64 {
        let run = self.since.filter(|_| self.playing);
        let run = run.map_or(0., |s| s.elapsed().as_secs_f64());
        (self.at + run).clamp(0., self.long.max(0.))
    }
}

struct Open {
    now: Arc<Mutex<Now>>,
    /// The thread ends once this is gone.
    ask: mpsc::Sender<Do>,
    /// Whether anything shows it.
    seen: Arc<AtomicBool>,
}
#[derive(Default)]
pub struct Media {
    open: Option<Open>,
    /// Which picture the menu has.
    shown: u32,
    /// Pictures get another number each time, also after the thread started again.
    before: u32,
}

/// Minutes and seconds, with hours for something long.
pub fn clock(seconds: f64) -> String {
    let s = seconds.max(0.) as u64;
    match s / 3600 {
        0 => format!("{}:{:02}", s / 60, s % 60),
        h => format!("{h}:{:02}:{:02}", s / 60 % 60, s % 60),
    }
}

impl Media {
    /// Start or stop looking, for something that shows it or only to know
    /// whether anything plays.
    pub fn want(&mut self, shown: bool, asked: bool) {
        let wanted = shown || asked;
        if let Some(open) = &self.open {
            open.seen.store(shown, Relaxed);
        }
        if wanted == self.open.is_some() {
            return;
        }
        self.open = None;
        if !wanted {
            return;
        }
        self.before = self.shown;
        let first = Now {
            cover: self.before,
            ..Now::default()
        };
        let (ask, asked) = mpsc::channel();
        let now = Arc::new(Mutex::new(first));
        let to = Arc::downgrade(&now);
        let seen = Arc::new(AtomicBool::new(shown));
        let own = seen.clone();
        let started = thread::Builder::new()
            .name("kestrel-media".into())
            .spawn(move || look(&asked, &to, &own));
        if started.is_ok() {
            self.open = Some(Open { now, ask, seen });
        }
    }
    /// Carry out one of the theme's actions.
    pub fn act(&mut self, what: &str, value: &Value) {
        let Some(open) = &self.open else { return };
        let at = value.num().unwrap_or(0.).clamp(0., 1.);
        let ask = match what {
            "play" => Do::Toggle,
            "next" => Do::Next,
            "previous" => Do::Previous,
            "shuffle" => Do::Shuffle,
            "repeat" => Do::Repeat,
            "seek" => Do::Seek(at),
            "volume" => Do::Volume(at as f32),
            "app" => Do::App(value.text().to_string()),
            _ => return,
        };
        if let Ok(mut now) = open.now.lock() {
            // Sliders follow the pointer without waiting for the app.
            match ask {
                Do::Seek(at) => {
                    now.at = at * now.long;
                    now.since = Some(Instant::now());
                    now.chosen = now.since;
                    now.sought = Some((Instant::now(), now.told));
                }
                Do::Volume(to) => {
                    now.volume = Some(to);
                    now.chosen = Some(Instant::now());
                }
                _ => {}
            }
        }
        let _ = open.ask.send(ask);
    }
    /// Whether the player listens to something, in any app.
    pub fn plays(&self) -> bool {
        let now = self.open.as_ref().and_then(|o| o.now.lock().ok());
        now.is_some_and(|n| n.loud.is_some_and(|l| l.elapsed() < SILENCE))
    }
    /// A picture that the menu doesn't have yet, with its name.
    pub fn picture(&mut self) -> Option<(String, Arc<Picture>)> {
        let now = self.open.as_ref()?.now.lock().ok()?;
        if now.cover == self.shown {
            return None;
        }
        self.shown = now.cover;
        Some((cover(now.cover), now.picture.clone()?))
    }
    /// What themes see. Empty while nothing plays.
    pub fn data(&self) -> Value {
        let now = self.open.as_ref().and_then(|o| o.now.lock().ok());
        let Some(now) = now.filter(|n| !n.apps.is_empty()) else {
            return Value::Null;
        };
        let apps = now.apps.iter().map(|(id, name)| {
            Value::map([
                ("id", id.as_str().into()),
                ("name", name.as_str().into()),
                ("on", (*id == now.app).into()),
            ])
        });
        let at = now.place();
        let part = if now.long > 0. { at / now.long } else { 0. };
        let title = if now.title.is_empty() {
            "Unknown title"
        } else {
            &now.title
        };
        let picture = match &now.picture {
            Some(_) if self.shown == now.cover => cover(now.cover),
            _ => String::new(),
        };
        let volume = now.volume.map_or(Value::Null, |v| f64::from(v).into());
        let whole = if now.long > 0. {
            clock(now.long)
        } else {
            String::new()
        };
        Value::map([
            ("apps", apps.collect()),
            ("title", title.into()),
            ("artist", now.artist.as_str().into()),
            ("picture", picture.as_str().into()),
            ("playing", now.playing.into()),
            ("shuffle", now.shuffle.into()),
            ("repeat", now.repeat.into()),
            ("at", part.into()),
            ("now", clock(at).as_str().into()),
            ("whole", whole.as_str().into()),
            ("volume", volume),
            ("can_play", now.can.toggle.into()),
            ("can_next", now.can.next.into()),
            ("can_previous", now.can.previous.into()),
            ("can_seek", (now.can.seek && now.long > 0.).into()),
            ("can_shuffle", now.can.shuffle.into()),
            ("can_repeat", now.can.repeat.into()),
        ])
    }
}
fn cover(n: u32) -> String {
    format!("{}cover {n}", kestrel_interface::gpu::LIVE)
}

/// Firefox names itself by a number that depends on where it is installed.
const NAMES: &[(&str, &str, &str)] = &[
    ("308046b0af4a39cb", "firefox", "Firefox"),
    ("msedge", "msedge", "Microsoft Edge"),
    ("chrome", "chrome", "Google Chrome"),
];
/// The part of an app's id that also names its program, in lowercase.
fn stem(id: &str) -> String {
    let id = id.to_lowercase();
    let id = id.rsplit(['\\', '/']).next().unwrap_or_default();
    let id = id.strip_suffix(".exe").unwrap_or(id);
    // Chrome adds the profile, as in Chrome.UserData.Profile1.
    let id = id.split(".userdata.").next().unwrap_or(id);
    NAMES
        .iter()
        .find(|n| n.0 == id)
        .map_or(id, |n| n.1)
        .to_string()
}
/// A name to show for an app that Windows has none for.
fn plain_name(id: &str) -> String {
    let stem = stem(id);
    if let Some(known) = NAMES.iter().find(|n| n.1 == stem) {
        return known.2.into();
    }
    let last = stem.rsplit(['!', '.']).next().unwrap_or(&stem);
    let mut letters = last.chars();
    letters.next().map_or("App".into(), |c| {
        c.to_uppercase().chain(letters).collect::<String>()
    })
}
#[cfg(any(windows, test))]
/// Whether a program makes the sound of this app. `own` is its id, if it has one.
fn belongs(app: &str, own: &str, program: &str) -> bool {
    (!own.is_empty() && own.eq_ignore_ascii_case(app)) || stem(app) == stem(program)
}

/// Which app is shown: the one that started last, until it stops while another plays.
#[derive(Default)]
struct Chosen {
    app: String,
    /// The player chose it and it hasn't played since.
    picked: bool,
    /// When each app last played.
    heard: Vec<(String, Instant)>,
}
impl Chosen {
    fn pick(&mut self, id: &str) {
        self.app = id.into();
        self.picked = true;
    }
    /// Look at all apps and whether they play, the likeliest first.
    fn follow(&mut self, apps: &[(String, bool)], now: Instant) {
        self.heard.retain(|h| now - h.1 < SILENCE);
        let recent = |id: &str| self.heard.iter().any(|h| h.0 == id);
        let started = { apps.iter() }.find(|a| a.1 && a.0 != self.app && !recent(&a.0));
        let here = apps.iter().any(|a| a.0 == self.app);
        let stay = here && (self.picked || recent(&self.app));
        let plays = apps.iter().find(|a| a.1 && !stay);
        let next = started.or(plays).or(apps.first().filter(|_| !here));
        if let Some((id, _)) = next.filter(|n| n.0 != self.app) {
            self.app.clone_from(id);
            self.picked = false;
        }
        for (id, _) in apps.iter().filter(|a| a.1) {
            self.heard.retain(|h| h.0 != *id);
            self.heard.push((id.clone(), now));
            self.picked &= *id != self.app;
        }
    }
}

/// Pass on what a look found out. `cover` is a new picture, or that there is none now,
/// and `any` whether any app plays. Returns whether someone still wants to know.
fn publish(
    to: &Weak<Mutex<Now>>,
    mut now: Now,
    cover: Option<Option<Arc<Picture>>>,
    any: bool,
) -> bool {
    let Some(shared) = to.upgrade() else {
        return false;
    };
    let Ok(mut old) = shared.lock() else {
        return false;
    };
    if old.chosen.is_some_and(|c| c.elapsed() < KEEP) && old.app == now.app {
        (now.at, now.since) = (old.at, old.since);
        now.volume = now.volume.and(old.volume);
        now.chosen = old.chosen;
        now.sought = old.sought;
    } else if let Some((when, told)) = old.sought
        && (when.elapsed() < SLOW && told == now.told)
        && (&old.app, &old.title) == (&now.app, &now.title)
    {
        (now.at, now.since) = (old.at, old.since);
        now.sought = old.sought;
    }
    now.loud = if any { Some(Instant::now()) } else { old.loud };
    now.cover = old.cover;
    now.picture = old.picture.take();
    if let Some(new) = cover
        && (new.is_some() || now.picture.is_some())
    {
        now.cover += 1;
        now.picture = new;
    }
    *old = now;
    true
}
/// Wait for what the player wants until it is time for the next look. Returns whether
/// there is something, or nothing at all once nobody listens.
fn listen(asked: &mpsc::Receiver<Do>, asks: &mut Vec<Do>, shown: bool) -> Option<bool> {
    match asked.recv_timeout(if shown { LOOK } else { REST }) {
        Ok(first) => {
            asks.push(first);
            asks.extend(asked.try_iter());
            // Of a moving slider only the last place counts.
            let last = asks.iter().rposition(|a| matches!(a, Do::Volume(_)));
            let mut i = 0;
            asks.retain(|a| {
                i += 1;
                !matches!(a, Do::Volume(_)) || Some(i - 1) == last
            });
            Some(true)
        }
        Err(mpsc::RecvTimeoutError::Timeout) => Some(false),
        Err(mpsc::RecvTimeoutError::Disconnected) => None,
    }
}

#[cfg_attr(target_os = "linux", path = "media/linux.rs")]
#[cfg(any(windows, target_os = "linux"))]
mod look;
#[cfg(any(windows, target_os = "linux"))]
use look::look;
/// Nobody is asked elsewhere, so nothing ever plays there.
#[cfg(not(any(windows, target_os = "linux")))]
fn look(_: &mpsc::Receiver<Do>, _: &Weak<Mutex<Now>>, _: &AtomicBool) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn apps_are_matched_with_the_programs_that_make_their_sound() {
        let packaged = "SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify";
        assert!(belongs(packaged, packaged, r"C:\Apps\Spotify.exe"));
        assert!(belongs("Spotify.exe", "", r"C:\Apps\Spotify.exe"));
        assert!(belongs("MSEdge", "", r"C:\Edge\msedge.exe"));
        assert!(belongs("Chrome.UserData.Profile1", "", r"C:\c\chrome.exe"));
        assert!(belongs("308046B0AF4A39CB", "", r"C:\Mozilla\firefox.exe"));
        assert!(!belongs("Chrome", "", r"C:\Mozilla\firefox.exe"));
        let names = ["308046B0AF4A39CB", "vlc.exe", "A.B_x!Music", ""].map(plain_name);
        assert_eq!(names, ["Firefox", "Vlc", "Music", "App"]);
        assert_eq!([71., 3725., -1.].map(clock), ["1:11", "1:02:05", "0:00"]);
    }

    #[test]
    fn the_app_that_plays_is_shown() {
        let mut chosen = Chosen::default();
        let start = Instant::now();
        let mut look = |second: u64, a: bool, b: bool, pick: &str| {
            if !pick.is_empty() {
                chosen.pick(pick);
            }
            let apps = [("a".to_string(), a), ("b".to_string(), b)];
            chosen.follow(&apps, start + Duration::from_secs(second));
            chosen.app.clone()
        };
        assert_eq!(look(0, false, false, ""), "a", "Something, if none plays");
        assert_eq!(look(1, false, true, ""), "b", "The only one that plays");
        assert_eq!(look(2, true, true, ""), "a", "The one that started last");
        assert_eq!(look(3, false, true, ""), "a", "Between two songs");
        assert_eq!(look(4, true, true, ""), "a");
        assert_eq!(look(5, true, true, "b"), "b", "The player's choice");
        assert_eq!(look(6, false, true, ""), "b");
        assert_eq!(look(7, true, true, ""), "b", "The next song isn't a start");
        assert_eq!(look(8, true, false, ""), "b");
        assert_eq!(look(12, true, false, ""), "a", "The other one stopped");
        assert_eq!(look(13, true, false, "b"), "b", "Chosen to go on there");
        assert_eq!(look(16, true, false, ""), "b");
        chosen.follow(&[("a".into(), false)], start + Duration::from_secs(17));
        assert_eq!(chosen.app, "a", "The chosen app closed");
    }

    /// Set KESTREL_MEDIA_TEST to the id of an app that plays something. Only
    /// that one is touched.
    #[test]
    #[ignore = "needs an app that plays something"]
    fn a_real_app_can_be_controlled() {
        let id = std::env::var("KESTREL_MEDIA_TEST").unwrap();
        let mut media = Media::default();
        media.want(true, false);
        let wait = |media: &mut Media, what: &str, test: &dyn Fn(&Value) -> bool| {
            let end = Instant::now() + Duration::from_secs(8);
            while !test(&media.data()) {
                assert!(Instant::now() < end, "It never {what}.");
                media.picture();
                thread::sleep(Duration::from_millis(50));
            }
        };
        wait(&mut media, "started", &|d| {
            d.field("apps")
                .list()
                .iter()
                .any(|a| *a.field("id").text() == *id)
        });
        media.act("app", &id.as_str().into());
        wait(&mut media, "was chosen", &|d| {
            let on = |a: &Value| a.field("on").truthy() && *a.field("id").text() == *id;
            d.field("apps").list().iter().any(on) && !d.field("whole").text().is_empty()
        });
        let now = |media: &Media, what: &str| media.data().field(what);
        println!("{:?}", now(&media, "title").text());
        for what in ["playing", "volume", "can_seek", "can_next", "whole"] {
            println!("{what}: {:?}", now(&media, what));
        }
        let was = now(&media, "playing").truthy();
        media.act("play", &Value::Null);
        wait(&mut media, "stopped or went on", &|d| {
            d.field("playing").truthy() != was
        });
        media.act("play", &Value::Null);
        wait(&mut media, "went back", &|d| {
            d.field("playing").truthy() == was
        });
        media.act("volume", &0.25.into());
        thread::sleep(Duration::from_millis(1500));
        assert!((now(&media, "volume").num().unwrap() - 0.25).abs() < 0.01);
        media.act("seek", &0.5.into());
        // Longer than an app takes to say where it is.
        for _ in 0..40 {
            thread::sleep(Duration::from_millis(200));
            assert!((now(&media, "at").num().unwrap() - 0.5).abs() < 0.1);
        }
        println!("picture: {:?}", now(&media, "picture"));
    }
}
