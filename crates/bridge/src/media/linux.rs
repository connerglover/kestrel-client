//! Asks the players on a Linux desktop what they play and passes on what the player
//! wants. They all speak MPRIS, a set of names on the desktop's own bus.
use super::*;
use std::collections::HashMap;
use zbus::{Connection, DynamicType, OwnedVariant, Type, Variant, block_on, connection::Builder};

const NAMES: &str = "org.mpris.MediaPlayer2.";
const PLACE: &str = "/org/mpris/MediaPlayer2";
const PLAYER: &str = "org.mpris.MediaPlayer2.Player";
const PROPERTIES: &str = "org.freedesktop.DBus.Properties";
/// Pictures larger than this are left out.
const PICTURE: u64 = 8 << 20;
/// Players count time in millionths of a second.
const TICKS: f64 = 1e6;

type All = HashMap<String, OwnedVariant>;

fn ask<A, B>(bus: &Connection, who: &str, kind: &str, what: &str, with: &A) -> zbus::Result<B>
where
    A: serde::Serialize + DynamicType,
    B: serde::de::DeserializeOwned + Type,
{
    block_on(bus.call_method(Some(who), PLACE, Some(kind), what, with))?
        .body()
        .deserialize()
}
fn players(bus: &Connection) -> zbus::Result<Vec<String>> {
    fn ask<B: serde::de::DeserializeOwned + Type>(
        bus: &Connection,
        what: &str,
        with: &(impl serde::Serialize + DynamicType),
    ) -> zbus::Result<B> {
        let own = "org.freedesktop.DBus";
        let answer = bus.call_method(Some(own), "/org/freedesktop/DBus", Some(own), what, with);
        block_on(answer)?.body().deserialize()
    }
    let mut all: Vec<String> = ask(bus, "ListNames", &())?;
    all.retain(|n| n.starts_with(NAMES));
    all.sort();
    // Some players have a second, longer name.
    let mut owners = Vec::<String>::new();
    all.retain(|n| {
        let owner: String = ask(bus, "GetNameOwner", &(n,)).unwrap_or_default();
        let new = !owners.contains(&owner);
        owners.push(owner);
        new
    });
    Ok(all)
}
fn text(all: &All, name: &str) -> String {
    let found = all.get(name).and_then(|v| String::try_from(&**v).ok());
    found.unwrap_or_default()
}
fn yes(all: &All, name: &str) -> bool {
    all.get(name)
        .is_some_and(|v| bool::try_from(&**v).unwrap_or(false))
}
/// Players don't agree on the kind of number.
fn number(all: &All, name: &str) -> Option<f64> {
    Some(match &**all.get(name)? {
        Variant::I64(n) => *n as f64,
        Variant::U64(n) => *n as f64,
        Variant::I32(n) => f64::from(*n),
        Variant::U32(n) => f64::from(*n),
        Variant::F64(n) => *n,
        _ => return None,
    })
}
/// The names of everyone who plays the song.
fn artists(about: &All) -> String {
    let found = about.get("xesam:artist");
    let list = found.and_then(|v| Vec::<String>::try_from(v.clone()).ok());
    list.unwrap_or_default().join(", ")
}

/// The file behind an address such as file:///home/me/a%20b.png. Pictures on the
/// internet stay there, since nobody asked Sparrow to go online.
fn local(address: &str) -> Option<std::path::PathBuf> {
    let path = address.strip_prefix("file://")?.as_bytes();
    let mut out = Vec::new();
    let mut at = 0;
    while at < path.len() {
        let coded = (path[at] == b'%')
            .then(|| path.get(at + 1..at + 3))
            .flatten();
        let coded = coded.and_then(|c| u8::from_str_radix(std::str::from_utf8(c).ok()?, 16).ok());
        out.push(coded.unwrap_or(path[at]));
        at += if coded.is_some() { 3 } else { 1 };
    }
    let path = std::path::PathBuf::from(String::from_utf8(out).ok()?);
    path.is_absolute().then_some(path)
}
fn picture(address: &str) -> Option<Arc<Picture>> {
    let file = local(address)?;
    let known = std::fs::metadata(&file).ok()?;
    if !known.is_file() || known.len() > PICTURE {
        return None;
    }
    let bytes = std::fs::read(file).ok()?;
    let picture = kestrel_interface::theme::decode_small(&bytes, [320, 320]);
    picture.ok().map(Arc::new)
}

fn carry_out(bus: &Connection, who: &str, now: &All, ask_for: &Do) -> zbus::Result<()> {
    let call = |what: &str| ask(bus, who, PLAYER, what, &());
    let set =
        |name: &str, value: Variant<'_>| ask(bus, who, PROPERTIES, "Set", &(PLAYER, name, value));
    match ask_for {
        Do::Toggle => call("PlayPause"),
        Do::Next => call("Next"),
        Do::Previous => call("Previous"),
        Do::Shuffle => set("Shuffle", (!yes(now, "Shuffle")).into()),
        Do::Repeat => {
            let off = matches!(&*text(now, "LoopStatus"), "" | "None");
            set("LoopStatus", if off { "Playlist" } else { "None" }.into())
        }
        Do::Volume(to) => set("Volume", f64::from(*to).into()),
        Do::App(_) | Do::Seek(_) => Ok(()),
    }
}

fn read(all: &All, about: &All, now: &mut Now) {
    now.title = text(about, "xesam:title");
    now.artist = artists(about);
    now.playing = text(all, "PlaybackStatus") == "Playing";
    now.shuffle = yes(all, "Shuffle");
    now.repeat = !matches!(&*text(all, "LoopStatus"), "" | "None");
    now.can = Can {
        toggle: yes(all, "CanPause") || yes(all, "CanPlay"),
        next: yes(all, "CanGoNext"),
        previous: yes(all, "CanGoPrevious"),
        seek: yes(all, "CanSeek"),
        shuffle: all.contains_key("Shuffle"),
        repeat: all.contains_key("LoopStatus"),
    };
    now.long = number(about, "mpris:length").unwrap_or(0.) / TICKS;
    now.at = number(all, "Position").unwrap_or(0.) / TICKS;
    // It always says where it is right now, so each answer is news.
    now.told = (now.at * TICKS) as i64;
    now.since = Some(Instant::now());
    now.volume = number(all, "Volume").map(|v| v.clamp(0., 1.) as f32);
}

pub fn look(asked: &mpsc::Receiver<Do>, to: &Weak<Mutex<Now>>, seen: &AtomicBool) {
    // A player that hangs mustn't keep the others waiting.
    let bus = Builder::session().method_timeout(Duration::from_secs(1));
    let Ok(bus) = block_on(bus.build()) else {
        return;
    };
    let mut chosen = Chosen::default();
    let mut names: HashMap<String, String> = HashMap::new();
    let mut art = String::new();
    let mut seek = None;
    let mut asks = Vec::new();
    loop {
        let list = players(&bus).unwrap_or_default();
        let states: Vec<(String, All)> = { list.into_iter() }
            .filter_map(|who| {
                let all = ask(&bus, &who, PROPERTIES, "GetAll", &(PLAYER,)).ok()?;
                Some((who, all))
            })
            .collect();
        for ask in &asks {
            if let Do::App(id) = ask {
                chosen.pick(id);
            }
        }
        let plays = |all: &All| text(all, "PlaybackStatus") == "Playing";
        let apps: Vec<_> = { states.iter() }
            .map(|(who, all)| (who.clone(), plays(all)))
            .collect();
        let any = apps.iter().any(|a| a.1);
        // A click is meant for the app that was shown.
        if asks.is_empty() {
            chosen.follow(&apps, Instant::now());
        }
        let app = chosen.app.clone();
        let shown = seen.load(Relaxed);
        let mut now = Now {
            app: app.clone(),
            ..Now::default()
        };
        let mut cover = Some(None);
        let mut track = None;
        if let Some((who, all)) = states.iter().find(|s| s.0 == app).filter(|_| shown) {
            for ask in asks.drain(..) {
                match ask {
                    // Only where the pointer stops. Some apps stutter otherwise.
                    Do::Seek(at) => seek = Some(at),
                    ask => drop(carry_out(&bus, who, all, &ask)),
                }
            }
            let about = all
                .get("Metadata")
                .and_then(|v| All::try_from(v.clone()).ok());
            let about = about.unwrap_or_default();
            read(all, &about, &mut now);
            track = about.get("mpris:trackid").cloned();
            let new = text(&about, "mpris:artUrl");
            cover = (new != art).then(|| picture(&new));
            art = new;
            for (who, _) in &states {
                let name = names.entry(who.clone()).or_insert_with(|| {
                    let about = &("org.mpris.MediaPlayer2", "Identity");
                    let name: zbus::Result<OwnedVariant> = ask(&bus, who, PROPERTIES, "Get", about);
                    let name = name.ok().and_then(|n| String::try_from(&*n).ok());
                    let name = name.filter(|n| !n.trim().is_empty());
                    name.unwrap_or_else(|| plain_name(&who[NAMES.len()..]))
                });
                now.apps.push((who.clone(), name.clone()));
            }
        } else {
            art.clear();
        }
        asks.clear();
        let long = now.long;
        if !publish(to, now, cover, any) {
            return;
        }
        match listen(asked, &mut asks, shown) {
            None => return,
            Some(true) => {}
            Some(false) => {
                if let (Some(at), Some(track)) = (seek.take(), track) {
                    // The track is part of it, so a song that changed meanwhile doesn't jump.
                    let to = (at * long * TICKS) as i64;
                    let track = zbus::OwnedObjectPath::try_from(track);
                    let done =
                        track.map(|t| ask::<_, ()>(&bus, &app, PLAYER, "SetPosition", &(t, to)));
                    drop(done);
                }
            }
        }
    }
}

#[test]
fn only_pictures_on_this_computer_are_read() {
    assert_eq!(
        local("file:///tmp/a%20b.png").unwrap().to_str(),
        Some("/tmp/a b.png")
    );
    assert_eq!(
        local("file:///tmp/100%").unwrap().to_str(),
        Some("/tmp/100%")
    );
    assert!(local("https://elsewhere.example/a.png").is_none());
    assert!(local("file://a.png").is_none());
}
