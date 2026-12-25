//! What the player is doing, for their Discord profile. This talks to the Discord app
//! on the same computer and to nothing else, and only while the plugin for it is on.
use serde_json::json;
use std::{
    io::{Error, ErrorKind, Read, Result, Write},
    sync::mpsc::{RecvTimeoutError, Sender, channel},
    thread,
    time::{Duration, Instant, SystemTime},
};

/// The app that Discord names, for builds that have one of their own.
const APP: Option<&str> = option_env!("KESTREL_DISCORD");
/// Discord takes a new status every 15 seconds. It is also how often to look for Discord.
const REST: Duration = Duration::from_secs(15);
const SOON: Duration = Duration::from_millis(100);
const HELLO: u32 = 0;
const FRAME: u32 = 1;
const PING: u32 = 3;
const PONG: u32 = 4;
const LONGEST: u32 = 64 * 1024;

trait Line: Read + Write {}
impl<T: Read + Write> Line for T {}

#[derive(Clone, Debug, PartialEq)]
struct Status {
    app: String,
    text: String,
}

/// Dropping it takes the status away.
#[derive(Default)]
pub struct Discord {
    to: Option<Sender<Status>>,
    last: Option<Status>,
}
impl Discord {
    /// Show this, or nothing. `app` is the number the player entered, if any.
    pub fn show(&mut self, now: Option<(&str, String)>) {
        let now = now.and_then(|(app, text)| {
            let app = Some(app.trim()).filter(|a| !a.is_empty()).or(APP)?;
            let number = app.bytes().all(|b| b.is_ascii_digit());
            number.then(|| Status {
                app: app.into(),
                text,
            })
        });
        if now == self.last {
            return;
        }
        // Another app needs another connection.
        if now.as_ref().map(|n| &n.app) != self.last.as_ref().map(|l| &l.app) {
            self.to = None;
        }
        self.last = now.clone();
        if let Some(status) = now {
            let to = self.to.get_or_insert_with(|| begin(connect));
            // The thread only ends when this side does.
            let _ = to.send(status);
        }
    }
}

fn begin(find: fn() -> Option<Box<dyn Line>>) -> Sender<Status> {
    let (to, from) = channel::<Status>();
    let start = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH);
    let start = start.map_or(0, |t| t.as_secs());
    let work = move || {
        let mut line: Option<Box<dyn Line>> = None;
        let mut want = None;
        let mut next = Instant::now();
        loop {
            let left = next.saturating_duration_since(Instant::now());
            match from.recv_timeout(left) {
                Ok(newer) => want = Some(newer),
                // Again even without news, in case Discord started since.
                Err(RecvTimeoutError::Timeout) => {
                    if let Some(status) = &want
                        && tell(&mut line, find, status, start).is_err()
                    {
                        line = None;
                    }
                    next = Instant::now() + if want.is_some() { REST } else { SOON };
                }
                Err(RecvTimeoutError::Disconnected) => return,
            }
        }
    };
    let _ = thread::Builder::new()
        .name("kestrel-discord".into())
        .spawn(work);
    to
}

fn tell(
    line: &mut Option<Box<dyn Line>>,
    find: fn() -> Option<Box<dyn Line>>,
    status: &Status,
    start: u64,
) -> Result<()> {
    if line.is_none() {
        let mut new = find().ok_or(ErrorKind::NotFound)?;
        send(&mut new, HELLO, &json!({"v": 1, "client_id": status.app}))?;
        hear(&mut new)?;
        *line = Some(new);
    }
    let line = line.as_mut().ok_or(ErrorKind::NotConnected)?;
    let activity = json!({"details": status.text, "timestamps": {"start": start}});
    let args = json!({"pid": std::process::id(), "activity": activity});
    let ask = json!({"cmd": "SET_ACTIVITY", "args": args, "nonce": "1"});
    send(line, FRAME, &ask)?;
    hear(line)
}
fn send(line: &mut impl Write, kind: u32, what: &serde_json::Value) -> Result<()> {
    let text = what.to_string();
    let mut all = kind.to_le_bytes().to_vec();
    all.extend((text.len() as u32).to_le_bytes());
    all.extend(text.as_bytes());
    line.write_all(&all)
}
/// Wait for an answer. What it says doesn't matter, only that it isn't goodbye.
fn hear(line: &mut (impl Read + Write)) -> Result<()> {
    loop {
        let mut head = [0; 8];
        line.read_exact(&mut head)?;
        let [a, b, c, d, rest @ ..] = head;
        let (kind, length) = (u32::from_le_bytes([a, b, c, d]), u32::from_le_bytes(rest));
        if length > LONGEST {
            return Err(Error::from(ErrorKind::InvalidData));
        }
        let mut text = vec![0; length as usize];
        line.read_exact(&mut text)?;
        match kind {
            FRAME => return Ok(()),
            PING => {
                let text = serde_json::from_slice(&text).unwrap_or_default();
                send(line, PONG, &text)?;
            }
            _ => return Err(Error::from(ErrorKind::ConnectionAborted)),
        }
    }
}

#[cfg(windows)]
fn connect() -> Option<Box<dyn Line>> {
    (0..10).find_map(|n| {
        let name = format!(r"\\.\pipe\discord-ipc-{n}");
        let file = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(name);
        Some(Box::new(file.ok()?) as Box<dyn Line>)
    })
}
#[cfg(unix)]
fn connect() -> Option<Box<dyn Line>> {
    let home = |name: &str| std::env::var_os(name).map(std::path::PathBuf::from);
    let folders = ["XDG_RUNTIME_DIR", "TMPDIR"].into_iter().filter_map(home);
    let folders: Vec<_> = folders.chain(["/tmp".into()]).collect();
    // The last two are Discord from Flatpak and Snap.
    let inside = ["", "app/com.discordapp.Discord", "snap.discord"];
    let all = folders.iter().flat_map(|f| inside.map(|i| f.join(i)));
    let mut all = all.flat_map(|f| (0..10).map(move |n| f.join(format!("discord-ipc-{n}"))));
    all.find_map(|at| {
        let line = std::os::unix::net::UnixStream::connect(at).ok()?;
        Some(Box::new(line) as Box<dyn Line>)
    })
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::os::unix::net::UnixStream;

    fn read(line: &mut UnixStream) -> (u32, serde_json::Value) {
        let mut head = [0; 8];
        line.read_exact(&mut head).unwrap();
        let number = |at: usize| u32::from_le_bytes(head[at..at + 4].try_into().unwrap());
        let mut text = vec![0; number(4) as usize];
        line.read_exact(&mut text).unwrap();
        (number(0), serde_json::from_slice(&text).unwrap())
    }

    #[test]
    fn a_status_follows_a_greeting_and_a_question_in_between() {
        let (ours, mut theirs) = UnixStream::pair().unwrap();
        let discord = thread::spawn(move || {
            let hello = read(&mut theirs);
            assert_eq!((hello.0, &hello.1["client_id"]), (HELLO, &json!("42")));
            send(&mut theirs, FRAME, &json!({"evt": "READY"})).unwrap();
            let status = read(&mut theirs);
            send(&mut theirs, PING, &json!({"a": 1})).unwrap();
            assert_eq!(read(&mut theirs), (PONG, json!({"a": 1})));
            send(&mut theirs, FRAME, &json!({})).unwrap();
            // Then it closes.
            let _ = read(&mut theirs);
            send(&mut theirs, 2, &json!({"message": "bye"})).unwrap();
            status.1
        });
        let status = Status {
            app: "42".into(),
            text: "In the menu".into(),
        };
        let mut line: Option<Box<dyn Line>> = Some(Box::new(ours));
        let first = line.as_mut().unwrap();
        send(first, HELLO, &json!({"v": 1, "client_id": status.app})).unwrap();
        hear(first).unwrap();
        tell(&mut line, || None, &status, 5).unwrap();
        assert!(tell(&mut line, || None, &status, 5).is_err());
        let seen = discord.join().unwrap();
        assert_eq!(seen["args"]["activity"]["details"], "In the menu");
        assert_eq!(seen["args"]["activity"]["timestamps"]["start"], 5);
    }

    #[test]
    fn only_numbers_are_apps() {
        let mut d = Discord::default();
        d.show(Some(("not a number", "In the menu".into())));
        assert!(d.last.is_none() && d.to.is_none());
    }
}
