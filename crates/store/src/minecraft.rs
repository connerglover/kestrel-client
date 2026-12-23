//! Splits Minecraft's `options.txt` between the profile and the computer.
//! The game writes it in the system's own encoding, so lines stay bytes.

use std::collections::BTreeMap;

/// These stay the same in every profile. All others belong to the profile.
const SHARED: [&str; 11] = [
    // The person's own.
    "lang",
    "lastServer",
    "difficulty",
    "snooperEnabled",
    "realmsNotifications",
    // What this computer can do.
    "overrideWidth",
    "overrideHeight",
    "fboEnable",
    "useVbo",
    "useNativeTransport",
    // The game never reads it back, but keeps writing it.
    "streamPreferredServer",
];

/// What Minecraft 1.8.9 starts with. A profile that never set something gets this,
/// so a running game doesn't keep the value of the profile before it.
const FRESH: &str = include_str!("minecraft.txt");

fn shared(key: &[u8]) -> bool {
    SHARED.iter().any(|s| s.as_bytes() == key) || key.starts_with(b"stream")
}

/// Whole lines with their names. The last one is cut off if the game stopped
/// while writing.
fn lines(text: &[u8]) -> impl Iterator<Item = (&[u8], &[u8])> {
    text.split_inclusive(|b| *b == b'\n').filter_map(|line| {
        let line = line.strip_suffix(b"\n")?;
        let line = line.strip_suffix(b"\r").unwrap_or(line);
        let colon = line.iter().position(|b| *b == b':')?;
        Some((&line[..colon], line))
    })
}

/// Lines of `base`, with those of `over` in their place or after them.
fn merge<'a>(
    base: impl Iterator<Item = (&'a [u8], &'a [u8])>,
    over: impl Iterator<Item = (&'a [u8], &'a [u8])>,
) -> Vec<u8> {
    let mut all: Vec<(&[u8], &[u8])> = Vec::new();
    for (key, line) in base.chain(over) {
        match all.iter_mut().find(|l| l.0 == key) {
            Some(old) => old.1 = line,
            None => all.push((key, line)),
        }
    }
    let mut text = Vec::new();
    for (_, line) in all {
        text.extend_from_slice(line);
        text.push(b'\n');
    }
    text
}

/// A profile's lines after the game changed them. `old` fills in what is missing.
pub fn take(old: &[u8], live: &[u8]) -> Vec<u8> {
    merge(lines(old), lines(live).filter(|l| !shared(l.0)))
}
/// What the game should read: its shared lines and the profile's own.
pub fn give(live: &[u8], own: &[u8]) -> Vec<u8> {
    let fresh = lines(FRESH.as_bytes());
    merge(
        lines(live).filter(|l| shared(l.0)).chain(fresh),
        lines(own).filter(|l| !shared(l.0)),
    )
}
/// A profile's lines by name, for showing and comparing them.
pub fn own(text: &[u8]) -> BTreeMap<String, String> {
    let word = |b: &[u8]| String::from_utf8_lossy(b).into_owned();
    let all = lines(FRESH.as_bytes()).chain(lines(text));
    all.map(|(k, l)| (word(k), word(&l[k.len() + 1..])))
        .collect()
}

/// A value that Minecraft 1.8.9 can use for one of its own settings.
fn fits(key: &str, value: &str) -> bool {
    let fresh = lines(FRESH.as_bytes()).find(|l| l.0 == key.as_bytes());
    let Some(fresh) = fresh.map(|l| &l.1[key.len() + 1..]) else {
        return false;
    };
    let within = |least: f64, most: f64| {
        let number = value.parse::<f64>().ok();
        number.is_some_and(|n| (least..=most).contains(&n))
    };
    let whole = |least, most| value.parse::<i32>().is_ok() && within(least, most);
    match key {
        "resourcePacks" | "incompatibleResourcePacks" => false,
        "renderClouds" => ["true", "false", "fast"].contains(&value),
        "fov" => within(-1., 1.),
        "renderDistance" => whole(2., 32.),
        "guiScale" => whole(0., 3.),
        "maxFps" => whole(10., 260.),
        "mipmapLevels" => whole(0., 4.),
        "particles" | "ao" | "chatVisibility" => whole(0., 2.),
        _ if key.starts_with("key_") => whole(-100., 255.),
        _ if matches!(fresh, b"true" | b"false") => ["true", "false"].contains(&value),
        _ => within(0., 1.),
    }
}
/// Names that newer versions use for keys, and the numbers 1.8.9 has for them.
fn key_number(name: &str) -> Option<i32> {
    if let Some(button) = name.strip_prefix("key.mouse.") {
        return Some(match button {
            "left" => -100,
            "right" => -99,
            "middle" => -98,
            other => other.parse::<i32>().ok().filter(|n| (4..=16).contains(n))? - 101,
        });
    }
    let name = name.strip_prefix("key.keyboard.")?;
    const ROWS: [(i32, &str); 8] = [
        (1, "escape 1 2 3 4 5 6 7 8 9 0 minus equal backspace tab"),
        (
            16,
            "q w e r t y u i o p left.bracket right.bracket enter left.control",
        ),
        (
            30,
            "a s d f g h j k l semicolon apostrophe grave.accent left.shift backslash",
        ),
        (
            44,
            "z x c v b n m comma period slash right.shift keypad.multiply left.alt space caps.lock",
        ),
        (
            59,
            "f1 f2 f3 f4 f5 f6 f7 f8 f9 f10 num.lock scroll.lock keypad.7 keypad.8 keypad.9 keypad.subtract",
        ),
        (
            75,
            "keypad.4 keypad.5 keypad.6 keypad.add keypad.1 keypad.2 keypad.3 keypad.0 keypad.decimal",
        ),
        (199, "home up page.up"),
        (207, "end down page.down insert delete"),
    ];
    for (first, row) in ROWS {
        if let Some(at) = row.split(' ').position(|k| k == name) {
            return Some(first + at as i32);
        }
    }
    Some(match name {
        "unknown" => 0,
        "f11" => 87,
        "f12" => 88,
        "keypad.enter" => 156,
        "right.control" => 157,
        "keypad.divide" => 181,
        "right.alt" => 184,
        "left" => 203,
        "right" => 205,
        "left.win" => 219,
        "right.win" => 220,
        _ => return None,
    })
}
/// The settings in another game's file that 1.8.9 understands. Newer versions name
/// their keys differently. Everything unknown stays out.
pub fn foreign(text: &[u8]) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    for (key, line) in lines(text) {
        let (Ok(key), Ok(value)) = (
            std::str::from_utf8(key),
            std::str::from_utf8(&line[key.len() + 1..]),
        ) else {
            continue;
        };
        let mut value = value.trim_matches('"').to_string();
        if key.starts_with("key_") {
            // Mod loaders add a second key after a colon.
            let first = value.split(':').next().unwrap_or_default();
            let number = key_number(first).map(|n| n.to_string());
            value = number.unwrap_or(first.into());
        }
        // Kestrel's own key isn't part of another game.
        if key != "key_Quick menu" && fits(key, &value) {
            out.retain(|l| l.0 != key);
            out.push((key.into(), value));
        }
    }
    out
}
/// Settings from a file that someone shared, which can have Kestrel's key too.
pub fn known(text: &[u8]) -> Vec<u8> {
    let good = lines(text).filter(|(key, line)| {
        let value = std::str::from_utf8(&line[key.len() + 1..]);
        let key = std::str::from_utf8(key);
        matches!((key, value), (Ok(key), Ok(value)) if fits(key, value))
    });
    merge(good, std::iter::empty())
}
/// A profile's lines with some of them changed.
pub fn with(own: &[u8], new: &[(String, String)]) -> Vec<u8> {
    let new: String = new.iter().map(|(k, v)| format!("{k}:{v}\n")).collect();
    merge(lines(own), lines(new.as_bytes()))
}

#[test]
fn settings_of_other_games_have_to_fit() {
    let text = b"fov:0.1\nao:true\nrenderClouds:\"fast\"\nkey_key.jump:key.keyboard.space\nkey_key.use:-98:NONE\nkey_key.drop:key.keyboard.what\nkey_Quick menu:3\nmaxFps:9999\nmouseSensitivity:NaN\nfullscreen:true\n";
    let got = foreign(text);
    let got: Vec<_> = got.iter().map(|(k, v)| format!("{k}={v}")).collect();
    assert_eq!(
        got,
        [
            "fov=0.1",
            "renderClouds=fast",
            "key_key.jump=57",
            "key_key.use=-98",
            "fullscreen=true"
        ]
    );
    for (name, code) in [
        ("keyboard.m", 50),
        ("keyboard.f10", 68),
        ("keyboard.keypad.0", 82),
    ] {
        assert_eq!(key_number(&format!("key.{name}")), Some(code), "{name}");
    }
    assert_eq!(
        (key_number("key.mouse.4"), key_number("key.keyboard.delete")),
        (Some(-97), Some(211))
    );
    // Every first value fits, apart from the packs, which stay where they are.
    let whole = known(FRESH.as_bytes());
    let count = |t: &[u8]| lines(t).count();
    assert_eq!(count(&whole), count(FRESH.as_bytes()) - 2);
    assert_eq!(
        with(b"fov:0.1\nao:2\n", &[("fov".into(), "1.0".into())]),
        b"fov:1.0\nao:2\n"
    );
}

#[test]
fn lines_go_where_they_belong() {
    let live = b"fov:0.5\r\nlang:de_DE\nlastServer:\nkey_key.use:-99\nnew:a:b\nstreamFps:1\nhalf:";
    let own = take(b"fov:0.1\nguiScale:2\n", live);
    assert_eq!(own, b"fov:0.5\nguiScale:2\nkey_key.use:-99\nnew:a:b\n");
    let given = give(live, b"fov:0.9\nlang:xx\n");
    assert!(given.starts_with(b"lang:de_DE\nlastServer:\nstreamFps:1\nfov:0.9\n"));
    // Whatever the profile never set is there with its first value.
    let all = self::own(&given);
    assert_eq!((&*all["guiScale"], &*all["key_key.use"]), ("0", "-99"));
    assert!(lines(FRESH.as_bytes()).all(|l| !shared(l.0)));
}
