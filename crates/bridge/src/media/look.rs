//! Asks Windows what plays and passes on what the player wants.
use super::*;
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

pub fn look(asked: &mpsc::Receiver<Do>, to: &Weak<Mutex<Now>>, seen: &AtomicBool) {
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
