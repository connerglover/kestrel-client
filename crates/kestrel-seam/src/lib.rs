//! What Horizon and Sparrow know of each other. Horizon describes the game here and asks what
//! to leave out. Sparrow answers from its own crate, so a change there builds in no time.
use std::cell::{Cell, RefCell};

pub use kestrel_sdk::live;
/// What the plugins for SkyBlock see and show. They run where Sparrow is.
pub use kestrel_sky as sky;

/// The game's commands and picture, while Sparrow draws.
pub struct Lent<'a> {
    pub device: &'a wgpu::Device,
    pub queue: &'a wgpu::Queue,
    pub encoder: &'a mut wgpu::CommandEncoder,
    /// What has to be sent before the encoder.
    pub before: &'a mut Vec<wgpu::CommandBuffer>,
    pub picture: &'a wgpu::Texture,
}

/// The pictures of all blocks, one below the other, and what each kind of block is.
pub struct Sheet<'a> {
    /// How many pixels a picture is wide and high.
    pub edge: u32,
    /// Red, green, blue and alpha.
    pub pixels: &'a [u8],
    /// The name of each picture, which is empty if it has none.
    pub names: Vec<String>,
    /// By the number that the game gives a block in one of its states.
    pub kinds: Vec<Kind>,
}
#[derive(Clone, Debug, Default)]
pub struct Kind {
    pub name: String,
    /// Nothing can be seen through it.
    pub solid: bool,
    /// How brightly it glows, up to 15.
    pub light: u8,
    /// As on a map: red, green and blue.
    pub color: [u8; 3],
}
/// The blocks of a section as the renderer gets them, 24 bytes for every corner.
pub struct Mesh<'a> {
    pub solid: &'a [u8],
    /// Water, ice and the like.
    pub clear: &'a [u8],
    /// Which of its sides can be seen from each other through it.
    pub sides: u64,
}
/// How the player sees the world in this frame. Heights count from the world's floor.
#[derive(Clone, Debug, Default)]
pub struct Eye {
    pub at: [f64; 3],
    /// The height of the world's floor.
    pub floor: i32,
    /// How far the sun has turned since noon, where 1 is a whole day.
    pub sun: f32,
    /// What the eye is in: 1 for water, 2 for lava and 3 for a solid block.
    pub fluid: i32,
    pub rain: f32,
    pub storm: f32,
    /// -1 in the Nether and 1 in the End.
    pub place: i32,
    /// How far a blinded player sees, or 0.
    pub blind: f32,
    pub night_sight: f32,
    /// Blocks being broken, and how far that is from 0 to 9.
    pub cracks: Vec<([i32; 3], i32)>,
    /// The nearest first.
    pub lights: Vec<Shine>,
    /// Where lightning struck and how many seconds ago.
    pub bolts: Vec<([f64; 3], f32)>,
}
/// Something that lights up what is around it.
#[derive(Clone, Copy, Debug)]
pub struct Shine {
    pub at: [f64; 3],
    /// Where eyes look, or nothing for light that goes everywhere.
    pub toward: [f32; 3],
    pub reach: f32,
    pub color: [f32; 3],
    /// An item, which the player can switch off.
    pub item: bool,
}
/// The game's creatures and things, to draw them once more as the sun sees them. A corner
/// begins with its place seen from the eye and where it is on the picture, and has its color
/// from byte 24 on.
pub struct Casters<'a> {
    /// The eye's place in the world.
    pub eye: [f64; 3],
    pub pictures: &'a wgpu::TextureView,
    pub stride: u64,
    pub moving: &'a wgpu::Buffer,
    pub corners: &'a wgpu::Buffer,
    /// The first corner and how many squares, for what shows and for what only has a shadow.
    pub runs: [(u32, u32); 2],
    /// Chests and the like, each with its origin, which stay on the card.
    pub still: Vec<(&'a wgpu::Buffer, &'a wgpu::Buffer, u32)>,
    pub still_corners: &'a wgpu::Buffer,
}
/// What the game drew of a world that Sparrow draws.
pub struct Scene<'a> {
    pub casters: Casters<'a>,
    /// Color and depth of mobs, particles and so on. Near is 1 and nothing is 0.
    pub things: [&'a wgpu::TextureView; 2],
    pub hand: [&'a wgpu::TextureView; 2],
    /// How much the lens magnifies width and height.
    pub lens: [f32; 2],
    /// From the eye's place to the way it looks, column by column.
    pub view: [f32; 16],
    /// The two numbers of the lens that depth comes from.
    pub depth: [f32; 2],
    pub hand_lens: [f32; 2],
    pub hand_depth: [f32; 2],
}

/// Which of Sparrow's menus is open. The numbers are Sparrow's own.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Menu {
    #[default]
    None = 0,
    Home = 1,
    Paused = 2,
    Dead = 3,
    /// One of the game's screens that Sparrow only draws.
    View = 4,
    Quick = 5,
}

/// What Sparrow counts for the player's own stats. Plugins never see it.
#[derive(Clone, Copy, Debug, Default)]
pub struct Counted {
    pub won: i32,
    pub swings: i32,
    pub landed: i32,
    pub reach: f32,
    pub mined: i32,
}

/// The chat's options.
#[derive(Clone, Copy, Debug, Default)]
pub struct Chat {
    pub width: f32,
    pub closed: f32,
    pub open: f32,
    pub scale: f32,
    pub opacity: f32,
    pub hidden: bool,
}

/// Letters of one kind.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Run {
    pub text: String,
    pub color: Option<u32>,
    pub bold: bool,
    pub struck: bool,
    pub under: bool,
    pub slanted: bool,
}
/// Text and how wide the game's own letters make it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Words {
    pub runs: Vec<Run>,
    pub wide: f32,
}

/// Some of an item. `name` is the game's own, such as minecraft:stone.
#[derive(Clone, Debug, Default)]
pub struct Stack {
    pub name: String,
    pub title: String,
    pub color: u32,
    pub count: i32,
    pub damage: i32,
    /// How much damage it takes in all, and 0 for what doesn't wear out.
    pub whole: i32,
}
#[derive(Clone, Debug, Default)]
pub struct Effect {
    /// Without a namespace.
    pub name: String,
    pub title: String,
    /// 1 is the weakest.
    pub level: i32,
    /// Below 0 it never ends.
    pub ticks: i32,
}
/// What the player has. Empty places have no name.
#[derive(Clone, Debug, Default)]
pub struct Stuff {
    pub hand: Stack,
    /// From the helmet down.
    pub armor: [Stack; 4],
    pub other: Stack,
    pub slots: Vec<Stack>,
    pub effects: Vec<Effect>,
    /// The block under the crosshair.
    pub block: Stack,
    /// Items that have to wait: which, how many seconds are left and how many it were.
    pub waits: Vec<(String, [f32; 2])>,
}

/// What the HUD shows beyond `live`.
#[derive(Clone, Debug, Default)]
pub struct Hud {
    /// Counts 20 times a second and stops with the game.
    pub tick: i32,
    pub spectator: bool,
    /// Health and hunger show, as they don't in creative mode.
    pub bars: bool,
    pub hurt: bool,
    pub hardcore: bool,
    /// The eyes are under water.
    pub under: bool,
    /// How much health the ridden animal has, and at most.
    pub mount: Option<[f32; 2]>,
    /// How far a horse's jump is charged.
    pub jump: Option<f32>,
    pub level_wide: f32,
    /// How much of it is left, up to 1.
    pub item_name: Option<(Words, f32)>,
    /// What the item can do, line by line, if a plugin wants that below its name.
    pub item_lines: Vec<Words>,
    /// What the world or server counted and a plugin shows: names and values.
    pub pinned: Vec<[String; 2]>,
    pub action: Option<(Words, f32)>,
    pub title: Option<(Words, Words, f32)>,
    pub bosses: Vec<(Words, f32)>,
    pub board: Option<(Words, Vec<(Words, Words)>)>,
    pub debug: bool,
    /// How dark it is while falling asleep.
    pub sleep: f32,
    /// The server has said nothing for this many seconds, or answers again after that.
    pub weak: Option<(String, u64, bool)>,
    /// The menu of a spectator: the chosen place, how much of it shows, what it says and which
    /// places can be used.
    pub watch: Option<(i32, f32, Words, [bool; 9])>,
    /// How much hunger and saturation the food in the hand gives back.
    pub meal: Option<(i32, f32)>,
    /// How long the last frames took in milliseconds, while F3 shows that.
    pub frames: Vec<f32>,
}

#[derive(Clone, Debug, Default)]
pub struct World {
    pub folder: String,
    pub name: String,
    /// 0 survival, 1 creative, 2 adventure, 3 spectator.
    pub mode: i32,
    pub hardcore: bool,
    pub cheats: bool,
    /// Milliseconds since 1970.
    pub played: i64,
    pub version: String,
    pub broken: bool,
}
#[derive(Clone, Debug, Default)]
pub struct Server {
    pub name: String,
    pub address: String,
    /// Whether its resource pack is used, or None to ask each time.
    pub packs: Option<bool>,
    /// None before it answered, and then its answer.
    pub state: Option<Option<Answered>>,
}
#[derive(Clone, Debug, Default)]
pub struct Answered {
    pub lines: Vec<Words>,
    pub players: Option<[i64; 2]>,
    pub ping: i32,
    /// Its picture, as a PNG file.
    pub icon: Option<Vec<u8>>,
}
/// One of the game's own controls. Keys are named as in its options, such as key.keyboard.w.
#[derive(Clone, Debug, Default)]
pub struct Key {
    pub id: String,
    pub label: String,
    pub group: String,
    pub key: String,
    pub usual: String,
}
/// The open world, for the pause menu.
#[derive(Clone, Debug, Default)]
pub struct Here {
    pub name: String,
    /// Empty in the player's own world.
    pub address: String,
    pub mode: i32,
    pub hardcore: bool,
    pub difficulty: i32,
    pub seed: Option<i64>,
    pub cheats: bool,
    /// The difficulty can't change any more.
    pub locked: bool,
    /// Where others on the network can join, if the world is open to them.
    pub port: Option<u16>,
    /// The game rules by name, as the game writes them.
    pub rules: Vec<(String, String)>,
    /// What happens with the server's resource pack, see `Server`.
    pub packs: Option<bool>,
    pub players: i32,
    pub ping: i32,
    pub death: Option<Words>,
    /// The block that the player is in.
    pub at: [i32; 3],
    /// Whether things stay with someone who died, or wait where that was. None if it isn't known.
    pub keeps: Option<bool>,
    pub score: i32,
}

/// Someone in the list of players.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Listed {
    pub id: u128,
    pub name: Words,
    pub ping: i32,
    /// They only watch.
    pub away: bool,
    pub own: bool,
    /// Sparrow's icon goes before the name.
    pub icon: bool,
    pub score: Words,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Players {
    pub all: Vec<Listed>,
    /// Their points show as hearts.
    pub hearts: Option<bool>,
    /// They have real skins.
    pub heads: bool,
    pub above: Vec<Vec<Run>>,
    pub below: Vec<Vec<Run>>,
}
/// A message in the chat.
#[derive(Clone, Debug, Default)]
pub struct Said {
    pub runs: Vec<Run>,
    /// Who wrote it, or empty.
    pub by: String,
    pub face: Option<u128>,
    /// Commands that a click on it runs.
    pub commands: Vec<String>,
}
/// Where the player is.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Place {
    /// The world's folder, or empty on a server.
    pub world: String,
    pub address: String,
    pub name: String,
}

/// What Hypixel writes around the picture. All of it is empty anywhere else.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sky {
    /// Over the lines beside the picture.
    pub title: String,
    pub board: Vec<String>,
    /// The list of players and what is below it.
    pub tab: Vec<String>,
    pub below: Vec<String>,
    /// Above the hotbar.
    pub action: String,
    /// What the player carries, from the hotbar on: its kind, its name and how many. Not in SkyBlock,
    /// where that goes to the plugins as it is.
    pub bag: Vec<(String, String, u32)>,
}
/// What menus list. It comes when a menu opens and after a change.
#[derive(Clone, Debug)]
pub enum News {
    /// The options as the game writes them to its file, with the keys.
    Options(String),
    Keys(Vec<Key>),
    /// Each by its code and its own name.
    Languages(Vec<[String; 2]>),
    Worlds(Vec<World>),
    Servers(Vec<Server>),
    Here(Option<Here>),
    /// A world or server is opening, or nothing is any more.
    Loading(String),
    /// Something went wrong or worked, for the player.
    Say(String),
    /// While the list of players shows, and nothing once it closed.
    Players(Option<Players>),
    /// The player joined, or left.
    Place(Option<Place>),
    /// Hypixel SkyBlock's words around the picture, as often as they change.
    Sky(Sky),
    /// A server put the player into another world.
    Arrived,
    /// One of the game's own screens that Sparrow draws, as JSON the way its look reads it.
    /// Effects have their name as `id`.
    View(String),
    /// What the thing below the pointer is, line by line.
    Tip(Vec<Vec<Run>>),
    /// The player wants to keep the last seconds. Whether something is being recorded.
    Clip(bool),
    /// There is another replay in the folder.
    Taped,
}
/// Whoever plays.
#[derive(Clone, Default)]
pub struct Me {
    pub name: String,
    /// Without dashes. Empty without an account, as the session is then.
    pub id: String,
    pub session: String,
}
impl std::fmt::Debug for Me {
    // The session never belongs in a log.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.name)
    }
}
/// What the player in the main menu has on. Both files are PNGs.
#[derive(Clone)]
pub struct Skin {
    pub file: Vec<u8>,
    pub slim: bool,
    pub cape: Option<Vec<u8>>,
}
impl std::fmt::Debug for Skin {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "a skin of {} bytes", self.file.len())
    }
}
/// What the player asks for in a menu.
#[derive(Clone, Debug)]
pub enum Ask {
    /// All of `News` again.
    News,
    /// A line of the options file.
    Option(String, String),
    Copy(String),
    Paste,
    Play(String),
    Create(Box<Create>),
    Join {
        name: String,
        address: String,
    },
    /// The whole list of servers.
    Servers(Vec<Server>),
    /// Whether the resource pack of the open server is used from now on, or None to ask.
    Packs(Option<bool>),
    /// Copy a picture: how wide and high, and its pixels with red, green, blue and alpha.
    Picture([usize; 2], Vec<u8>),
    /// Ask the servers how they are.
    Check,
    /// One of the game's own screens by name.
    Screen(&'static str),
    /// Change to another profile, in the words of Sparrow's menu. The options file changes in
    /// between.
    Profile(String),
    /// The difficulty of the open world by the game's name for it.
    Level(String),
    /// A game rule of the open world and its new value.
    Rule(&'static str, &'static str),
    /// Let people on the same network join the open world.
    Open,
    /// Something in one of the game's own screens: what it is, and two words about it.
    View([String; 3]),
    /// Something about the place behind the main menu, in the words of Sparrow's menu.
    Home(Vec<String>),
    /// Another skin for the player there, and whether they turn around for it.
    Skin(std::sync::Arc<Skin>, bool),
    /// Somebody else plays from now on.
    Become(Me),
}
#[derive(Clone, Debug, Default)]
pub struct Create {
    pub folder: String,
    pub name: String,
    pub seed: Option<i64>,
    pub creative: bool,
    pub hardcore: bool,
    /// 0 peaceful to 3 hard.
    pub difficulty: usize,
    /// normal, flat, large_biomes or amplified.
    pub kind: String,
    pub structures: bool,
    pub chest: bool,
    pub cheats: bool,
    /// The layers of a flat world.
    pub flat: Option<Flat>,
    /// Game rules that aren't as usual, by the names of today.
    pub rules: Vec<(&'static str, &'static str)>,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Flat {
    /// The lowest first: how many, and of which block.
    pub layers: Vec<(i32, String)>,
    pub biome: String,
    /// The game's sets of structures.
    pub places: Vec<String>,
    /// Trees, flowers, ores and what else the biome has.
    pub grown: bool,
    pub lakes: bool,
}

/// What lies over the game's picture and below Sparrow's menu while the player goes somewhere.
#[derive(Clone, Copy, Debug, Default)]
pub struct Veil {
    /// Remember the world as it is in this frame.
    pub keep: bool,
    /// How much of the remembered picture shows.
    pub held: f32,
    /// How far the portal is closed, and how long it has turned.
    pub level: f32,
    pub clock: f32,
    /// How much shows of the logo that the game starts with.
    pub logo: f32,
}

/// Where the land around a player is kept for the main menu, below the game's folder. An id is
/// such as `world:FOLDER` or `server:ADDRESS`.
pub fn place_file(id: &str) -> String {
    let plain = |c: char| if c.is_alphanumeric() || " ._-".contains(c) { c } else { '_' };
    let name: String = id.chars().map(plain).collect();
    format!("kestrel places/{name}.mcpr")
}

/// The game as it is in this frame.
#[derive(Default)]
pub struct Now {
    pub veil: Veil,
    /// The window, in its own pixels.
    pub size: [u32; 2],
    /// The desktop's scale.
    pub dpi: f32,
    /// How many pixels one of the game's own is wide.
    pub gui: f32,
    /// The HUD shows.
    pub seen: bool,
    pub menu: Menu,
    pub player: String,
    pub mode: String,
    pub chat: Chat,
    /// A world is open. What Sparrow knows itself stays empty.
    pub live: Option<Box<live::Game>>,
    pub stuff: Stuff,
    /// None unless it may have changed.
    pub hud: Option<Hud>,
    pub counted: Counted,
    /// The plugins' keys that are down.
    pub held: Vec<i32>,
}

/// What the player does in one of Sparrow's menus. Places are in the window's pixels.
#[derive(Clone, Debug)]
pub enum Input {
    Pointer {
        at: [f32; 2],
        alt: bool,
    },
    /// 0 is the left button.
    Button {
        which: i32,
        down: bool,
        shift: bool,
        ctrl: bool,
    },
    Wheel {
        notches: f32,
        shift: bool,
        ctrl: bool,
    },
    /// A key by the number that LWJGL gave it, with the letter it writes.
    Key {
        code: i32,
        shift: bool,
        ctrl: bool,
        repeat: bool,
        letter: Option<char>,
    },
    Text(String),
}

/// What the game says to controllers.
#[derive(Clone, Debug, Default)]
pub struct Sticks {
    /// The player draws a bow.
    pub aiming: bool,
    pub menu: bool,
    /// The controller was used last, and not the mouse or the keyboard.
    pub using: bool,
    /// Its cross chose the control, and not the pointer.
    pub crossed: bool,
    /// What can be felt, by its number in Sparrow, with how strong it is.
    pub felt: Vec<(i32, f32)>,
    /// What the buttons do right now.
    pub hints: Vec<(i32, String)>,
    /// The buttons and sticks of a test, instead of a real controller.
    pub pretend: Option<(u32, [[f32; 2]; 2])>,
}
/// What the player does with one.
#[derive(Clone, Debug, Default)]
pub struct Pushed {
    /// It types on the keyboard on the screen.
    pub types: bool,
    /// The pointer goes to the slot where it stops.
    pub snaps: bool,
    pub buttons: u32,
    pub actions: u32,
    pub pointer: [f32; 2],
    /// Degrees each second, right and up, and degrees all at once.
    pub turn: [f32; 2],
    pub by: [f32; 2],
    /// Keys of the game by their ids.
    pub keys: Vec<String>,
}

/// Something that only the game can draw, such as an item.
#[derive(Clone, Debug, PartialEq)]
pub enum What {
    /// How much of it is left.
    Item(String, f32),
    /// With a count beside it.
    Items(String, i32),
    Effect(String),
    /// What lies in a place of the hotbar.
    Place(usize),
    /// A player's head.
    Head(u128),
    /// What lies in a slot of the open screen.
    Slot(usize),
    /// One of the pictures that the open screen numbers itself.
    Icon(usize),
    /// The player, or in a wardrobe from 10 on the player in the set of that column.
    Figure(usize),
    /// Nothing to draw, but a click here isn't beside the open screen.
    Window,
    /// Nothing to draw either: the message below the pointer, and which of its runs.
    Line(u32, usize),
    /// What a SkyBlock plugin draws itself, by its place in `sky::DRAWN`.
    Sky(usize),
    /// Nothing to draw, but a click here is one on that slot.
    Press(usize),
}
#[derive(Clone, Debug, PartialEq)]
pub struct Drawn {
    pub what: What,
    /// Left, top, width and height in the window's pixels.
    pub at: [f32; 4],
    pub clip: [f32; 4],
    pub turn: f32,
}

/// What Sparrow wants, as of its last frame.
#[derive(Default)]
pub struct Answer {
    /// Sparrow draws all parts of the HUD, so the game leaves them out.
    pub all: bool,
    /// It also draws what lies over the whole window.
    pub covers: bool,
    /// It lists the players.
    pub lists: bool,
    /// The key of a plugin's own screen went down.
    pub opens: bool,
    /// How and where the parts are that the game draws itself, see `Own::NAMES`.
    pub places: Vec<(i32, [f32; 3])>,
    /// Keys to look at for plugins.
    pub watched: Vec<i32>,
    /// What plugins change in the game, by name.
    pub changes: Vec<(String, f32)>,
    /// The game sets this while its window isn't in use.
    pub away: bool,
    /// A message to send.
    pub say: String,
    pub on_hud: Vec<Drawn>,
    pub on_menu: Vec<Drawn>,
    pub asks: Vec<Ask>,
    pub resume: bool,
    pub quit: bool,
    pub respawn: bool,
    /// Sparrow's renderer draws the world, or at least its blocks.
    pub world: bool,
    pub flat: bool,
    /// Sparrow draws the game's own screens too.
    pub views: bool,
    /// Sparrow failed, so the game's own menus are back.
    pub broken: bool,
    /// Nothing of the HUD shows behind the menu.
    pub clear: bool,
    pub typing: bool,
    pub editing: bool,
    /// Files of the resource pack that Sparrow needs, below assets/minecraft.
    pub art: Vec<String>,
    /// The crosshair that the player drew, as Sparrow's `sketch.rs` writes it.
    pub cross: String,
    /// Places the player marked, and their names.
    pub marks: Vec<([f64; 3], String)>,
    /// What just happened that a replay notes, line by line.
    pub moments: String,
}
impl Answer {
    pub fn change(&self, name: &str) -> Option<f32> {
        self.changes.iter().find(|c| c.0 == name).map(|c| c.1)
    }
}

/// What somebody wears in Online Play, by Sparrow's own names. An empty one is nothing.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Wears {
    pub id: u128,
    pub cape: String,
    pub hat: String,
    pub wings: String,
    pub shoulder: String,
    pub companion: String,
    /// They are on Sparrow right now, and others may know.
    pub icon: bool,
    /// The emote they do, and for how many seconds already.
    pub emote: Option<(String, f32)>,
}
#[derive(Clone, Debug, Default)]
pub struct Online {
    /// This build knows a server.
    pub there: bool,
    /// The player is signed in there.
    pub on: bool,
    /// Mojang should be told that the player joins a server of this name.
    pub join: Option<String>,
    pub mine: Option<Wears>,
    /// Of the players around, those who wear or do something.
    pub all: Vec<Wears>,
}

pub trait Sparrow {
    fn now(&mut self, now: Now);
    /// Below the game's own HUD.
    fn under(&mut self, lent: Lent<'_>, answer: &mut Answer);
    /// Above it.
    fn over(&mut self, lent: Lent<'_>, answer: &mut Answer);
    /// Above the pictures that the game draws into a menu.
    fn above(&mut self, lent: Lent<'_>, answer: &mut Answer);
    fn input(&mut self, input: Input);
    /// With every frame. Nothing while there is no controller.
    fn sticks(&mut self, sticks: &Sticks) -> Option<Pushed>;
    fn news(&mut self, news: News);
    /// A message came. True if the player doesn't want to see it.
    fn said(&mut self, said: Said) -> bool;
    /// Who plays, and the file of the skin that the game gives them. It may be the same one again.
    fn me(&mut self, me: Me, usual: String);
    /// See [`Ask::Profile`]. True if the options may be other ones now.
    fn profile(&mut self, ask: &str) -> bool;
    /// A file that `Answer::art` asked for, and nothing if there is none of that name.
    fn art(&mut self, name: &str, file: Option<Vec<u8>>);
    /// The resource pack changed, so all of its files may have.
    fn fresh(&mut self);

    fn sheet(&mut self, sheet: Sheet<'_>);
    /// A new picture for a block that moves.
    fn moving(&mut self, layer: usize, edge: u32, pixels: &[u8]);
    /// The section in this place looks like this from now on.
    fn mesh(&mut self, at: [i32; 3], mesh: Mesh<'_>);
    /// These columns of sections are gone, or all of them.
    fn forget(&mut self, columns: Option<&[(i32, i32)]>);
    /// The section where the blocks begin that light can be traced through.
    fn grid(&mut self, corner: [i32; 2]);
    /// Every block of a section, along x, then z, then y. Light has the sky's in its upper half.
    /// An empty one has only the sky's light.
    fn cells(&mut self, at: [i32; 3], blocks: Result<(&[u32; 4096], &[u8; 4096]), u8>);
    fn eye(&mut self, eye: Eye);
    /// The plugins for SkyBlock, once Sparrow runs.
    fn sky(&mut self) -> Option<&mut sky::Sky>;
    /// Many times a second: the name of whoever is signed in to Minecraft, the players around
    /// and the address of the server, or nothing in a world of their own.
    fn online(&mut self, name: Option<&str>, near: &[u128], address: &str) -> Online;
    /// Whether Mojang took what `Online::join` said.
    fn joined(&mut self, well: bool);
    /// One of Sparrow's pages, over the running game.
    fn open(&mut self, page: &str);
    fn world(&mut self, lent: Lent<'_>, scene: Scene<'_>, answer: &mut Answer);
}

thread_local! {
    static KESTREL: RefCell<Option<Box<dyn Sparrow>>> = const { RefCell::new(None) };
    static ANSWER: RefCell<Answer> = RefCell::new(Answer::default());
    static WORLD: Cell<bool> = const { Cell::new(false) };
}

/// Before the game starts, on the thread it draws with.
pub fn install(kestrel: Box<dyn Sparrow>) {
    KESTREL.set(Some(kestrel));
}
/// After the last picture, while every thread still runs. Left to the end of the program, the
/// graphics driver waits forever for threads that Windows has ended by then.
pub fn close() {
    drop(KESTREL.take());
}
/// Nothing happens without Sparrow, such as in tests.
pub fn with<T>(work: impl FnOnce(&mut dyn Sparrow) -> T) -> Option<T> {
    KESTREL.with_borrow_mut(|k| k.as_mut().map(|k| work(&mut **k)))
}
pub fn on() -> bool {
    KESTREL.with_borrow(Option::is_some)
}
pub fn answer<T>(work: impl FnOnce(&mut Answer) -> T) -> T {
    ANSWER.with_borrow_mut(work)
}
/// Whether Sparrow draws the world. The game follows [`Answer::world`] with this, since all
/// sections have to be made again then.
pub fn world() -> bool {
    WORLD.get()
}
pub fn set_world(on: bool) {
    WORLD.set(on);
}
pub fn draw_world(lent: Lent<'_>, scene: Scene<'_>) {
    with(|k| answer(|a| k.world(lent, scene, a)));
}
/// What each change is about, by how the names of its sounds begin.
const LOUD: &[(&str, &[&str])] = &[
    ("loud_explosions", &["entity.generic.explode"]),
    (
        "loud_fuses",
        &["entity.tnt.primed", "entity.creeper.primed"],
    ),
    ("loud_rain", &["weather.rain"]),
    ("loud_thunder", &["entity.lightning_bolt."]),
    ("loud_hurt", &["entity.player.hurt"]),
    ("loud_bows", &["entity.arrow.", "item.crossbow."]),
    (
        "loud_orbs",
        &["entity.experience_orb.", "entity.player.levelup"],
    ),
    ("loud_anvils", &["block.anvil."]),
    (
        "loud_portals",
        &["block.portal.", "entity.enderman.teleport"],
    ),
    ("loud_endermen", &["entity.enderman."]),
    ("loud_notes", &["block.note_block."]),
    ("loud_fireworks", &["entity.firework_rocket."]),
    ("loud_pistons", &["block.piston."]),
    ("loud_carts", &["entity.minecart."]),
    ("loud_doors", &["block.chest."]),
];
/// How loud a sound gets that the game wants to be this loud.
pub fn loud(name: &str, usual: f32) -> f32 {
    let name = name.trim_start_matches("minecraft:");
    match name {
        "entity.lightning_bolt.thunder" => shared::THUNDER.set(1),
        "entity.item.break" => shared::SNAP.set(1),
        _ => {}
    }
    let own = LOUD
        .iter()
        .find(|l| l.1.iter().any(|s| name.starts_with(s)))
        .map(|l| l.0);
    let own = own.or_else(|| match () {
        () if name.ends_with(".step") => Some("loud_steps"),
        () if name.contains("door.") || name.contains("fence_gate.") => Some("loud_doors"),
        () => None,
    });
    let by = own.and_then(|own| answer(|a| a.change(own)));
    by.map_or(usual, |by| (usual * by).min(1.))
}
/// How loud all of the game is right now, and its music next to that.
pub fn loudness() -> [f32; 2] {
    answer(|a| {
        let all = a.change("away_volume").filter(|_| a.away).unwrap_or(1.);
        let quiet = a.change("quiet").is_some_and(|n| n > 0.);
        [all, if quiet { 0. } else { 1. }]
    })
}
/// When Sparrow draws in a frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Turn {
    Under,
    Over,
    Above,
}
/// For the renderer.
pub fn draw(lent: Lent<'_>, turn: Turn) {
    with(|k| {
        answer(|a| match turn {
            Turn::Under => k.under(lent, a),
            Turn::Over => k.over(lent, a),
            Turn::Above => k.above(lent, a),
        });
    });
}

/// Changes that several threads draw with. The game sets them before every frame.
pub mod shared {
    use std::sync::atomic::{AtomicU32, Ordering::Relaxed};

    pub struct Number(AtomicU32);
    impl Number {
        const fn new(n: u32) -> Self {
            Self(AtomicU32::new(n))
        }
        pub fn get(&self) -> u32 {
            self.0.load(Relaxed)
        }
        pub fn set(&self, n: u32) {
            self.0.store(n, Relaxed);
        }
        pub fn num(&self) -> f32 {
            f32::from_bits(self.get())
        }
        pub fn put(&self, n: f32) {
            self.set(n.to_bits());
        }
    }
    /// How large creatures are.
    pub static CREATURES: Number = Number::new(1f32.to_bits());
    /// How much capes wave. The game's own don't.
    pub static CAPES: Number = Number::new(0);
    /// The color of players that were hit, as the shader gets it. 0 is that of all others.
    pub static HURT_PLAYERS: Number = Number::new(0);
    /// 1 while a picture of the frame is taken, which keeps its true colors.
    pub static SHOT: Number = Number::new(0);
    /// 1 while a video of a replay is saved. It gets the picture without what lies over it.
    pub static FILM: Number = Number::new(0);
    /// 1 once these sounds play, until controllers shook for them.
    pub static THUNDER: Number = Number::new(0);
    pub static SNAP: Number = Number::new(0);
    /// How long the graphics card took for a whole frame, in milliseconds.
    pub static CARD: Number = Number::new(0);
    /// 1 while Sparrow's renderer has creatures cast shadows.
    pub static CASTS: Number = Number::new(0);
    /// 1 while it draws lightning too.
    pub static BOLTS: Number = Number::new(0);
    /// The creature that the player rides, and how much of it shows.
    pub static MOUNT: Number = Number::new(u32::MAX);
    pub static FAINT: Number = Number::new(1f32.to_bits());
}
