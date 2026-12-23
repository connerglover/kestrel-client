//! Splits Minecraft's `options.txt` between the profile and the computer.
//! The game writes it in the system's own encoding, so lines stay bytes.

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
    merge(
        lines(live).filter(|l| shared(l.0)),
        lines(own).filter(|l| !shared(l.0)),
    )
}

#[test]
fn lines_go_where_they_belong() {
    let live = b"fov:0.5\r\nlang:de_DE\nlastServer:\nkey_key.use:-99\nnew:a:b\nstreamFps:1\nhalf:";
    let own = take(b"fov:0.1\nguiScale:2\n", live);
    assert_eq!(own, b"fov:0.5\nguiScale:2\nkey_key.use:-99\nnew:a:b\n");
    assert_eq!(
        give(live, b"fov:0.9\nlang:xx\n"),
        b"lang:de_DE\nlastServer:\nstreamFps:1\nfov:0.9\n"
    );
}
