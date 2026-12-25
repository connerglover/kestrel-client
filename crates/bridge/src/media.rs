//! What plays on this computer, for the media player in the pause menu. Windows
//! tells and controls it, on a thread that only runs while something needs to know.
//! Nothing about it is kept, logged or shown to plugins.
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
/// Whether a program makes the sound of this app. `own` is its id, if it has one.
fn belongs(app: &str, own: &str, program: &str) -> bool {
    (!own.is_empty() && own.eq_ignore_ascii_case(app)) || stem(app) == stem(program)
}

use windows::{
    ApplicationModel::AppInfo,
    Media::{
        Control::{
            GlobalSystemMediaTransportControlsSession as Session,
            GlobalSystemMediaTransportControlsSessionManager as Manager,
            GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
        },
        MediaPlaybackAutoRepeatMode as Repeat,
    },
    Storage::Streams::DataReader,
    Win32::{
        Foundation::CloseHandle,
        Media::Audio::{
            IAudioSessionControl2, IAudioSessionManager2, IMMDeviceEnumerator, ISimpleAudioVolume,
            MMDeviceEnumerator, eConsole, eRender,
        },
        Storage::Packaging::Appx::GetApplicationUserModelId,
        System::{
            Com::{CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx},
            Threading::{
                OpenProcess, PROCESS_NAME_FORMAT, PROCESS_QUERY_LIMITED_INFORMATION,
                QueryFullProcessImageNameW,
            },
        },
    },
    core::{HSTRING, Interface, PWSTR, Result},
};

/// Pictures larger than this are left out.
const PICTURE: u64 = 8 << 20;
/// Windows counts time in steps of 100 nanoseconds, and dates from 1601.
const TICKS: f64 = 1e7;
const FROM_1601: f64 = 11_644_473_600.;

/// The id and program of a process.
fn who(process: u32) -> Option<(String, String)> {
    let (mut own, mut program) = ([0u16; 256], [0u16; 1024]);
    // SAFETY: the buffers outlive the calls and their sizes are passed along.
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, process).ok()?;
        let mut length = own.len() as u32;
        let id = GetApplicationUserModelId(handle, &mut length, Some(PWSTR(own.as_mut_ptr())));
        let id = if id.0 == 0 { length.max(1) - 1 } else { 0 };
        let mut length = program.len() as u32;
        let name = PWSTR(program.as_mut_ptr());
        let named = QueryFullProcessImageNameW(handle, PROCESS_NAME_FORMAT(0), name, &mut length);
        let _ = CloseHandle(handle);
        named.ok()?;
        let text = |all: &[u16], n: u32| String::from_utf16_lossy(&all[..n as usize]);
        Some((text(&own, id), text(&program, length)))
    }
}
/// The sounds an app makes, each with its own volume.
fn voices(app: &str) -> Result<Vec<ISimpleAudioVolume>> {
    let mut all = Vec::new();
    // SAFETY: this thread has COM, and nothing here passes memory of its own.
    unsafe {
        let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let device = devices.GetDefaultAudioEndpoint(eRender, eConsole)?;
        let sessions = device
            .Activate::<IAudioSessionManager2>(CLSCTX_ALL, None)?
            .GetSessionEnumerator()?;
        for i in 0..sessions.GetCount()? {
            let session = sessions.GetSession(i)?;
            let process = session.cast::<IAudioSessionControl2>()?.GetProcessId();
            let known = process.ok().filter(|p| *p != 0).and_then(who);
            if known.is_some_and(|(own, program)| belongs(app, &own, &program)) {
                all.push(session.cast()?);
            }
        }
    }
    Ok(all)
}

/// The picture of what plays, if the app offers one.
fn fetch(session: &Session) -> Option<Vec<u8>> {
    let about = session.TryGetMediaPropertiesAsync().ok()?.join().ok()?;
    let stream = about.Thumbnail().ok()?.OpenReadAsync().ok()?.join().ok()?;
    let size = stream.Size().ok().filter(|s| (1..=PICTURE).contains(s))?;
    let reader = DataReader::CreateDataReader(&stream).ok()?;
    let read = reader.LoadAsync(size as u32).ok()?.join().ok()?;
    let mut bytes = vec![0; read as usize];
    reader.ReadBytes(&mut bytes).ok()?;
    Some(bytes)
}

/// What the thread remembers between two looks.
#[derive(Default)]
struct Mind {
    app: String,
    names: Vec<(String, String)>,
    /// The song whose picture was fetched, how often and what it was.
    song: (String, String, String),
    tries: u32,
    next: Option<Instant>,
    bytes: Vec<u8>,
    seek: Option<f64>,
}
impl Mind {
    fn name(&mut self, id: &str) -> String {
        if let Some(known) = self.names.iter().find(|n| n.0 == id) {
            return known.1.clone();
        }
        let info = AppInfo::GetFromAppUserModelId(&HSTRING::from(id));
        let name = info.and_then(|i| i.DisplayInfo()?.DisplayName());
        let name = name.map(|n| n.to_string()).unwrap_or_default();
        let name = if name.trim().is_empty() {
            plain_name(id)
        } else {
            name
        };
        self.names.push((id.into(), name.clone()));
        name
    }
    /// A new picture for this song. Apps often offer it a little later than the
    /// title, and until then the one of the song before.
    fn cover(&mut self, session: &Session, now: &Now) -> Option<Option<Arc<Picture>>> {
        let song = (now.app.clone(), now.title.clone(), now.artist.clone());
        let new = song != self.song;
        if new {
            self.song = song;
            self.tries = 0;
            self.next = None;
        }
        if self.tries >= 4 || self.next.is_some_and(|n| n > Instant::now()) {
            return None;
        }
        self.tries += 1;
        self.next = Some(Instant::now() + Duration::from_millis(1200));
        let bytes = fetch(session).unwrap_or_default();
        if bytes == self.bytes {
            return None;
        }
        self.bytes = bytes;
        let picture = kestrel_interface::theme::decode_small(&self.bytes, [320, 320]);
        Some(picture.ok().map(Arc::new))
    }
    fn carry_out(&mut self, session: &Session, ask: Do) -> Result<()> {
        match ask {
            Do::Toggle => drop(session.TryTogglePlayPauseAsync()?.join()),
            Do::Next => drop(session.TrySkipNextAsync()?.join()),
            Do::Previous => drop(session.TrySkipPreviousAsync()?.join()),
            Do::Shuffle => {
                let on = session.GetPlaybackInfo()?.IsShuffleActive()?.Value()?;
                drop(session.TryChangeShuffleActiveAsync(!on)?.join());
            }
            Do::Repeat => {
                let mode = session.GetPlaybackInfo()?.AutoRepeatMode()?.Value()?;
                let mode = if mode == Repeat::None {
                    Repeat::List
                } else {
                    Repeat::None
                };
                drop(session.TryChangeAutoRepeatModeAsync(mode)?.join());
            }
            Do::Volume(to) => {
                for voice in voices(&self.app)? {
                    // SAFETY: no event context is passed.
                    unsafe { voice.SetMasterVolume(to, std::ptr::null())? };
                }
            }
            Do::App(_) | Do::Seek(_) => {}
        }
        Ok(())
    }
}

fn read(session: &Session, now: &mut Now) -> Result<()> {
    let about = session.TryGetMediaPropertiesAsync()?.join()?;
    now.title = about.Title()?.to_string();
    now.artist = about.Artist()?.to_string();
    let info = session.GetPlaybackInfo()?;
    now.playing = info.PlaybackStatus()? == Status::Playing;
    let on = |done: Result<bool>| done.unwrap_or(false);
    now.shuffle = on(info.IsShuffleActive().and_then(|s| s.Value()));
    let repeat = info.AutoRepeatMode().and_then(|r| r.Value());
    now.repeat = repeat.is_ok_and(|r| r != Repeat::None);
    let can = info.Controls()?;
    now.can = Can {
        toggle: on(can.IsPlayPauseToggleEnabled())
            || on(can.IsPlayEnabled())
            || on(can.IsPauseEnabled()),
        next: on(can.IsNextEnabled()),
        previous: on(can.IsPreviousEnabled()),
        seek: on(can.IsPlaybackPositionEnabled()),
        shuffle: on(can.IsShuffleEnabled()),
        repeat: on(can.IsRepeatEnabled()),
    };
    let time = session.GetTimelineProperties()?;
    let start = time.StartTime()?.Duration;
    now.long = (time.EndTime()?.Duration - start) as f64 / TICKS;
    now.at = (time.Position()?.Duration - start) as f64 / TICKS;
    // Apps rarely say where they are, so what passed since then is added.
    now.told = time.LastUpdatedTime()?.UniversalTime;
    let told = now.told as f64 / TICKS - FROM_1601;
    let today = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    let ago = today.map_or(0., |t| t.as_secs_f64() - told);
    if now.playing && (0. ..86400.).contains(&ago) {
        now.at += ago;
    }
    now.since = Some(Instant::now());
    Ok(())
}

fn look(asked: &mpsc::Receiver<Do>, to: &Weak<Mutex<Now>>, seen: &AtomicBool) {
    // SAFETY: this thread is Kestrel's own and ends after its last use of COM.
    let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    let Ok(manager) = Manager::RequestAsync().and_then(|m| m.join()) else {
        return;
    };
    let mut mind = Mind::default();
    let mut asks = Vec::new();
    loop {
        let sessions: Vec<_> = { manager.GetSessions().into_iter().flatten() }
            .filter_map(|s| Some((s.SourceAppUserModelId().ok()?.to_string(), s)))
            .collect();
        for ask in &asks {
            if let Do::App(id) = ask {
                mind.app = id.clone();
            }
        }
        if !sessions.iter().any(|s| s.0 == mind.app) {
            let first = manager.GetCurrentSession();
            let first = first.and_then(|s| s.SourceAppUserModelId());
            let first = first.map(|s| s.to_string());
            let first = first.ok().or_else(|| Some(sessions.first()?.0.clone()));
            mind.app = first.unwrap_or_default();
        }
        let session = sessions.iter().find(|s| s.0 == mind.app).map(|s| &s.1);
        let any = sessions.iter().any(|s| {
            let status = s.1.GetPlaybackInfo().and_then(|p| p.PlaybackStatus());
            status.is_ok_and(|s| s == Status::Playing)
        });
        let shown = seen.load(Relaxed);
        let mut now = Now {
            app: mind.app.clone(),
            ..Now::default()
        };
        let mut cover = Some(None);
        if let Some(session) = session.filter(|_| shown) {
            for ask in asks.drain(..) {
                match ask {
                    // Only where the pointer stops. Some apps stutter otherwise.
                    Do::Seek(at) => mind.seek = Some(at),
                    ask => drop(mind.carry_out(session, ask)),
                }
            }
            if read(session, &mut now).is_ok() {
                cover = mind.cover(session, &now);
            }
            for (id, _) in &sessions {
                let name = mind.name(id);
                if !now.apps.iter().any(|a| a.0 == *id) {
                    now.apps.push((id.clone(), name));
                }
            }
            let voices = voices(&mind.app).unwrap_or_default();
            // SAFETY: only reads a number.
            now.volume = voices
                .first()
                .and_then(|v| unsafe { v.GetMasterVolume() }.ok());
        } else {
            mind.song = Default::default();
            mind.bytes.clear();
        }
        asks.clear();
        let long = now.long;
        {
            let Some(shared) = to.upgrade() else { return };
            let Ok(mut old) = shared.lock() else { return };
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
        }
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
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {
                if let (Some(at), Some(session)) = (mind.seek.take(), session) {
                    let to = (at * long * TICKS) as i64;
                    let start = session.GetTimelineProperties().and_then(|t| t.StartTime());
                    let to = to + start.map_or(0, |s| s.Duration);
                    let done = session.TryChangePlaybackPositionAsync(to);
                    let _ = done.and_then(|d| d.join());
                }
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => return,
        }
    }
}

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
        for what in [
            "playing", "volume", "can_seek", "can_next", "whole", "picture",
        ] {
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
    }
}
