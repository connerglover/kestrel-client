//! What Home shows of the game: where the player left, and the latest pictures.
use crate::library::{Server, ago};
use kestrel_interface::{
    Value,
    theme::{Picture, decode_small},
};
use kestrel_store::{import, own::now};
use std::{
    fs,
    path::{Path, PathBuf},
    rc::Rc,
};

/// How many places come back by themselves. Servers beyond that still follow.
const PLACES: usize = 5;
const SHOTS: usize = 3;
/// Larger files aren't pictures that the game made.
const LARGEST: u64 = 64 << 20;

/// A world or a server to go back to.
#[derive(Debug)]
pub struct Spot {
    /// The folder of a world.
    pub world: Option<String>,
    /// The launcher's number of a server.
    server: Option<u64>,
    name: String,
    /// When the player left, or 0.
    left: u64,
    picture: PathBuf,
    drawn: Option<Picture>,
}
#[derive(Debug)]
pub struct Shot {
    pub path: PathBuf,
    drawn: Option<Picture>,
}
#[derive(Debug, Default)]
pub struct Found {
    spots: Vec<Spot>,
    shots: Vec<Shot>,
}

fn when(path: &Path) -> Option<u64> {
    fs::metadata(path).map(|m| import::changed(&m)).ok()
}
pub fn picture(path: &Path, most: [u32; 2]) -> Option<Picture> {
    if fs::metadata(path).ok()?.len() > LARGEST {
        return None;
    }
    decode_small(&fs::read(path).ok()?, most).ok()
}

/// Look through the game's folder. This reads pictures, so it happens beside the window.
pub fn look(play: &Path, servers: &[Server]) -> Found {
    let mut spots = Vec::new();
    for entry in fs::read_dir(play.join("saves")).into_iter().flatten() {
        let Ok(entry) = entry else { continue };
        let path = entry.path();
        // The game can't open worlds that a newer Minecraft changed.
        let Some(world) = import::world(&path).filter(|w| !w.newer) else {
            continue;
        };
        spots.push(Spot {
            world: Some(entry.file_name().to_string_lossy().into_owned()),
            server: None,
            name: world.name,
            left: (world.played / 1000).max(0) as u64,
            picture: path.join("kestrel.jpg"),
            drawn: None,
        });
    }
    for server in servers {
        // The add-on names the files, see `Place.java`.
        let plain = |c: char| match c.to_ascii_lowercase() {
            c if c.is_ascii_alphanumeric() || ".-".contains(c) => c,
            _ => '_',
        };
        let name: String = server.address.chars().map(plain).collect();
        let places = play.join("kestrel places");
        spots.push(Spot {
            world: None,
            server: Some(server.id),
            name: server.name.clone(),
            left: when(&places.join(format!("{name}.dat"))).unwrap_or(0),
            picture: places.join(format!("{name}.jpg")),
            drawn: None,
        });
    }
    spots.sort_by_key(|s| std::cmp::Reverse(s.left));
    let mut place = 0;
    spots.retain(|s| {
        place += 1;
        place <= PLACES || s.server.is_some()
    });
    for (i, spot) in spots.iter_mut().enumerate() {
        let most = if i == 0 { [720, 480] } else { [160, 120] };
        spot.drawn = picture(&spot.picture, most);
    }

    let files = fs::read_dir(play.join("screenshots")).into_iter().flatten();
    let files = files.flatten().map(|e| e.path());
    let mut shots: Vec<_> = files
        .filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("png")))
        .filter_map(|p| Some((when(&p)?, p)))
        .collect();
    shots.sort_by(|a, b| b.cmp(a));
    let shots = shots.into_iter().take(SHOTS).map(|(_, path)| Shot {
        drawn: picture(&path, [1280, 800]),
        path,
    });
    Found {
        spots,
        shots: shots.filter(|s| s.drawn.is_some()).collect(),
    }
}

/// What `look` found, with pictures that themes can show.
#[derive(Default)]
pub struct Home {
    found: Found,
    pictures: Vec<(String, Rc<Picture>)>,
    round: u64,
}
impl Home {
    pub fn found(&mut self, mut found: Found) {
        self.round += 1;
        self.pictures.clear();
        let spots = found.spots.iter_mut().map(|s| s.drawn.take());
        let shots = found.shots.iter_mut().map(|s| s.drawn.take());
        for (i, drawn) in spots.chain(shots).enumerate() {
            if let Some(drawn) = drawn {
                self.pictures.push((self.name(i), Rc::new(drawn)));
            }
        }
        self.found = found;
    }
    /// Only the latest picture of each place stays, see `gpu::LIVE`.
    fn name(&self, i: usize) -> String {
        format!("{}home{i} {}", kestrel_interface::gpu::LIVE, self.round)
    }
    pub fn pictures(&self) -> &[(String, Rc<Picture>)] {
        &self.pictures
    }
    /// The name of a world, by its folder.
    pub fn world(&self, folder: &str) -> Option<&str> {
        let spot = self.found.spots.iter();
        let mut spot = spot.filter(|s| s.world.as_deref() == Some(folder));
        spot.next().map(|s| &*s.name)
    }
    pub fn shot(&self, i: usize) -> Option<&Shot> {
        self.found.shots.get(i)
    }
    fn shown(&self, i: usize) -> Value {
        let name = self.name(i);
        let there = self.pictures.iter().any(|p| p.0 == name);
        if there { &*name } else { "" }.into()
    }
    pub fn places(&self) -> Value {
        let place = |(i, s): (usize, &Spot)| {
            let kind = if s.world.is_some() { "World" } else { "Server" };
            let note = match s.left {
                0 => format!("{kind}, not played yet"),
                left => format!("{kind}, {}", ago("you left", now().saturating_sub(left))),
            };
            Value::map([
                ("kind", kind.to_lowercase().as_str().into()),
                ("world", s.world.as_deref().unwrap_or_default().into()),
                ("server", (s.server.unwrap_or(0) as f64).into()),
                ("name", s.name.as_str().into()),
                ("note", note.as_str().into()),
                ("picture", self.shown(i)),
            ])
        };
        self.found.spots.iter().enumerate().map(place).collect()
    }
    pub fn shots(&self) -> Value {
        let first = self.found.spots.len();
        let shot = |(i, s): (usize, &Shot)| {
            let name = s.path.file_stem().unwrap_or_default().to_string_lossy();
            Value::map([
                ("name", (&*name).into()),
                ("picture", self.shown(first + i)),
            ])
        };
        self.found.shots.iter().enumerate().map(shot).collect()
    }
}

/// The face on a skin, eight by eight, with what is worn over it.
pub fn face(skin: &[u8]) -> Option<Picture> {
    let skin = decode_small(skin, [u32::MAX; 2]).ok()?;
    if skin.width != 64 || !matches!(skin.height, 32 | 64) {
        return None;
    }
    let mut rgba = Vec::with_capacity(8 * 8 * 4);
    for y in 8..16 {
        for x in 8..16 {
            let at = |x: usize| &skin.rgba[(y * 64 + x) * 4..][..4];
            let worn = at(x + 32);
            let c = if worn[3] > 127 { worn } else { at(x) };
            rgba.extend([c[0], c[1], c[2], 255]);
        }
    }
    Some(Picture {
        width: 8,
        height: 8,
        rgba,
    })
}
