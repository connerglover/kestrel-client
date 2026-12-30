//! Why a connection ended, and what the player can do about it, as in `Lost.java`.
use super::{
    Game,
    kestrel::{kestrel_worlds, say},
    kestrel_papers::kestrel_spans,
    kestrel_views::tell_set,
};
use horizon_client::{
    multiplayer::{DisconnectBack, DisconnectTitle, Screen as Servers},
    text::Text,
    title::{Action, Mode},
};
use kestrel_seam::Ask;
use serde_json::{Value, json};
use std::{
    cell::RefCell,
    net::ToSocketAddrs as _,
    sync::mpsc::{Receiver, channel},
    time::{Duration, Instant},
};

/// The game asks this one itself whenever somebody joins an online server.
const KNOWN: &str = "sessionserver.mojang.com:443";

enum Heard {
    Back(i32),
    Online(bool),
}
#[derive(Default)]
struct Lost {
    why: &'static str,
    title: String,
    text: String,
    /// What Minecraft itself says about it.
    own: String,
    name: String,
    address: String,
    world: bool,
    played: String,
    time: String,
    lines: Vec<Vec<Value>>,
    links: Vec<String>,
    report: Option<std::path::PathBuf>,
    back: Option<i32>,
    offline: bool,
    asking: Option<Receiver<Heard>>,
    asked: Option<Instant>,
    looked: bool,
}
thread_local! {
    static LOST: RefCell<Lost> = RefCell::default();
    /// When the player got into the server or world that they are in.
    static JOINED: RefCell<Option<Instant>> = const { RefCell::new(None) };
}
pub(super) fn kestrel_joined() {
    JOINED.set(Some(Instant::now()));
}
/// Another way in begins.
pub(super) fn kestrel_left() {
    JOINED.set(None);
}

/// Cut out what reads as an address of a page, so that it can be clicked.
fn linked(line: Vec<Value>, links: &mut Vec<String>) -> Vec<Value> {
    let is = |word: &str| {
        let word = word.trim();
        let host = word.strip_prefix("https://").or(word.strip_prefix("http://"));
        let host = host.unwrap_or(word).split('/').next().unwrap_or("");
        let mut parts = host.split('.').rev();
        let ends = |p: &str| p.len() > 1 && p.chars().all(|c| c.is_ascii_alphabetic());
        let named = |p: &str| {
            !p.is_empty() && p.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
        };
        parts.next().is_some_and(ends) && host.contains('.') && parts.all(named)
    };
    let mut line = line;
    for one in &mut line {
        let word = one["text"].as_str().unwrap_or("").to_string();
        if is(&word) {
            one["link"] = links.len().into();
            links.push(word.trim().into());
        }
    }
    line
}
/// How many letters differ. Two that changed places count once.
fn away(a: &str, b: &str) -> usize {
    let [a, b] = [a, b].map(|s| s.to_lowercase().chars().collect::<Vec<_>>());
    let mut d = vec![vec![0; b.len() + 1]; a.len() + 1];
    for i in 0..=a.len() {
        for k in 0..=b.len() {
            if i == 0 || k == 0 {
                d[i][k] = i + k;
                continue;
            }
            let other = usize::from(a[i - 1] != b[k - 1]);
            d[i][k] = (d[i - 1][k].min(d[i][k - 1]) + 1).min(d[i - 1][k - 1] + other);
            if i > 1 && k > 1 && a[i - 1] == b[k - 2] && a[i - 2] == b[k - 1] {
                d[i][k] = d[i][k].min(d[i - 2][k - 2] + 1);
            }
        }
    }
    d[a.len()][b.len()]
}
/// The version in what a server said.
fn version(said: &str) -> Option<&str> {
    let fits = |w: &&str| {
        let mut parts = w.split('.');
        w.contains('.') && parts.all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
    };
    said.split(|c: char| !c.is_ascii_digit() && c != '.')
        .map(|w| w.trim_matches('.'))
        .find(fits)
}
fn servers() -> Vec<[String; 2]> {
    let file = std::env::current_dir().unwrap_or_default().join("saves");
    let file = horizon_client::multiplayer::servers_file(&file);
    let all = horizon_protocol::servers::load(&file).into_iter();
    all.map(|s| [s.name, s.ip]).collect()
}
/// A saved server whose address is nearly the same.
fn near(address: &str) -> Option<[String; 2]> {
    { servers().into_iter() }.find(|s| (1..3).contains(&away(&s[1], address)))
}

impl Lost {
    fn read(
        [name, address]: [String; 2],
        ended: DisconnectTitle,
        reason: &Text,
        world: Option<String>,
    ) -> Self {
        let known = world.or(Some(name).filter(|n| !n.is_empty()));
        let mut lost = Self {
            name: known.clone().unwrap_or_default(),
            time: chrono::Local::now().format("%-I:%M %p").to_string(),
            address,
            ..Self::default()
        };
        let name = known.unwrap_or_else(|| "The server".into());
        let joined = JOINED.take();
        if let Some(joined) = joined {
            let minutes = joined.elapsed().as_secs() / 60;
            lost.played = match (minutes / 60, minutes % 60) {
                (0, 0) => "Less than a minute".into(),
                (0, m) => format!("{m} min"),
                (h, m) => format!("{h} h {m} min"),
            };
        }
        let key = reason.source_component().and_then(|c| c["translate"].as_str());
        let key = key.unwrap_or("").to_string();
        let said = reason.plain();
        lost.own = said.replace('\n', " ").trim().into();
        let all = lost.own.to_lowercase();
        let has = |words: &[&str]| words.iter().any(|w| all.contains(w));
        let connecting = ended != DisconnectTitle::Lost;
        let plain = ["disconnect.genericReason", "disconnect.timeout", "disconnect.endOfStream"];
        let plain = plain.contains(&&*key) || key == "multiplayer.disconnect.generic";
        if has(&["unknown host"]) || key == "disconnect.unknownHost" {
            lost.why = "address";
            lost.title = "No server has this address".into();
            lost.text = "Check it for a mistake, then try again.".into();
            lost.own = "Unknown host".into();
        } else if has(&["outdated client", "outdated server", "incompatible client", "incompatible server", "unsupported version"]) || key.starts_with("multiplayer.disconnect.outdated") || key == "multiplayer.disconnect.incompatible" {
            lost.why = "version";
            lost.title = format!("{name} needs another version");
            lost.text = match version(&lost.own) {
                Some(v) if v.starts_with("1.8") => format!("The server asks for {v}. Close the game and start 1.8.9 in Kestrel's launcher to join it."),
                Some(v) if v != "26.4.1" => format!("The server asks for {v}. This is 26.4.1, so you can't join it from here."),
                _ => "This is 26.4.1, and the server doesn't take that.".into(),
            };
        } else if key.starts_with("disconnect.loginFailed") || has(&["failed to verify username", "invalid session"]) || key == "multiplayer.disconnect.unverified_username" {
            let down = has(&["down", "unavailable", "not reachable"]) || key.ends_with("serversUnavailable");
            lost.why = if down { "later" } else { "sign" };
            lost.title = if down { "Mojang's servers don't answer" } else { "Sign in again" }.into();
            lost.text = match down {
                true => format!("{name} can't check who you are until they do. Try again in a moment."),
                false => format!("{name} couldn't check who you are. Close the game, sign in to your account in Kestrel's launcher and start again. Your worlds and settings stay as they are."),
            };
        } else if connecting && (plain || said.is_empty() || has(&["refused", "timed out", "exception", "os error"])) || has(&["connection refused"]) {
            lost.why = "silent";
            lost.title = format!("{name} doesn't answer");
            lost.text = "It may be off, or still starting.".into();
        } else if plain || said.trim().is_empty() || key == "disconnect.closed" {
            lost.why = "dropped";
            lost.title = "Connection lost".into();
            lost.text = format!("{name} stopped answering.");
        } else {
            lost.why = "sent";
            lost.title = match joined {
                None => format!("{name} didn't let you in"),
                Some(_) => format!("{name} sent you out"),
            };
            let lines = kestrel_spans(reason, 0xf2e6cf).into_iter();
            lost.lines = lines.map(|l| linked(l, &mut lost.links)).collect();
            lost.own = "Kicked by the server".into();
        }
        if lost.own.is_empty() {
            lost.own = "Nothing".into();
        }
        lost
    }
    /// A world of the player's own ended. There is nothing to join again.
    fn own_world(&mut self, reason: &Text) {
        self.world = true;
        self.address.clear();
        self.lines.clear();
        self.links.clear();
        self.why = "world";
        self.title = "The world stopped".into();
        self.text = reason.plain().trim().into();
        self.own = "The world's own server ended".into();
    }

    /// Look now and then whether joining would work again.
    fn look(&mut self) {
        if let Some(heard) = self.asking.as_ref().and_then(|a| a.try_recv().ok()) {
            match heard {
                Heard::Back(ping) => self.back = Some(ping),
                Heard::Online(on) if self.why == "offline" => self.back = on.then_some(0),
                Heard::Online(on) => self.offline = !on,
            }
            self.asking = None;
        } else if self.asking.is_some() {
            // One that never answers lets go of its end.
            if self.asked.is_some_and(|a| a.elapsed() > Duration::from_secs(12)) {
                self.asking = None;
            }
            return;
        }
        if self.why == "address" && self.offline {
            self.why = "offline";
            self.title = "This computer is offline".into();
            self.text = "Check your network. Your own worlds work without it.".into();
            self.asked = Some(Instant::now());
        }
        let first = *self.asked.get_or_insert_with(Instant::now);
        // A wrong address stays wrong, so that is only looked up once.
        let soon = match self.why {
            "address" => !self.looked,
            "offline" | "silent" | "dropped" | "sent" => first.elapsed() > Duration::from_secs(5),
            _ => false,
        };
        if self.back.is_some() || !soon || self.address.is_empty() {
            return;
        }
        self.looked = true;
        self.asked = Some(Instant::now());
        let (to, from) = channel();
        let (address, online) = (self.address.clone(), ["address", "offline"].contains(&self.why));
        let work = move || {
            let _ = if online {
                to.send(Heard::Online(KNOWN.to_socket_addrs().is_ok()))
            } else if let Ok((_, ping)) =
                horizon_client::net::ping(&address, Duration::from_secs(5))
            {
                to.send(Heard::Back(ping as i32))
            } else {
                Ok(())
            };
        };
        let thread = std::thread::Builder::new().name("kestrel-asks".into());
        if thread.spawn(work).is_ok() {
            self.asking = Some(from);
        }
    }

    fn tell(&self) -> Value {
        let who = if self.name.is_empty() { "it" } else { &self.name };
        let back = self.back.is_some();
        let live = match (self.why, self.back) {
            ("offline", Some(_)) => "You're online again".into(),
            ("offline", None) => "Checks every few seconds whether you're online".into(),
            ("silent" | "dropped" | "sent", _) if self.address.is_empty() => String::new(),
            ("silent" | "dropped" | "sent", Some(ping)) => format!("{who} answers again, {ping} ms"),
            ("silent" | "dropped" | "sent", None) => {
                format!("Checks every few seconds whether {who} answers")
            }
            _ => String::new(),
        };
        let facts = [
            ("Minecraft says", &self.own),
            ("Address", &self.address),
            ("You played", &self.played),
            ("Time", &self.time),
        ];
        let facts: Vec<_> = facts.into_iter().filter(|f| !f.1.is_empty()).collect();
        let copy = facts.iter().map(|(a, b)| format!("\n{a}: {b}")).collect::<String>();
        let fact = |(name, value): (&str, &String)| json!({"name": name, "value": value});
        let last = (self.why == "offline").then(kestrel_worlds);
        let last = last.and_then(|w| w.into_iter().next()).map(|w| w.name);
        let mut now = json!({
            "why": self.why, "title": self.title, "text": self.text, "lines": self.lines,
            "server": if self.world { "" } else if self.name.is_empty() { &self.address } else { &self.name },
            "own": self.world, "back": back, "live": live, "backup": "",
            "world": last.unwrap_or_default(), "report": self.report.is_some(),
            "copy": format!("{}{copy}", self.title),
            "facts": facts.into_iter().map(fact).collect::<Value>(),
        });
        if self.why == "address"
            && let Some([name, address]) = near(&self.address)
        {
            now["mean"] = json!({"name": name, "address": address});
        }
        now
    }
}

impl Game<'_> {
    pub(super) fn kestrel_lost(&mut self, fresh: bool) -> Value {
        if fresh
            && let Some(title) = &self.title
            && let Mode::Multiplayer(Servers::Disconnected {
                title,
                reason,
                back,
                report,
                ..
            }) = &title.mode
        {
            let own = matches!(back, DisconnectBack::SinglePlayer);
            let server = self.kestrel_server_name();
            let mut lost = Lost::read(server, *title, reason, own.then(|| "Your world".into()));
            if own {
                lost.own_world(reason);
            }
            lost.report.clone_from(report);
            tell_set(json!({"lost_address": lost.address, "lost_open": false, "lost_sure": false}));
            LOST.set(lost);
        }
        LOST.with_borrow_mut(|lost| {
            lost.look();
            lost.tell()
        })
    }
    pub(super) fn kestrel_lost_ask(
        &mut self,
        event_loop: &dyn super::EventLoopCtl,
        name: &str,
        what: &str,
        which: usize,
    ) -> super::Result<()> {
        let [server, address] = LOST.with_borrow(|l| [l.name.clone(), l.address.clone()]);
        let mut page = "";
        let to = match (name, what) {
            // The player corrected the address.
            ("view_send", to) => {
                let to = to.trim().to_string();
                if to.is_empty() || to.contains(char::is_whitespace) {
                    say("An address has no spaces and can't be empty.".into());
                    return Ok(());
                }
                Some(to)
            }
            ("view_press", "mean") => near(&address).map(|n| n[1].clone()),
            ("view_press", "again") => {
                let name = if server.is_empty() { address.clone() } else { server };
                return self.kestrel_ask(event_loop, Ask::Join { name, address });
            }
            ("view_press", what) if what.starts_with("link ") => {
                if let Some(link) = LOST.with_borrow(|l| l.links.get(which).cloned()) {
                    let full = link.starts_with("http://") || link.starts_with("https://");
                    self.click_url(if full { link } else { format!("https://{link}") });
                }
                return Ok(());
            }
            ("view_press", "report") => {
                if let Some(file) = LOST.with_borrow(|l| l.report.clone()) {
                    super::packs::open_folder(file.parent().unwrap_or(&file));
                }
                return Ok(());
            }
            ("view_press", "last") => {
                if let Some(world) = kestrel_worlds().into_iter().next() {
                    return self.kestrel_ask(event_loop, Ask::Play(world.folder));
                }
                None
            }
            ("view_press", to @ ("servers" | "worlds")) => {
                page = if to == "servers" { "servers" } else { "worlds" };
                None
            }
            _ => None,
        };
        if let Some(address) = to {
            let known = servers().into_iter().find(|s| s[1].eq_ignore_ascii_case(&address));
            let [name, address] = known.unwrap_or([address.clone(), address]);
            return self.kestrel_ask(event_loop, Ask::Join { name, address });
        }
        self.title_action(event_loop, Action::None)?;
        if let Some(title) = &mut self.title {
            title.apply_mode(Mode::Main);
        }
        tell_set(json!({ "page": page }));
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn why_a_connection_ended() {
        let why = |ended, reason: Text| Lost::read(Default::default(), ended, &reason, Some("Hub".into()));
        let said = |text: &str| Text::literal(text);
        let key = |key: &str| Text::translate(key, &[]);
        use DisconnectTitle::{ConnectFailed, Lost as Ended};
        assert_eq!(why(ConnectFailed, said("Unknown host")).why, "address");
        assert_eq!(why(ConnectFailed, said("Connection refused")).why, "silent");
        assert_eq!(why(Ended, key("disconnect.timeout")).why, "dropped");
        assert_eq!(why(Ended, key("disconnect.loginFailedInfo.invalidSession")).why, "sign");
        let old = why(ConnectFailed, said("Outdated client! Please use 1.8.9"));
        assert!(old.why == "version" && old.text.contains("start 1.8.9"), "{}", old.text);
        let out = why(Ended, said("You are banned.\nAsk at example.com/appeal now"));
        assert_eq!((out.why, out.lines.len()), ("sent", 2));
        assert_eq!(out.links, ["example.com/appeal"]);
    }
    #[test]
    fn a_mistyped_address_is_near_the_right_one() {
        assert_eq!(away("mc.hypixel.net", "mc.hypxiel.net"), 1);
        assert_eq!(away("mc.hypixel.net", "MC.hypixel.net"), 0);
        assert!(away("mc.hypixel.net", "play.example.org") > 2);
        assert_eq!(version("Please use 26.3. Thanks"), Some("26.3"));
        assert_eq!(version("Come back later."), None);
    }
}
