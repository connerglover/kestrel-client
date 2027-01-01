//! Sparrow inside Horizon. Horizon says what goes on in the game through `kestrel-seam`, and
//! this passes it to the same library that runs inside the official game.
mod blocks;
mod book;
mod casts;
mod files;
mod hud;
mod menus;
mod maker;
mod names;
mod paper;
mod sheets;
mod skins;
mod veil;
mod wash;
mod world;

use kestrel_bridge::{Block, Host, Lent as Loan, Own, Share};
use kestrel_online::Online;
use kestrel_seam::{
    Pushed, Sticks,
    Answer, Ask, Counted, Drawn, Eye, Input, Sparrow, Lent, Menu, Mesh, News, Now, Said, Scene,
    Sheet, Wears, What,
    live::{Game, Named, Wire},
};
use menus::Menus;
use names::Names;
use sheets::Sheets;
use std::{collections::BTreeSet, path::PathBuf, time::Instant};

/// As large as the one that the official game shares with Sparrow.
const ROOM: usize = 1 << 16;
/// One of the library's answers: it wants to draw the world.
const WORLD: i32 = 16;
const FIRST: &str = "onboardAccessibility:false\ntutorialStep:none\njoinedFirstServer:true\n";
/// The parts of the HUD that the game can draw itself.
const PLACES: usize = Own::NAMES.len();

/// Writes values the way `Block` reads them.
#[derive(Default)]
struct Out(Vec<u8>);
impl Out {
    fn int(&mut self, n: i32) -> &mut Self {
        self.0.extend(n.to_ne_bytes());
        self
    }
    fn on(&mut self, on: bool) -> &mut Self {
        self.int(on.into())
    }
    fn num(&mut self, n: f32) -> &mut Self {
        self.0.extend(n.to_ne_bytes());
        self
    }
    fn text(&mut self, text: &str) -> &mut Self {
        let text = &text[..text.floor_char_boundary(1024)];
        self.int(text.len() as i32);
        self.0.extend(text.as_bytes());
        self
    }
    fn wire(&mut self, value: &impl Wire) -> &mut Self {
        value.put(&mut |bytes| self.0.extend(bytes));
        self
    }
}

struct Inside {
    /// Where plugins and looks are, and where the game keeps its files.
    folders: [PathBuf; 2],
    /// Begins with the first picture, since that brings the graphics card.
    host: Option<Host>,
    /// What plugins can change in the game.
    changes: Vec<String>,
    /// Sparrow had a problem and stays off.
    broken: bool,
    now: Now,
    /// Which menu was open in the last frame.
    open: Menu,
    names: Names,
    /// What the player's things in this world are called.
    named: Vec<Named>,
    /// The items that Sparrow's own counter counts.
    wishes: String,
    /// The HUD looks like Minecraft's own, with its colors.
    classic: bool,
    bars: hud::Bars,
    /// The last news about the HUD.
    told: String,
    /// How wide the scoreboard is and how many rows it has.
    board: [f32; 2],
    menus: Menus,
    sheets: Sheets,
    /// Files of the pack that a look asked for by itself.
    asked: BTreeSet<String>,
    /// What to pass on with the next answer.
    files: Vec<String>,
    asks: Vec<Ask>,
    /// The blocks' pictures, as the library has them.
    world: world::Sheets,
    ruler: Option<world::Ruler>,
    casts: Option<casts::Casts>,
    eye: Eye,
    book: book::Book,
    /// Something shows beside the pointer.
    tip: bool,
    /// Something of the controller's is above the open screen.
    pad: bool,
    /// The last frame, while motion blurs, and when it was.
    trail: Option<wash::Wash>,
    drawn: Instant,
    colors: Option<wash::Wash>,
    veil: Option<veil::Cloth>,
    /// The file of the skin that the game gives the player, until it came.
    usual: String,
    /// The pack's portal, one picture below the other.
    portal: image::RgbaImage,
    online: Online,
    began: Instant,
    /// A server to join once the player left where they are, and whether they leave already.
    follow: Option<(String, bool)>,
}

/// Let Sparrow take over the HUD, menus and plugins. `addon` is the folder that a build of
/// Sparrow puts beside the official game.
pub fn install(addon: PathBuf, game: PathBuf) {
    // The game asks about a narrator and teaches how to walk the first time it starts, which
    // would come before Sparrow's own menu.
    let options = game.join("options.txt");
    if !options.exists()
        && let Err(problem) = std::fs::write(&options, FIRST)
    {
        log::warn!("Could not write the first options. {problem}");
    }
    menus::take_over(&game);
    kestrel_seam::install(Box::new(Inside {
        menus: Menus::new(game.clone()),
        online: Online::new(&game),
        began: Instant::now(),
        follow: None,
        folders: [addon, game],
        host: None,
        changes: Vec::new(),
        broken: false,
        now: Now::default(),
        open: Menu::None,
        names: Names::default(),
        named: Vec::new(),
        wishes: String::new(),
        classic: false,
        bars: hud::Bars::default(),
        told: String::new(),
        board: [0.; 2],
        sheets: Sheets::default(),
        asked: BTreeSet::new(),
        files: wants(),
        asks: Vec::new(),
        world: world::Sheets::default(),
        ruler: None,
        casts: None,
        eye: Eye::default(),
        book: book::Book::default(),
        trail: None,
        drawn: Instant::now(),
        colors: None,
        veil: None,
        usual: String::new(),
        portal: image::RgbaImage::new(1, 1),
        tip: false,
        pad: false,
    }));
}

fn wants() -> Vec<String> {
    let mut all = Sheets::wants();
    all.push(veil::PORTAL.into());
    all
}

/// `game` without what Sparrow fills in itself, in the order that `Host::hud` reads.
fn put_game(to: &mut Out, game: &Game, counted: &Counted, named: &[Named]) {
    let g = game;
    to.wire(&g.always)
        .wire(&g.keys)
        .wire(&g.player)
        .wire(&g.items);
    to.wire(&g.world)
        .wire(&g.server)
        .wire(&g.fight)
        .wire(&g.aim);
    to.int(counted.won).int(counted.swings).int(counted.landed);
    to.num(counted.reach).int(g.wheel.turned).int(counted.mined);
    to.wire(&g.act).wire(&g.heard).wire(&g.block).wire(&g.extra);
    to.wire(&g.around).wire(&g.land).wire(&g.got).wire(&g.duel);
    for i in 0..16 {
        to.wire(&named.get(i).copied().unwrap_or_default());
    }
}

/// What the game has to draw. Whatever it can't draw yet is left out.
fn pictures(
    block: &mut Block<'_>,
    names: &Names,
    heads: &book::Book,
) -> Result<Vec<Drawn>, String> {
    let count = block.int()?.max(0);
    let all = (0..count).map(|_| {
        let [what, id, kind] = [block.int()?, block.int()?, block.int()?];
        let left = block.num()?;
        let mut eight = [0.; 8];
        for n in &mut eight {
            *n = block.num()?;
        }
        let [x, y, w, h, clip @ ..] = eight;
        let turn = block.num()?;
        let what = match what {
            0 => names.item_name(id, kind).map(|n| What::Item(n, left)),
            1 => names.effect_name(id).map(What::Effect),
            8 => names
                .item_name(id, kind)
                .map(|n| What::Items(n, left as i32)),
            9 => usize::try_from(id).ok().map(What::Place),
            4 => heads.head(id).map(What::Head),
            2 => usize::try_from(id).ok().map(What::Slot),
            3 => usize::try_from(id).ok().map(What::Icon),
            5 => usize::try_from(id).ok().map(What::Figure),
            6 => Some(What::Line(id as u32, kind.max(0) as usize)),
            7 => Some(What::Window),
            12 => usize::try_from(id).ok().map(What::Sky),
            13 => usize::try_from(id).ok().map(What::Press),
            _ => None,
        };
        Ok(what.map(|what| Drawn {
            what,
            at: [x, y, w, h],
            clip,
            turn,
        }))
    });
    all.filter_map(Result::transpose).collect()
}

impl Inside {
    fn begin(&mut self, lent: &Lent<'_>) -> Result<(), String> {
        let share = Share::open(lent.device.clone(), lent.queue.clone());
        let [addon, game] = &self.folders;
        let mut out = Out::default();
        out.text(&addon.to_string_lossy());
        out.text(&game.to_string_lossy());
        // shortcut: the window stands in for the display, which only sets how large the window
        // of the profile editor may be.
        let [w, h] = self.now.size.map(|n| n as i32);
        out.int(w).int(h).int(60);
        out.0.resize(ROOM, 0);
        let host = Host::open(share, &mut Block::new(&mut out.0))?;
        self.changes = host.change_names().split(',').map(Into::into).collect();
        self.online.owns(host.owned());
        self.host = Some(host);
        log::info!("Sparrow is ready.");
        Ok(())
    }
    fn send(&mut self, news: &[u8]) {
        let Some(host) = &mut self.host else { return };
        let mut room = [0; 1024];
        if let Err(problem) = host.tell(&mut Block::new(&mut room), news) {
            log::warn!("Sparrow could not read the news. {problem}");
        }
    }
    /// Something for the player's book. Answers with what the library wants, and its words.
    fn note(&mut self, news: &serde_json::Value) -> (i32, String) {
        let Some(host) = &mut self.host else {
            return Default::default();
        };
        let mut room = [0; 1024];
        let mut block = Block::new(&mut room);
        let news = news.to_string();
        let done = host
            .tell(&mut block, news.as_bytes())
            .unwrap_or_else(|problem| {
                log::warn!("Sparrow could not read the news. {problem}");
                0
            });
        block.rewind();
        let words = if done == book::USE {
            block.text()
        } else {
            Ok(String::new())
        };
        (done, words.unwrap_or_default())
    }
    fn send_file(&mut self, name: &str, file: &[u8]) {
        let mut news = format!("art {name}\n").into_bytes();
        news.extend(file);
        self.send(&news);
    }
    /// Everything goes back to how the game does it after a problem.
    fn checked(
        &mut self,
        answer: &mut Answer,
        work: impl FnOnce(&mut Self, &mut Answer) -> Result<(), String>,
    ) {
        if !self.broken
            && let Err(problem) = work(self, answer)
        {
            log::error!("Sparrow is off. {problem}");
            self.broken = true;
            self.host = None;
            self.world = world::Sheets::default();
        }
        if self.broken {
            *answer = Answer {
                broken: true,
                ..Answer::default()
            };
            return;
        }
        answer.art.append(&mut self.files);
        answer.asks.append(&mut self.asks);
    }
    /// Draw with the game's commands and picture.
    fn draw(
        &mut self,
        lent: Lent<'_>,
        work: impl FnOnce(&mut Host) -> Result<(), String>,
    ) -> Result<(), String> {
        if self.host.is_none() {
            self.begin(&lent)?;
            // A world can be open before the first picture.
            if let Some(news) = self.book.again() {
                self.note(&news);
            }
        }
        let Some(host) = &mut self.host else {
            return Ok(());
        };
        host.share.whole = kestrel_seam::shared::CARD.num();
        let new = lent.device.create_command_encoder(&Default::default());
        host.share.lend(Loan {
            encoder: std::mem::replace(lent.encoder, new),
            before: std::mem::take(lent.before),
            picture: lent.picture.clone(),
        });
        let done = work(host);
        host.mark(0);
        if let Some(back) = host.share.back() {
            *lent.encoder = back.encoder;
            *lent.before = back.before;
        }
        done
    }

    fn want(&mut self, files: impl Iterator<Item = String>) {
        for file in files {
            // Looks come from anyone, and nobody needs more than this.
            if self.asked.len() < 200 && self.asked.insert(file.clone()) {
                self.files.push(file);
            }
        }
    }

    /// Looks know effects by number.
    fn number_effects(&mut self, view: &mut serde_json::Value) {
        for list in ["/view/effects", "/view/powers", "/view/more"] {
            let all = view.pointer_mut(list);
            for one in all.and_then(|a| a.as_array_mut()).into_iter().flatten() {
                let id = self.names.effect(one["id"].as_str().unwrap_or_default());
                one["id"] = id.into();
            }
        }
    }

    /// And items as well.
    fn number_items(&mut self, view: &mut serde_json::Value) {
        for list in [
            "/progress/achievements",
            "/progress/trees",
            "/progress/items",
            "/progress/mobs",
            "/layers",
            "/blocks",
        ] {
            let all = view.pointer_mut(list);
            for one in all.and_then(|a| a.as_array_mut()).into_iter().flatten() {
                let (id, kind) = self.names.item(one["item"].as_str().unwrap_or_default());
                one["item"] = id.into();
                one["data"] = kind.into();
            }
        }
    }

    fn hud(&mut self, lent: Lent<'_>, answer: &mut Answer) -> Result<(), String> {
        let n = &self.now;
        let mut out = Out::default();
        let seen = if n.seen { n.size } else { [0; 2] };
        out.int(seen[0] as i32).int(seen[1] as i32).num(n.dpi);
        out.num(n.gui);
        let c = &n.chat;
        // As large as the options let it be, and six wider with its own margin.
        out.num((c.width * 280. + 40.).floor() + 6.);
        out.num((c.closed * 160. + 20.).floor());
        let sizes = [
            c.width * 280. + 40.,
            c.closed * 160. + 20.,
            c.open * 160. + 20.,
        ];
        for n in sizes.into_iter().chain([c.scale, c.opacity * 0.9 + 0.1]) {
            out.num(n);
        }
        out.on(c.hidden).num(self.board[0]).num(self.board[1]);
        out.on(n.live.is_some());
        if let Some(game) = &n.live {
            out.int(n.held.len() as i32);
            n.held.iter().for_each(|k| {
                out.int(*k);
            });
            put_game(&mut out, game, &n.counted, &self.named);
        }
        out.0.resize(ROOM, 0);
        let mut block = Block::new(&mut out.0);
        let mut flags = 0;
        self.draw(lent, |host| {
            flags = host.hud(&mut block)?;
            answer.world = host.wants() & WORLD != 0;
            Ok(())
        })?;
        block.rewind();
        answer.places.clear();
        for _ in 0..PLACES {
            let how = block.int()?;
            answer
                .places
                .push((how, [block.num()?, block.num()?, block.num()?]));
        }
        let count = block.int()?.clamp(0, 512);
        answer.watched = (0..count).map(|_| block.int()).collect::<Result<_, _>>()?;
        answer.changes.clear();
        for _ in 0..block.int()? {
            let (at, value) = (block.int()?, block.num()?);
            if let Some(name) = self.changes.get(at as usize) {
                answer.changes.push((name.clone(), value));
            }
        }
        let wanted = block.text()?;
        self.want(wanted.lines().filter_map(menus::pack_picture));
        answer.say = block.text()?;
        self.wishes = block.text()?;
        answer.cross = block.text()?;
        answer.marks = block.text()?.lines().filter_map(mark).collect();
        for kind in block.text()?.lines() {
            answer.moments += kind;
            answer.moments.push('\n');
        }
        answer.on_hud = pictures(&mut block, &self.names, &self.book)?;
        if !self.now.seen && !answer.editing {
            answer.on_hud.clear();
        }
        answer.lists = flags & 1 != 0;
        self.classic = flags & 4 != 0;
        answer.all = flags & 2 != 0;
        answer.opens |= flags & 8 != 0;
        answer.covers = flags & 16 != 0;
        Ok(())
    }

    fn menu(&mut self, lent: Lent<'_>, answer: &mut Answer) -> Result<(), String> {
        let n = &self.now;
        let mut out = Out::default();
        out.int(n.size[0] as i32).int(n.size[1] as i32).num(n.dpi);
        out.int(n.menu as i32).text(&n.player).text(&n.mode);
        out.0.resize(ROOM, 0);
        self.open = n.menu;
        self.menus.catch_up(&mut self.asks);
        let mut news = std::mem::take(&mut self.menus.next);
        if let Some(maker) = news.get_mut("maker") {
            self.number_items(maker);
        }
        if self.host.is_none() {
            self.begin(&lent)?;
        }
        if !news.is_empty() {
            self.send(serde_json::Value::from(news).to_string().as_bytes());
        }
        let mut block = Block::new(&mut out.0);
        let mut todo = 0;
        self.draw(lent, |host| {
            todo = host.frame(&mut block)?;
            Ok(())
        })?;
        let has = |bit: i32| todo & bit != 0;
        block.rewind();
        if has(32) {
            let asks: Vec<serde_json::Value> =
                serde_json::from_str(&block.text()?).map_err(|e| e.to_string())?;
            for ask in &asks {
                if ask[0] == "online_do" {
                    if let Some(address) = self.online_do(ask) {
                        self.follow = Some((address, false));
                    }
                    continue;
                }
                self.menus.ask(ask, answer);
            }
            let art = std::mem::take(&mut answer.art);
            self.want(art.into_iter());
        }
        answer.on_menu = if is_open(self.open) {
            pictures(&mut block, &self.names, &self.book)?
        } else {
            Vec::new()
        };
        answer.resume |= has(1);
        answer.quit |= has(2);
        answer.respawn |= has(8);
        answer.world = has(WORLD);
        answer.typing = has(64);
        answer.editing = has(128);
        answer.views = has(256);
        answer.clear = has(1024);
        answer.flat = has(2048);
        Ok(())
    }
}
fn is_open(menu: Menu) -> bool {
    menu != Menu::None
}

impl Inside {
    fn online_do(&mut self, ask: &serde_json::Value) -> Option<String> {
        let word = |at: usize| ask[at].as_str().unwrap_or_default().trim();
        self.online.press(word(1), word(2))
    }
}

impl Sparrow for Inside {
    fn online(&mut self, name: Option<&str>, near: &[u128], address: &str) -> kestrel_seam::Online {
        let o = &mut self.online;
        o.at(address);
        if o.tick(self.began.elapsed().as_secs_f64(), name.unwrap_or_default(), name.is_some()) {
            self.menus.tell("online", o.data());
        }
        if let (Some(host), Some(ids)) = (&mut self.host, o.bought()) {
            host.owns(ids);
        }
        // Whoever follows somebody leaves first, and the world is saved on the way.
        if self.now.menu == Menu::Home {
            if let Some((address, _)) = self.follow.take() {
                self.menus.join(&address, &mut self.asks);
            }
        } else if let Some((_, leaves @ false)) = &mut self.follow {
            *leaves = true;
            kestrel_seam::answer(|a| a.quit = true);
        }
        let ids: Vec<_> = near.iter().map(|id| format!("{id:032x}")).collect();
        o.near(&ids);
        type Look = Option<(kestrel_online::talk::Look, Option<(String, f64)>)>;
        let wears = |id: u128, icon: bool, look: Look| {
            let (look, emote) = look.or_else(|| icon.then(Default::default))?;
            Some(Wears {
            id,
            icon,
            cape: look.cape,
            hat: look.hat,
            wings: look.wings,
            shoulder: look.shoulder,
            companion: look.companion,
            emote: emote.map(|(name, since)| (name, since as f32)),
            })
        };
        let all = near.iter().zip(&ids);
        kestrel_seam::Online {
            there: o.there(),
            on: o.on(),
            join: o.join(),
            mine: o.me().and_then(|me| wears(0, o.icon(&me), o.look(&me))),
            all: all.filter_map(|(id, text)| wears(*id, o.icon(text), o.look(text))).collect(),
        }
    }
    fn joined(&mut self, well: bool) {
        self.online.joined(well);
    }
    fn open(&mut self, page: &str) {
        if let Some(host) = &mut self.host {
            host.open_page(page);
        }
    }
    fn sky(&mut self) -> Option<&mut kestrel_seam::sky::Sky> {
        self.host.as_mut().map(|h| &mut h.sky)
    }
    fn now(&mut self, mut now: Now) {
        // The game tells this once in each frame, so the one before is over. What comes
        // now is the game's own until Sparrow draws.
        if let Some(host) = &mut self.host {
            host.mark(100);
            host.mark(0);
        }
        self.named = hud::number(&mut now, &mut self.names, &self.wishes);
        let hud = now.hud.take();
        for news in hud
            .iter()
            .flat_map(|h| self.book.hud(h))
            .collect::<Vec<_>>()
        {
            self.note(&news);
        }
        if let (Some(hud), Some(game)) = (hud, &now.live) {
            self.board = hud.board.as_ref().map_or([0.; 2], |(title, rows)| {
                [hud::board_wide(title, rows)[1] + 4., rows.len() as f32]
            });
            if self.host.is_some() {
                let mut news = self.bars.game(&now, &hud, game, self.classic);
                news["game"]["online"] = self.online.hud();
                let news = news.to_string();
                if news != self.told {
                    self.send(news.as_bytes());
                    self.told = news;
                }
            }
        }
        if now.live.is_none() {
            self.bars.forget();
            self.told.clear();
        }
        self.now = now;
    }
    fn under(&mut self, mut lent: Lent<'_>, answer: &mut Answer) {
        let passed = std::mem::replace(&mut self.drawn, Instant::now()).elapsed();
        if self.now.veil.keep {
            veil::keep(&mut self.veil, &mut lent, &self.portal);
        }
        let plays = self.now.live.is_some() && self.now.menu == Menu::None && !self.broken;
        match answer.change("blur").filter(|n| *n > 0. && plays) {
            Some(much) => wash::trail(&mut self.trail, &mut lent, much, passed.as_secs_f32()),
            None => self.trail = None,
        }
        // The game's own rule: without a world there is only the HUD in the editor.
        if self.now.live.is_some() || answer.editing {
            self.checked(answer, |k, answer| k.hud(lent, answer));
        } else {
            answer.on_hud.clear();
        }
    }
    fn over(&mut self, mut lent: Lent<'_>, answer: &mut Answer) {
        veil::draw(&mut self.veil, &mut lent, &self.portal, &self.now.veil);
        // Sparrow hears once that its menu closed.
        if is_open(self.now.menu) || is_open(self.open) || self.host.is_none() {
            self.checked(answer, |k, answer| k.menu(lent, answer));
        }
    }
    fn above(&mut self, mut lent: Lent<'_>, answer: &mut Answer) {
        if (self.tip || self.pad) && self.now.menu == Menu::View {
            self.checked(answer, |k, _| {
                let n = &k.now;
                let mut out = Out::default();
                out.int(n.size[0] as i32).int(n.size[1] as i32).num(n.dpi);
                let lent = Lent {
                    before: &mut *lent.before,
                    encoder: &mut *lent.encoder,
                    ..lent
                };
                k.draw(lent, |host| {
                    host.above(&mut Block::new(&mut out.0)).map(|_| ())
                })
            });
        }
        match answer
            .change("color_eyes")
            .filter(|n| *n > 0. && !self.broken)
        {
            Some(_) if kestrel_seam::shared::SHOT.get() == 1 => {}
            Some(kind) => {
                let help = answer.change("color_help").unwrap_or(1.);
                wash::colors(&mut self.colors, &mut lent, kind, help);
            }
            None => self.colors = None,
        }
    }
    fn input(&mut self, input: Input) {
        if !self.menus.listening.is_empty() {
            let code = match input {
                Input::Key { code, .. } => Some(code),
                Input::Button {
                    which, down: true, ..
                } => Some(which - 100),
                _ => None,
            };
            if let Some(code) = code {
                self.menus.heard(code, &mut self.asks);
                return;
            }
        }
        let mut out = Out::default();
        let dpi = self.now.dpi.max(0.5);
        match input {
            Input::Pointer { at, alt } => {
                out.int(0).num(at[0] / dpi).num(at[1] / dpi).on(alt);
            }
            Input::Button {
                which: 0,
                down,
                shift,
                ctrl,
            } => {
                out.int(1).on(down).on(shift).on(ctrl);
            }
            Input::Button { which, down, .. } => {
                out.int(5).int(which).on(down);
            }
            Input::Wheel {
                notches,
                shift,
                ctrl,
            } => {
                out.int(2).num(notches).on(shift).on(ctrl);
            }
            Input::Key {
                code,
                shift,
                ctrl,
                repeat,
                letter,
            } => {
                out.int(3).int(code).on(shift).on(ctrl).on(repeat);
                out.int(letter.map_or(0, |l| l as i32));
            }
            Input::Text(text) => {
                out.int(4).text(&text);
            }
        }
        out.0.resize(out.0.len().max(256), 0);
        if let Some(host) = &mut self.host
            && let Err(problem) = host.input(&mut Block::new(&mut out.0))
        {
            log::warn!("Sparrow could not take the input. {problem}");
        }
    }
    fn sticks(&mut self, sticks: &Sticks) -> Option<Pushed> {
        let host = self.host.as_mut().filter(|_| !self.broken)?;
        let mut out = Out::default();
        let flags = [sticks.aiming, sticks.menu, sticks.using, sticks.crossed];
        out.int({ flags.iter().zip(0..) }.map(|(on, i)| i32::from(*on) << i).sum());
        out.int(sticks.felt.len() as i32);
        for (what, strong) in &sticks.felt {
            out.int(*what).num(*strong);
        }
        out.int(sticks.hints.len() as i32);
        for (what, text) in &sticks.hints {
            out.int(*what).text(text);
        }
        out.0.resize(ROOM, 0);
        let mut block = Block::new(&mut out.0);
        host.pretend(sticks.pretend);
        let mut read = || {
            if host.sticks(&mut block)? == 0 {
                return Ok(None);
            }
            block.rewind();
            let state = block.int()?;
            let mut now = Pushed {
                types: state & 1 != 0,
                snaps: state & 2 != 0,
                buttons: block.int()? as u32,
                actions: block.int()? as u32,
                ..Pushed::default()
            };
            for pair in [&mut now.pointer, &mut now.turn, &mut now.by] {
                *pair = [block.num()?, block.num()?];
            }
            for _ in 0..block.int()? {
                now.keys.push(block.text()?);
            }
            Ok::<_, String>(Some(now))
        };
        let now = read().unwrap_or_else(|problem| {
            log::warn!("Sparrow could not read the controller. {problem}");
            None
        });
        self.pad = now.as_ref().is_some_and(|n| n.types || !sticks.hints.is_empty());
        now
    }
    fn news(&mut self, news: News) {
        match &news {
            News::Players(list) => {
                let list = self.book.list(list.as_ref(), self.classic);
                self.send(list.to_string().as_bytes());
            }
            News::Place(place) => {
                let news = self.book.place(place.as_ref());
                let (done, id) = self.note(&news);
                if done == book::USE {
                    // The options change between two frames.
                    self.asks.push(Ask::Profile(
                        serde_json::json!(["profile_use", id]).to_string(),
                    ));
                }
            }
            News::Sky(s) => {
                self.note(&book::sky(s));
            }
            News::Arrived => {
                self.note(&book::about("arrived"));
            }
            News::Clip(kept) => {
                let mut news = book::about("clip");
                news["kept"] = (*kept).into();
                self.note(&news);
            }
            News::Taped => {
                self.note(&book::about("taped"));
            }
            News::View(view) => {
                let mut view = serde_json::from_str(view).unwrap_or_default();
                self.number_effects(&mut view);
                self.number_items(&mut view);
                self.menus.view(view);
            }
            News::Tip(lines) => {
                self.tip = !lines.is_empty();
                let lines = lines.iter().map(|l| hud::spans(l, 0xffffff, self.classic));
                let lines = self.tip.then(|| lines.collect::<serde_json::Value>());
                self.menus.tell("tip", lines.unwrap_or_default());
            }
            _ => {}
        }
        self.menus.news(news, &mut self.asks);
    }
    fn said(&mut self, said: Said) -> bool {
        let news = self.book.said(&said, &self.now.player, self.classic);
        news.is_some_and(|news| self.note(&news).0 == book::HIDE)
    }
    fn me(&mut self, me: kestrel_seam::Me, usual: String) {
        if self.menus.skins.me(me) {
            self.files.push(usual.clone());
            self.usual = usual;
        }
    }
    fn profile(&mut self, ask: &str) -> bool {
        let Some(host) = &mut self.host else {
            return false;
        };
        let ask: serde_json::Value = serde_json::from_str(ask).unwrap_or_default();
        let news = serde_json::json!({ "profile_do": ask }).to_string();
        let mut room = [0; 1024];
        let done = host.tell(&mut Block::new(&mut room), news.as_bytes());
        if let Ok(1) = done
            && ask[0] == "profile_use"
        {
            let mut news = book::about("switched");
            news["id"] = ask[1].as_str().and_then(|n| n.parse::<f64>().ok()).into();
            self.note(&news);
        }
        done == Ok(1)
    }
    fn art(&mut self, name: &str, file: Option<Vec<u8>>) {
        if name == self.usual {
            self.usual.clear();
            self.menus.skins.start(file, name.contains("/slim/"));
            return;
        }
        if name == veil::PORTAL {
            let read = file.and_then(|f| image::load_from_memory(&f).ok());
            self.portal = read.map_or_else(|| image::RgbaImage::new(1, 1), |i| i.into_rgba8());
            self.veil = None;
            return;
        }
        for (sheet, picture) in self.sheets.take(name, file.as_deref()).unwrap_or_default() {
            if sheet == "letters" {
                self.menus.letters = image::load_from_memory(&picture).ok().map(|i| i.into_rgba8());
            }
            self.send_file(sheet, &picture);
        }
        if self.asked.contains(name) {
            let short = name
                .trim_start_matches("textures/")
                .trim_end_matches(".png");
            self.send_file(&format!("pack {short}"), &file.unwrap_or_default());
        }
    }
    fn fresh(&mut self) {
        self.sheets.forget();
        self.files = wants();
        self.files.extend(self.asked.iter().cloned());
    }

    fn sheet(&mut self, sheet: Sheet<'_>) {
        self.world_sheet(sheet);
    }
    fn moving(&mut self, layer: usize, edge: u32, pixels: &[u8]) {
        self.world_moving(layer, edge, pixels);
    }
    fn mesh(&mut self, at: [i32; 3], mesh: Mesh<'_>) {
        self.world_mesh(at, mesh);
    }
    fn forget(&mut self, columns: Option<&[(i32, i32)]>) {
        self.world_forget(columns);
    }
    fn grid(&mut self, corner: [i32; 2]) {
        self.world_grid(corner);
    }
    fn cells(&mut self, at: [i32; 3], blocks: Result<(&[u32; 4096], &[u8; 4096]), u8>) {
        self.world_cells(at, blocks);
    }
    fn eye(&mut self, eye: Eye) {
        self.eye = eye;
    }
    fn world(&mut self, lent: Lent<'_>, scene: Scene<'_>, answer: &mut Answer) {
        self.checked(answer, |k, answer| k.world_draw(lent, &scene, answer));
    }
}

/// A place the player marked, as "x y z name".
fn mark(line: &str) -> Option<([f64; 3], String)> {
    let mut parts = line.splitn(4, ' ');
    let mut whole = || parts.next()?.parse::<i32>().ok().map(f64::from);
    let at = [whole()? + 0.5, whole()?, whole()? + 0.5];
    Some((at, parts.next()?.into()))
}

#[cfg(test)]
mod tests {
    #[test]
    fn marked_places_have_a_middle_and_a_name() {
        let home = ([-2.5, 64., 8.5], "My home".to_string());
        assert_eq!(super::mark("-3 64 8 My home"), Some(home));
        assert_eq!(super::mark("-3 64 8"), None);
    }
    use super::*;
    use kestrel_seam::live::SETTINGS;

    #[test]
    fn the_game_is_as_long_as_the_library_reads() {
        let mut whole = 0;
        Game::EMPTY.put(&mut |b| whole += b.len());
        let mut out = Out::default();
        put_game(&mut out, &Game::EMPTY, &Counted::default(), &[]);
        let g = Game::EMPTY;
        let mut own = SETTINGS * 5;
        g.frames.put(&mut |b| own += b.len());
        g.card.put(&mut |b| own += b.len());
        g.places.put(&mut |b| own += b.len());
        g.news.put(&mut |b| own += b.len());
        g.pressed.put(&mut |b| own += b.len());
        g.sky.put(&mut |b| own += b.len());
        let mut names = 0;
        [Named::EMPTY; 16].put(&mut |b| names += b.len());
        // Five counters and the wheel, which `whole` has already.
        assert_eq!(out.0.len(), whole - own + 5 * 4 + names);
    }
}
