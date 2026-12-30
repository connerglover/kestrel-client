//! The skin that the player in the main menu wears, and others to try on, as `Skin.java` has it
//! for 1.8.9. All of them come from Mojang.
use image::{Rgba, RgbaImage, imageops};
use kestrel_account::{look_up, wear};
use kestrel_seam::{Ask, Me, Skin};
use serde_json::{Value, json};
use std::{
    fs,
    hash::{Hash, Hasher},
    path::{Path, PathBuf},
    sync::{
        Arc,
        mpsc::{Receiver, Sender, channel},
    },
    thread,
    time::Duration,
};

const KNOWN: [&str; 12] = [
    "Technoblade", "Dream", "Grian", "MumboJumbo", "Etho", "Xisuma", "CaptainSparklez", "Skeppy",
    "TommyInnit", "Sapnap", "GeorgeNotFound", "Notch",
];
/// So many threads look those up at a time, since each one takes a while.
const AT_ONCE: usize = 3;
const WEEK: Duration = Duration::from_secs(7 * 24 * 3600);
const HINT: &str = "Type a name to try on that player's skin.";
const YOURS: &str = "Yours";

/// From a skin to a picture of its front: where, how large and where to.
type Part = [u32; 6];
struct One {
    name: String,
    skin: Skin,
    image: RgbaImage,
    picture: String,
}
impl One {
    fn new(name: &str, file: Vec<u8>, slim: Option<bool>) -> Option<Self> {
        let from = image::ImageReader::with_format(
            std::io::Cursor::new(&file),
            image::ImageFormat::Png,
        );
        if !matches!(from.into_dimensions(), Ok((64, 64 | 32))) {
            return None;
        }
        let read = image::load_from_memory(&file).ok()?.into_rgba8();
        // Slim arms leave a part empty that wide arms use.
        let slim = slim.unwrap_or_else(|| read.height() == 64 && read[(54, 20)].0[3] == 0);
        Some(Self {
            name: name.into(),
            image: whole(read),
            skin: Skin { file, slim, cape: None },
            picture: String::new(),
        })
    }
    fn drawn(mut self, folder: &Path) -> Self {
        let a = if self.skin.slim { 3 } else { 4 };
        let parts = [
            [8, 8, 8, 8, 4, 0], [20, 20, 8, 12, 4, 8], [44, 20, a, 12, 4 - a, 8],
            [36, 52, a, 12, 12, 8], [4, 20, 4, 12, 4, 20], [20, 52, 4, 12, 8, 20],
            [40, 8, 8, 8, 4, 0], [20, 36, 8, 12, 4, 8], [44, 36, a, 12, 4 - a, 8],
            [52, 52, a, 12, 12, 8], [4, 36, 4, 12, 4, 20], [4, 52, 4, 12, 8, 20],
        ];
        let mut hash = std::hash::DefaultHasher::new();
        (&self.skin.file, self.skin.slim).hash(&mut hash);
        let name = format!("front-{:016x}", hash.finish());
        self.picture = store(&pasted(&self.image, &parts, [16, 32]), folder, &name);
        self
    }
}
/// A skin from before 1.8 has one arm and one leg. The other ones are the same, mirrored.
fn whole(read: RgbaImage) -> RgbaImage {
    if read.height() == 64 {
        return read;
    }
    let mut out = RgbaImage::new(64, 64);
    imageops::replace(&mut out, &read, 0, 0);
    for ([x, y], [to_x, to_y]) in [([44, 20], [36, 52]), ([4, 20], [20, 52])] {
        let part = imageops::crop_imm(&read, x, y, 4, 12).to_image();
        imageops::replace(&mut out, &imageops::flip_horizontal(&part), to_x, to_y);
    }
    // Many of them have a hat that is only a black box.
    let hat = imageops::crop_imm(&read, 32, 0, 32, 16).to_image();
    if hat.pixels().all(|p| p.0[3] > 127) {
        imageops::replace(&mut out, &RgbaImage::new(32, 16), 32, 0);
    }
    out
}
fn pasted(from: &RgbaImage, parts: &[Part], [wide, high]: [u32; 2]) -> RgbaImage {
    let mut out = RgbaImage::from_pixel(wide, high, Rgba([0; 4]));
    for &[x, y, w, h, to_x, to_y] in parts {
        let part = imageops::crop_imm(from, x, y, w, h).to_image();
        imageops::overlay(&mut out, &part, to_x.into(), to_y.into());
    }
    imageops::resize(&out, wide * 8, high * 8, imageops::FilterType::Nearest)
}
fn store(image: &RgbaImage, folder: &Path, name: &str) -> String {
    let file = folder.join(format!("{name}.png"));
    let made = fs::create_dir_all(folder).is_ok() && image.save(&file).is_ok();
    // The time makes a look read a new one of the same name.
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    let now = now.map_or(0, |n| n.as_nanos());
    if made { format!("{}|{now}", file.display()) } else { String::new() }
}

fn place(folder: &Path, name: &str, slim: bool) -> PathBuf {
    folder.join(format!("skin-{name}{}.png", if slim { ".slim" } else { "" }))
}
fn save(folder: &Path, name: &str, skin: &Skin) -> std::io::Result<()> {
    fs::create_dir_all(folder)?;
    fs::write(place(folder, name, skin.slim), &skin.file)?;
    // Only one of the two shapes is right.
    let _ = fs::remove_file(place(folder, name, !skin.slim));
    Ok(())
}
fn saved(folder: &Path, name: &str) -> Option<One> {
    let mine = name == "worn";
    [true, false].into_iter().find_map(|slim| {
        let file = place(folder, name, slim);
        let age = file.metadata().and_then(|m| m.modified()).ok()?.elapsed();
        if !mine && age.is_ok_and(|a| a > WEEK) {
            return None;
        }
        One::new(if mine { "Chosen" } else { name }, fs::read(file).ok()?, Some(slim))
    })
}

/// Somebody's skin by their id, and none if they never chose one.
fn profile(name: &str, id: &str) -> Result<Option<One>, String> {
    let odd = || "Mojang answered something new.".to_string();
    let url = format!("https://sessionserver.mojang.com/session/minecraft/profile/{id}");
    let Some(found) = look_up(&url).map_err(|e| e.to_string())? else {
        return Ok(None);
    };
    let found: Value = serde_json::from_slice(&found).map_err(|_| odd())?;
    let all = found["properties"].as_array().into_iter().flatten();
    let Some(text) = { all }.find(|p| p["name"] == "textures") else {
        return Ok(None);
    };
    let text = text["value"].as_str().and_then(from_base64).ok_or_else(odd)?;
    let all: Value = serde_json::from_slice(&text).map_err(|_| odd())?;
    let all = &all["textures"];
    let picture = |what: &str| -> Result<Option<Vec<u8>>, String> {
        let Some(url) = all[what]["url"].as_str() else {
            return Ok(None);
        };
        let hash = url.split_once("textures.minecraft.net/texture/").map(|u| u.1);
        let hash = hash.filter(|h| !h.is_empty() && h.bytes().all(|b| b.is_ascii_hexdigit()));
        let url = format!("{}{}", kestrel_account::SKINS, hash.ok_or_else(odd)?);
        look_up(&url).map_err(|e| e.to_string())
    };
    let Some(file) = picture("SKIN")? else {
        return Ok(None);
    };
    let slim = all["SKIN"]["metadata"]["model"] == "slim";
    let mut one = One::new(name, file, Some(slim)).ok_or_else(odd)?;
    if name == YOURS {
        one.skin.cape = picture("CAPE")?;
    }
    Ok(Some(one))
}
fn player(name: &str, folder: &Path) -> Result<Option<One>, String> {
    let url = format!("https://api.mojang.com/users/profiles/minecraft/{name}");
    let Some(found) = look_up(&url).map_err(|e| e.to_string())? else {
        return Ok(None);
    };
    let who: Value = serde_json::from_slice(&found).unwrap_or_default();
    let (Some(called), Some(id)) = (who["name"].as_str(), who["id"].as_str()) else {
        return Err("Mojang answered something new.".into());
    };
    if id.len() != 32 || !id.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("Mojang answered something new.".into());
    }
    let one = profile(called, id)?;
    if let Some(one) = &one {
        let _ = save(folder, name, &one.skin);
    }
    Ok(one)
}
fn from_base64(text: &str) -> Option<Vec<u8>> {
    let (mut out, mut bits, mut have) = (Vec::new(), 0_u32, 0);
    for b in text.bytes().filter(|b| *b != b'=') {
        let n = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        };
        bits = bits << 6 | u32::from(n);
        have += 6;
        if have >= 8 {
            have -= 8;
            out.push((bits >> have) as u8);
        }
    }
    Some(out)
}
fn valid(name: &str) -> bool {
    (2..=16).contains(&name.len()) && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

/// What was done beside the game.
enum Did {
    /// What this player has. The number says who it was for.
    Own(u32, Vec<One>),
    Known(One),
    /// Nobody asks again, or it didn't work and somebody may.
    Rest(bool),
    Found(One, String),
    Said(String),
    Worn(bool, String),
}
pub struct Skins {
    folder: PathBuf,
    me: Me,
    /// How often another player came.
    turn: u32,
    all: Vec<Arc<One>>,
    /// So many at the front are of whoever plays now.
    own: usize,
    worn: Option<Arc<One>>,
    tried: Option<Arc<One>>,
    face: String,
    told: String,
    busy: bool,
    looking: usize,
    opened: bool,
    /// The page has to hear about it.
    news: bool,
    did: (Sender<Did>, Receiver<Did>),
}
fn same(a: &Option<Arc<One>>, b: &Arc<One>) -> bool {
    a.as_ref().is_some_and(|a| Arc::ptr_eq(a, b))
}
impl Skins {
    pub fn new(game: &Path) -> Self {
        Self {
            folder: game.join("kestrel places/skins"),
            me: Me::default(),
            turn: 0,
            all: Vec::new(),
            own: 0,
            worn: None,
            tried: None,
            face: String::new(),
            told: HINT.into(),
            busy: false,
            looking: 0,
            opened: false,
            news: true,
            did: channel(),
        }
    }
    /// Somebody plays. True if they are new here.
    pub fn me(&mut self, me: Me) -> bool {
        if self.turn > 0 && me.name == self.me.name && me.id == self.me.id {
            // The session may be another one.
            self.me = me;
            return false;
        }
        self.me = me;
        self.turn += 1;
        self.tried = None;
        if self.turn > 1 {
            self.told.clear();
        }
        true
    }
    fn aside(&self, work: impl FnOnce(&Path) -> Did + Send + 'static) {
        let (folder, to) = (self.folder.clone(), self.did.0.clone());
        thread::spawn(move || to.send(work(&folder)));
    }
    /// Find out what they wear. `usual` is the skin that the game gives them.
    pub fn start(&self, usual: Option<Vec<u8>>, slim: bool) {
        let (turn, id) = (self.turn, self.me.id.clone());
        self.aside(move |folder| {
            let own = if id.is_empty() { Ok(None) } else { profile(YOURS, &id) };
            let own = own.unwrap_or_else(|problem| {
                log::warn!("Your skin couldn't be loaded. {problem}");
                None
            });
            let own = own.or_else(|| One::new(YOURS, usual?, Some(slim)));
            let other = id.is_empty().then(|| saved(folder, "worn")).flatten();
            let all = own.into_iter().chain(other);
            Did::Own(turn, all.map(|o| o.drawn(folder)).collect())
        });
    }
    /// The well-known players are only looked up once somebody wants to see them.
    fn open(&mut self) {
        if self.opened || self.looking > 0 {
            return;
        }
        self.opened = true;
        self.looking = AT_ONCE;
        for first in 0..AT_ONCE {
            let to = self.did.0.clone();
            self.aside(move |folder| {
                for name in KNOWN.iter().skip(first).step_by(AT_ONCE) {
                    let one = saved(folder, name).map_or_else(|| player(name, folder), |o| Ok(Some(o)));
                    match one {
                        Ok(Some(one)) => drop(to.send(Did::Known(one.drawn(folder)))),
                        Ok(None) => {}
                        Err(problem) => {
                            // The page works without them.
                            log::warn!("The skin of {name} couldn't be loaded. {problem}");
                            return Did::Rest(false);
                        }
                    }
                }
                Did::Rest(true)
            });
        }
    }
    pub fn ask(&mut self, name: &str, first: &str, asks: &mut Vec<Ask>) {
        self.news = true;
        match name {
            "skin_page" => {
                self.told = HINT.into();
                self.open();
            }
            "skin_find" => self.find(first),
            "skin_file" => self.file(),
            "skin_try" => {
                let at = first.parse::<f64>().ok().filter(|n| *n >= 0.);
                if let Some(one) = at.and_then(|n| self.all.get(n as usize)).cloned() {
                    self.told.clear();
                    self.put_on(one, asks);
                }
            }
            "skin_undo" => self.undo(asks),
            "skin_wear" => self.keep(),
            _ => {}
        }
    }
    /// Back to what they wear.
    pub fn undo(&mut self, asks: &mut Vec<Ask>) {
        if self.tried.take().is_some() {
            self.told.clear();
            self.news = true;
            self.show(true, asks);
        }
    }
    fn put_on(&mut self, one: Arc<One>, asks: &mut Vec<Ask>) {
        let before = self.tried.clone().or(self.worn.clone());
        self.tried = Some(one.clone()).filter(|o| !same(&self.worn, o));
        if !same(&before, &one) {
            self.show(true, asks);
            asks.push(Ask::Home(vec!["sound".into(), "arrive".into()]));
        }
    }
    /// Tell the game what the player in the menu has on.
    fn show(&self, turns: bool, asks: &mut Vec<Ask>) {
        if let Some(on) = self.tried.as_ref().or(self.worn.as_ref()) {
            let mut skin = on.skin.clone();
            skin.cape = self.all.first().and_then(|a| a.skin.cape.clone());
            asks.push(Ask::Skin(Arc::new(skin), turns));
        }
    }
    fn find(&mut self, name: &str) {
        if !valid(name) {
            self.told = "Names have 2 to 16 letters, numbers or underscores.".into();
        } else if !self.busy {
            self.busy = true;
            self.told = format!("Looking for {name}.");
            let name = name.to_string();
            self.aside(move |folder| match player(&name, folder) {
                Ok(Some(one)) => {
                    let told = format!("This is {}'s skin.", one.name);
                    Did::Found(one.drawn(folder), told)
                }
                Ok(None) => Did::Said(format!(
                    "There is no player called {name}, or they never chose a skin."
                )),
                Err(problem) => {
                    log::warn!("The skin couldn't be loaded. {problem}");
                    Did::Said(
                        "The skin couldn't be loaded. Check your connection and try again.".into(),
                    )
                }
            });
        }
    }
    fn file(&mut self) {
        if std::mem::replace(&mut self.busy, true) {
            return;
        }
        self.aside(|folder| {
            let dialog = rfd::FileDialog::new().set_title("Choose a skin");
            let Some(file) = dialog.add_filter("Skins", &["png"]).pick_file() else {
                return Did::Said(String::new());
            };
            let name = file.file_stem().unwrap_or_default().to_string_lossy();
            let name: String = name.chars().take(16).collect();
            let small = file.metadata().is_ok_and(|m| m.len() < 1 << 20);
            let read = small.then(|| fs::read(&file).ok()).flatten();
            match read.and_then(|r| One::new(&name, r, None)) {
                Some(one) => Did::Found(one.drawn(folder), String::new()),
                None => Did::Said("That file isn't a skin. Skins are 64 by 64 pixels.".into()),
            }
        });
    }
    /// Make it the player's skin, for everybody if there is an account.
    fn keep(&mut self) {
        let Some(one) = self.tried.clone().filter(|_| !self.busy) else {
            return;
        };
        self.busy = true;
        let session = self.me.session.clone();
        self.told = if session.is_empty() { "" } else { "Sending it to Mojang." }.into();
        self.aside(move |folder| {
            if session.is_empty() {
                return match save(folder, "worn", &one.skin) {
                    Ok(()) => {
                        Did::Worn(true, "Only you see it here, since you aren't signed in.".into())
                    }
                    Err(_) => Did::Worn(false, "The skin couldn't be saved.".into()),
                };
            }
            let said = match wear(&session, one.skin.slim, &one.skin.file) {
                Ok(200..300) => {
                    return Did::Worn(
                        true,
                        "You wear this skin now. Others may see it only after they or you join again."
                            .into(),
                    );
                }
                Ok(401) => "Your sign-in has run out. Add your account again to renew it.",
                Ok(429) => "Mojang wants a break between new skins. Try again in a minute.",
                Ok(_) => "Mojang didn't take this skin. Try again later.",
                Err(_) => "Mojang couldn't be reached. Check your connection and try again.",
            };
            Did::Worn(false, said.into())
        });
    }
    /// The page again, if there is something new.
    pub fn catch_up(&mut self, again: bool, asks: &mut Vec<Ask>) -> Option<Value> {
        let sound = |what: &str| Ask::Home(vec!["sound".into(), what.into()]);
        let wave = || Ask::Home(vec!["wave".into()]);
        while let Ok(did) = self.did.1.try_recv() {
            self.news = true;
            match did {
                // Somebody else plays already.
                Did::Own(turn, _) if turn != self.turn => {}
                Did::Own(_, own) => {
                    let before = self.worn.is_some();
                    self.all.drain(..self.own);
                    self.own = own.len();
                    self.all.splice(..0, own.into_iter().map(Arc::new));
                    self.worn = self.all[..self.own].last().cloned();
                    self.tried = None;
                    self.head();
                    self.show(before, asks);
                    if before {
                        asks.push(wave());
                    }
                }
                Did::Known(one) => {
                    if !self.all.iter().any(|a| a.name.eq_ignore_ascii_case(&one.name)) {
                        self.all.push(Arc::new(one));
                    }
                }
                Did::Rest(fine) => {
                    self.looking -= 1;
                    self.opened &= fine;
                }
                Did::Found(one, told) => {
                    (self.busy, self.told) = (false, told);
                    let mut at = 0;
                    let worn = self.worn.clone();
                    self.all.retain(|a| {
                        at += 1;
                        at <= 1 || same(&worn, a) || !a.name.eq_ignore_ascii_case(&one.name)
                    });
                    self.own = self.own.min(self.all.len());
                    let one = Arc::new(one);
                    // Behind the player's own.
                    self.all.insert(self.own, one.clone());
                    self.put_on(one, asks);
                }
                Did::Said(told) => {
                    if !told.is_empty() {
                        asks.push(sound("back"));
                    }
                    (self.busy, self.told) = (false, told);
                }
                Did::Worn(fine, told) => {
                    (self.busy, self.told) = (false, told);
                    if fine && let Some(one) = self.tried.take() {
                        self.worn = Some(one);
                        self.head();
                        asks.push(wave());
                    }
                }
            }
        }
        (std::mem::take(&mut self.news) || again).then(|| self.data())
    }
    fn head(&mut self) {
        if let Some(worn) = &self.worn {
            let parts = [[8, 8, 8, 8, 0, 0], [40, 8, 8, 8, 0, 0]];
            self.face = store(&pasted(&worn.image, &parts, [8, 8]), &self.folder, "face");
        }
    }
    fn data(&self) -> Value {
        let at = |one: Option<&Arc<One>>| {
            let at = one.and_then(|o| self.all.iter().position(|a| Arc::ptr_eq(a, o)));
            at.map_or(-1, |at| at as i64)
        };
        let all = self.all.iter().map(|o| json!({ "name": o.name, "picture": o.picture }));
        json!({
            "all": all.collect::<Vec<_>>(), "face": self.face, "worn": at(self.worn.as_ref()),
            "tried": at(self.tried.as_ref().or(self.worn.as_ref())), "told": self.told,
            "busy": self.busy, "looking": self.looking > 0,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn png(image: &RgbaImage) -> Vec<u8> {
        let mut to = std::io::Cursor::new(Vec::new());
        image.write_to(&mut to, image::ImageFormat::Png).unwrap();
        to.into_inner()
    }
    fn look(color: u8) -> Vec<u8> {
        png(&RgbaImage::from_pixel(64, 64, Rgba([color, 0, 0, 255])))
    }
    fn wait(skins: &mut Skins, asks: &mut Vec<Ask>, done: impl Fn(&Value) -> bool) -> Value {
        for _ in 0..500 {
            if let Some(news) = skins.catch_up(true, asks).filter(&done) {
                return news;
            }
            thread::sleep(Duration::from_millis(10));
        }
        panic!("It never came.")
    }

    #[test]
    fn someone_without_an_account_tries_and_wears() {
        let dir = tempfile::tempdir().unwrap();
        let mut skins = Skins::new(dir.path());
        let me = Me { name: "Robin".into(), ..Me::default() };
        assert!(skins.me(me.clone()));
        assert!(!skins.me(me.clone()));
        skins.start(Some(look(1)), false);
        let mut asks = Vec::new();
        let news = wait(&mut skins, &mut asks, |n| n["worn"] == 0);
        assert!(news["face"].as_str().unwrap().contains("face.png|"));
        assert!(matches!(&asks[..], [Ask::Skin(_, false)]));
        // As if it had been found.
        let one = One::new("Wren", look(2), None).unwrap().drawn(&skins.folder);
        skins.did.0.send(Did::Found(one, "Here.".into())).unwrap();
        let news = wait(&mut skins, &mut asks, |n| n["told"] == "Here.");
        assert_eq!([&news["worn"], &news["tried"]], [0, 1]);
        assert!(matches!(&asks[1..], [Ask::Skin(_, true), Ask::Home(_)]));
        skins.ask("skin_wear", "", &mut asks);
        let news = wait(&mut skins, &mut asks, |n| n["busy"] == false);
        assert_eq!([&news["worn"], &news["tried"]], [1, 1]);
        // It is still theirs the next time.
        let mut skins = Skins::new(dir.path());
        skins.me(me);
        skins.start(Some(look(1)), false);
        let news = wait(&mut skins, &mut asks, |n| n["worn"] == 1);
        assert_eq!(news["all"][1]["name"], "Chosen");
        skins.ask("skin_find", "no name", &mut asks);
        assert!(!skins.busy);
    }
    #[test]
    fn old_skins_get_both_arms() {
        let mut old = RgbaImage::from_pixel(64, 32, Rgba([9, 9, 9, 255]));
        old.put_pixel(44, 20, Rgba([200, 0, 0, 255]));
        let one = One::new("Notch", png(&old), None).unwrap();
        assert!(!one.skin.slim);
        assert_eq!(one.image[(39, 52)].0, [200, 0, 0, 255]);
        assert_eq!(one.image[(40, 8)].0[3], 0);
        assert!(One::new("Large", png(&RgbaImage::new(128, 128)), None).is_none());
    }
    #[test]
    fn base64_is_read() {
        assert_eq!(from_base64("eyJhIjoxfQ==").unwrap(), b"{\"a\":1}");
        assert!(from_base64("a b").is_none());
    }
}
