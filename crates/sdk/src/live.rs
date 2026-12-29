//! What a plugin sees of the game, and how it answers. Kestrel fills in only
//! the groups that the plugin's description asks for. The rest stays zero.
//! New fields go at the end of the last group, so older plugins keep working.
use core::fmt::{self, Write};

/// Values that travel as little-endian bytes in the order they are declared.
pub trait Wire: Copy {
    const EMPTY: Self;
    fn put(&self, to: &mut dyn FnMut(&[u8]));
    fn take(from: &mut &[u8]) -> Self;
}
macro_rules! number {
    ($($ty:ty),+) => { $(impl Wire for $ty {
        const EMPTY: Self = 0 as $ty;
        fn put(&self, to: &mut dyn FnMut(&[u8])) {
            to(&self.to_le_bytes());
        }
        fn take(from: &mut &[u8]) -> Self {
            let Some((first, rest)) = from.split_first_chunk() else {
                *from = &[];
                return Self::EMPTY;
            };
            *from = rest;
            Self::from_le_bytes(*first)
        }
    })+ };
}
number!(u8, i32, f32, f64);

impl<T: Wire, const N: usize> Wire for [T; N] {
    const EMPTY: Self = [T::EMPTY; N];
    fn put(&self, to: &mut dyn FnMut(&[u8])) {
        self.iter().for_each(|v| v.put(to));
    }
    fn take(from: &mut &[u8]) -> Self {
        let mut all = Self::EMPTY;
        all.iter_mut().for_each(|v| *v = T::take(from));
        all
    }
}

/// Short text with a fixed amount of room.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Text<const N: usize>([u8; N]);
impl<const N: usize> Text<N> {
    /// Text that is too long ends early, between two characters.
    pub fn new(text: &str) -> Self {
        let mut bytes = [0; N];
        let mut end = text.len().min(N);
        while !text.is_char_boundary(end) {
            end -= 1;
        }
        bytes[..end].copy_from_slice(&text.as_bytes()[..end]);
        Self(bytes)
    }
    pub fn str(&self) -> &str {
        let end = self.0.iter().position(|b| *b == 0).unwrap_or(N);
        core::str::from_utf8(&self.0[..end]).unwrap_or("")
    }
}
impl<const N: usize> Wire for Text<N> {
    const EMPTY: Self = Self([0; N]);
    fn put(&self, to: &mut dyn FnMut(&[u8])) {
        to(&self.0);
    }
    // Every plugin does this in every update, so not byte by byte.
    fn take(from: &mut &[u8]) -> Self {
        let mut bytes = [0; N];
        let (first, rest) = from.split_at(from.len().min(N));
        bytes[..first.len()].copy_from_slice(first);
        *from = rest;
        Self(bytes)
    }
}

macro_rules! groups {
    ($($(#[$about:meta])* $name:ident { $($(#[$note:meta])* $field:ident: $ty:ty,)+ })+) => { $(
        $(#[$about])*
        #[derive(Clone, Copy, Debug, PartialEq)]
        pub struct $name { $($(#[$note])* pub $field: $ty,)+ }
        impl Wire for $name {
            const EMPTY: Self = Self { $($field: <$ty as Wire>::EMPTY,)+ };
            fn put(&self, to: &mut dyn FnMut(&[u8])) {
                $(self.$field.put(to);)+
            }
            fn take(from: &mut &[u8]) -> Self {
                Self { $($field: Wire::take(from),)+ }
            }
        }
        impl Default for $name {
            fn default() -> Self {
                Self::EMPTY
            }
        }
    )+ };
}

/// The most settings one plugin can have.
pub const SETTINGS: usize = 24;
/// How many frames a plugin can look back.
pub const FRAMES: usize = 120;

groups! {
    /// Always there.
    Always {
        /// Milliseconds since the game started.
        now: i32,
        fps: i32,
        year: i32, month: i32, day: i32,
        /// 0 is Sunday.
        weekday: i32,
        hour: i32, minute: i32, second: i32,
        /// In megabytes.
        memory: i32, memory_most: i32,
    }
    /// `keys`: what the game's own controls are doing, and never which keys they are.
    Keys {
        forward: u8, left: u8, back: u8, right: u8,
        jump: u8, sneak: u8, sprint: u8, attack: u8, use_item: u8,
        /// Clicks since the game started.
        attacks: i32, uses: i32,
    }
    /// `player`
    Player {
        x: f64, y: f64, z: f64,
        /// In degrees. 0 is south and 90 is west.
        yaw: f32, pitch: f32,
        health: f32, health_most: f32, absorption: f32,
        hunger: i32, saturation: f32, air: i32, armor: i32,
        level: i32, progress: f32,
        ground: u8, sprinting: u8, sneaking: u8, flying: u8, riding: u8, water: u8,
        /// 0 is the Overworld, -1 the Nether and 1 the End.
        dimension: i32,
    }
    /// A stack of items. `id` is 0 when there is none.
    Item {
        id: i32, kind: i32, count: i32,
        /// Uses it has left, and has when new. Both are 0 for things that don't wear out.
        left: i32, whole: i32,
        name: Text<40>,
    }
    Slot { id: i32, kind: i32, count: i32, }
    Effect {
        id: i32,
        /// 1 is the weakest.
        level: i32,
        seconds: i32,
        name: Text<28>,
    }
    /// `items`
    Items {
        hand: Item,
        /// Helmet, chestplate, leggings and boots.
        armor: [Item; 4],
        slots: [Slot; 36],
        chosen: i32,
        effects: [Effect; 16],
    }
    /// `world`
    World {
        /// Ticks since the world began, and the time of day from 0 to 24000.
        age: i32, time: i32,
        raining: u8,
        light: i32,
        entities: i32,
        chunks: i32,
        biome: Text<32>,
        pack: Text<48>,
    }
    /// `server`
    Server {
        /// 0 in a world on this computer.
        on: u8,
        ping: i32,
        players: i32,
        address: Text<64>,
    }
    /// `fight`: only what your own hits and hurts show.
    Fight {
        /// Hits you landed and took since the game started.
        hits: i32, hurts: i32,
        /// How far your last hit reached, in blocks.
        reach: f32,
    }
    /// `aim`: only whether you aim at a player you can see and reach.
    Aim {
        player: u8,
        /// The server you are on is known to forbid showing this.
        off: u8,
    }
    /// `frames`
    Frames {
        /// Frames since the game started. The last one is at `(count - 1) % 120`.
        count: i32,
        /// How long each of the last frames took, in milliseconds.
        times: [f32; FRAMES],
    }
    /// `card`: the graphics card. What its driver doesn't say is -1.
    Card {
        /// From 0 to 100.
        load: f32,
        /// In degrees Celsius.
        heat: f32,
        /// In gigabytes.
        used: f32, whole: f32,
        name: Text<48>,
    }
    /// A place the player marked. It has no name when there is none.
    Place { x: i32, y: i32, z: i32, name: Text<24>, }
    /// `places`: the ones in this dimension, nearest first.
    Places { list: [Place; 16], }
    /// `news`: short messages from Kestrel itself.
    News {
        /// Goes up with each message.
        count: i32,
        /// 1 is about a match and 2 about a plugin.
        kind: i32,
        text: Text<120>,
    }
    /// `wheel`
    Wheel {
        /// Steps the mouse wheel turned away from the player since the game started.
        turned: i32,
    }
    /// For plugins with buttons, in the pause menu or on a screen of their own.
    Pressed {
        /// The button the player just pressed. Empty in every other update.
        button: Text<32>,
        /// What stood in the text field that belongs to it.
        typed: Text<96>,
        /// Whether the plugin's own screen is open.
        open: u8,
    }
    /// Also `aim`.
    Act {
        /// You aim at a creature in reach that is no player.
        creature: u8,
        /// How far your bow is drawn, up to 1. 0 without one.
        bow: f32,
    }
    Sound {
        /// The game's own name for it, such as mob.cow.say. Empty when there is none.
        name: Text<40>,
        /// Where it came from, in degrees from the way you look. Right is above 0.
        side: f32,
        /// In blocks. 0 when it has no place, and on servers that forbid such help.
        far: f32,
        /// Milliseconds since it was last heard.
        age: i32,
    }
    /// `sounds`: what the player could hear in the last ten seconds, at any volume.
    Heard { list: [Sound; 8], }
    /// `block`: the one under the crosshair, in reach. Its `id` is 0 when there is none.
    Block {
        id: i32,
        /// The item it drops as itself, for `Out::item`. 0 when it has none.
        item: i32, kind: i32,
        name: Text<40>,
        /// How far it is broken, up to 1.
        broken: f32,
        /// How long breaking it takes with what the player holds, or -1 when it can't be.
        seconds: f32,
        /// It drops something when broken with what the player holds.
        drops: u8,
        x: i32, y: i32, z: i32,
    }
    /// Also `items`.
    Extra {
        /// The items named in the setting `items` of Kestrel's own counter.
        counted: [Slot; 8],
        /// How much of a usual hit the armor keeps off, in percent.
        guard: i32,
    }
    Kind { count: i32, name: Text<24>, }
    /// `creatures`: the kinds you see right now, the most first. No players, and
    /// nothing on servers that forbid such help.
    Around { list: [Kind; 8], }
    /// Also `world`.
    Land {
        /// A map can be shown here: there is no roof over the world, and the server
        /// isn't known to forbid it.
        map: u8,
    }
    /// What an item is called, for Kestrel itself. Plugins get no such list, because
    /// what they are sent has to fit into `ROOM`.
    Named {
        id: i32, kind: i32,
        /// As an RGB color, the way the game writes the name. White for common things.
        color: i32,
        name: Text<32>,
    }
    /// Also `items`.
    Got {
        /// Points of experience collected since the game started.
        points: i32,
    }
    /// An item that can't be used for a while.
    Wait {
        id: i32, kind: i32,
        /// In seconds.
        left: f32, whole: f32,
    }
    /// `duel`: what fights go by since Minecraft 1.9. All of it stays 0 in 1.8.9.
    Duel {
        /// How strong the next hit is, up to 1.
        charge: f32,
        /// It would be a critical one.
        critical: u8,
        /// The shield in either hand. Its `id` is 0 without one.
        shield: Slot,
        raised: u8,
        /// Every totem the player carries, and how many saved them since the game started.
        totems: Slot,
        saved: i32,
        /// Totems that saved players the player saw, since they last died. Empty on
        /// servers that forbid such help.
        others: [Kind; 4],
        /// How far the player fell so far, in blocks.
        fell: f32,
        /// How much more a hit with the mace does for it. 0 without a mace.
        smash: f32,
        /// They wear an elytra, and glide with it.
        wings: u8, gliding: u8,
        rockets: Slot,
        waits: [Wait; 8],
    }
    Task {
        name: Text<32>,
        /// How much of it is done, up to 1.
        part: f32,
    }
    Timer {
        name: Text<32>,
        /// In seconds.
        left: i32,
    }
    Drop {
        /// Goes up with each one.
        count: i32,
        /// It is one of the luckiest, or a pet.
        rare: u8,
        /// The magic find that it came with.
        find: i32,
        name: Text<48>,
    }
    /// `sky`: what Hypixel SkyBlock shows as text. Whatever it doesn't show right now is 0
    /// or empty. Times are in seconds, and parts go up to 1.
    Sky {
        /// The player is in SkyBlock. Everything else stays 0 otherwise.
        on: u8,
        island: Text<28>, area: Text<28>, date: Text<24>, time: Text<8>,
        health: i32, health_most: i32, defense: i32,
        mana: i32, mana_most: i32, overflow: i32,
        purse: f64,
        bits: i32, copper: i32, motes: i32,
        level: i32, level_part: f32,
        pet: Text<28>, pet_level: i32, pet_part: f32,
        /// The last skill that got experience, how much, and how often any did.
        skill: Text<16>, skill_gain: f32, skills: i32,
        /// Towards its next level. Only the part is known when Hypixel shows it that way.
        skill_part: f32, skill_have: f64, skill_need: f64,
        /// The last ability, what it cost, and how many there were.
        ability: Text<28>, ability_mana: i32, abilities: i32,
        fuel: i32, fuel_most: i32,
        rift: i32,
        /// Commissions.
        tasks: [Task; 6],
        /// Mithril, gemstone and glacite.
        powders: [i32; 3],
        /// The state is 1 while it takes more kills, 2 while the boss is there and 3 after it.
        slayer: Text<24>, slayer_tier: i32, slayer_state: i32,
        slayer_have: i32, slayer_need: i32,
        /// Bosses since the player joined.
        slain: i32,
        /// Such as F7. Empty outside of dungeons.
        floor: Text<8>, passed: i32, score: i32,
        cleared: f32, secrets: f32,
        crypts: i32, deaths: i32, puzzles: i32, puzzles_done: i32,
        pests: i32, pest_wait: i32, visitors: i32, next_visitor: i32,
        /// The crops of the farming contest that runs or comes next.
        contest: Text<40>, contest_left: i32, contest_on: u8,
        event: Timer, event_on: u8,
        forges: [Timer; 7],
        /// How long the booster cookie and the god potion last.
        cookie: i32, potion: i32,
        drop: Drop,
    }
    Game {
        settings: [f32; SETTINGS],
        /// Whether each key that belongs to a setting is held.
        held: [u8; SETTINGS],
        always: Always,
        keys: Keys,
        player: Player,
        items: Items,
        world: World,
        server: Server,
        fight: Fight,
        aim: Aim,
        frames: Frames,
        card: Card,
        places: Places,
        news: News,
        wheel: Wheel,
        pressed: Pressed,
        act: Act,
        heard: Heard,
        block: Block,
        extra: Extra,
        around: Around,
        land: Land,
        got: Got,
        duel: Duel,
        sky: Sky,
    }
}

/// Colors that the player's theme decides, so that they fit it and can be read.
/// They go wherever a color such as 0xff8000 does.
pub const GOOD: i32 = -1;
pub const WARN: i32 = -2;
pub const BAD: i32 = -3;
/// Colors for values that are good, fair, low and bad.
pub const GRADES: [i32; 4] = [GOOD, WARN, WARN, BAD];
/// The color for a value, by where the grades below the best one begin.
pub fn grade(value: i32, steps: [i32; 3]) -> i32 {
    let rising = steps[0] < steps[2];
    let past = |step: &&i32| {
        if rising {
            value >= **step
        } else {
            value <= **step
        }
    };
    GRADES[steps.iter().take_while(past).count()]
}

impl Game {
    /// The setting at a place in the plugin's list.
    pub fn num(&self, at: usize) -> f32 {
        self.settings.get(at).copied().unwrap_or(0.)
    }
    pub fn on(&self, at: usize) -> bool {
        self.num(at) != 0.
    }
    /// Which choice, counted from 0.
    pub fn choice(&self, at: usize) -> usize {
        self.num(at) as usize
    }
    pub fn held(&self, at: usize) -> bool {
        self.held.get(at).is_some_and(|h| *h != 0)
    }
    /// Whether the player just pressed this button. True once for each time.
    pub fn clicked(&self, button: &str) -> bool {
        !button.is_empty() && self.pressed.button == Text::new(button)
    }
    /// What the player just sent with a text field, by the name of its button.
    pub fn typed(&self, button: &str) -> Option<&str> {
        self.clicked(button).then(|| self.pressed.typed.str())
    }
    /// The line of `Out::check` that the player just ticked or cleared.
    pub fn checked(&self) -> Option<i32> {
        self.pressed
            .button
            .str()
            .strip_prefix("check ")?
            .parse()
            .ok()
    }
    /// The line of `Out::check` that the player just deleted.
    pub fn deleted(&self) -> Option<i32> {
        self.pressed
            .button
            .str()
            .strip_prefix("delete ")?
            .parse()
            .ok()
    }
    /// Whether the plugin's own screen is open. It needs no lines otherwise.
    pub fn open(&self) -> bool {
        self.pressed.open != 0
    }
}

/// A number with a fixed count of decimals, much smaller than the standard one.
pub struct Fixed(pub f64, pub u32);
impl fmt::Display for Fixed {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let unit = 10u64.pow(self.1.min(6));
        let whole = (if self.0 < 0. { -self.0 } else { self.0 }) * unit as f64 + 0.5;
        let whole = whole as u64;
        if self.0 < 0. && whole > 0 {
            f.write_str("-")?;
        }
        write!(f, "{}", whole / unit)?;
        if self.1 > 0 {
            f.write_str(".")?;
            let mut place = unit / 10;
            while place > 0 {
                let digit = b'0' + (whole / place % 10) as u8;
                f.write_char(digit.into())?;
                place /= 10;
            }
        }
        Ok(())
    }
}
/// Minutes and seconds.
pub struct Clock(pub i32);
impl fmt::Display for Clock {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{:02}", self.0 / 60, self.0 % 60)
    }
}

/// A large number in few letters, such as 9,999, 12.3k and 1.23M.
pub struct Short(pub f64);
impl fmt::Display for Short {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let size = if self.0 < 0. { -self.0 } else { self.0 };
        if size >= 9999.5 {
            let steps = [(1e9, 2, "B"), (1e6, 2, "M"), (1e3, 1, "k")];
            let (by, digits, unit) = steps.into_iter().find(|s| size >= s.0).unwrap_or(steps[2]);
            return write!(f, "{}{unit}", Fixed(self.0 / by, digits));
        }
        let whole = (size + 0.5) as i32;
        if self.0 < 0. && whole > 0 {
            f.write_str("-")?;
        }
        if whole < 1000 {
            return write!(f, "{whole}");
        }
        write!(f, "{},{:03}", whole / 1000, whole % 1000)
    }
}
/// Seconds as 5:12, 2h 5m or 2d 3h.
pub struct Span(pub i32);
impl fmt::Display for Span {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let s = self.0.max(0);
        match s {
            0..3600 => Clock(s).fmt(f),
            3600..86400 => write!(f, "{}h {}m", s / 3600, s / 60 % 60),
            _ => write!(f, "{}d {}h", s / 86400, s / 3600 % 24),
        }
    }
}
/// How much something grew while the player was there, and in an hour.
pub struct Earned {
    pub sum: f64,
    last: Option<f64>,
    since: i32,
}
impl Earned {
    #[allow(clippy::new_without_default)]
    pub const fn new() -> Self {
        Self {
            sum: 0.,
            last: None,
            since: 0,
        }
    }
    /// What there is now. `now` is in milliseconds.
    pub fn see(&mut self, value: f64, now: i32) {
        match self.last {
            Some(last) => self.sum += value - last,
            None => self.since = now,
        }
        self.last = Some(value);
    }
    /// Go on from the next value, such as after another skill.
    pub fn skip(&mut self) {
        self.last = None;
    }
    /// None until there is enough to tell.
    pub fn hourly(&self, now: i32) -> Option<f64> {
        let passed = now - self.since;
        (passed > 60_000).then(|| self.sum * 3_600_000. / f64::from(passed))
    }
}

/// What a plugin's description has to ask for one of to get `ROOM` bytes.
pub const LONG: [&str; 2] = ["duel", "sky"];
/// Plugins that don't may be older, and were built with room for this many.
pub const SHORT: usize = 4096;
pub const ROOM: usize = 2 * SHORT;
/// Collects a plugin's answer. Each call adds one line. Whatever doesn't fit is left out.
pub struct Out {
    bytes: [u8; ROOM],
    used: usize,
}
impl Write for Out {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        let room = self.bytes.get_mut(self.used..self.used + s.len());
        room.ok_or(fmt::Error)?.copy_from_slice(s.as_bytes());
        self.used += s.len();
        Ok(())
    }
}
impl Out {
    #[allow(clippy::new_without_default)]
    pub const fn new() -> Self {
        Self {
            bytes: [0; ROOM],
            used: 0,
        }
    }
    pub fn clear(&mut self) {
        self.used = 0;
    }
    pub fn bytes(&self) -> &[u8] {
        &self.bytes[..self.used]
    }
    fn add(&mut self, line: fmt::Arguments<'_>) {
        let start = self.used;
        if self.write_fmt(line).is_err() || self.write_str("\n").is_err() {
            self.used = start;
        }
    }
    /// A value with a name for it, such as "Biome" and "Plains". See `measure` for units.
    pub fn row(&mut self, label: &str, value: impl fmt::Display) {
        self.add(format_args!("row\t{label}\t{value}"));
    }
    /// The same in a color, or in the theme's own.
    pub fn row_in(&mut self, tint: Option<i32>, label: &str, value: impl fmt::Display) {
        match tint {
            Some(tint) => self.add(format_args!("row\t{label}\t{value}\t{tint}")),
            None => self.row(label, value),
        }
    }
    /// A number with its unit, such as "Ping", 42 and "ms". The player can hide the name
    /// and the unit, so the value never has them in it.
    pub fn measure(&mut self, tint: Option<i32>, name: &str, value: impl fmt::Display, unit: &str) {
        match tint {
            Some(tint) => self.add(format_args!("row\t{name}\t{value}\t{tint}\t{unit}")),
            None => self.add(format_args!("row\t{name}\t{value}\t\t{unit}")),
        }
    }
    /// A key, and whether it is held.
    pub fn key(&mut self, name: &str, down: bool) {
        self.add(format_args!("key\t{name}\t{}", u8::from(down)));
    }
    /// A key with text below its name, such as how fast it is clicked.
    pub fn key_note(&mut self, name: &str, down: bool, note: impl fmt::Display) {
        self.add(format_args!("key\t{name}\t{}\t{note}", u8::from(down)));
    }
    /// A picture of an item, with text beside it. `left` runs from 0 to 1.
    pub fn item(&mut self, id: i32, kind: i32, left: f32, value: impl fmt::Display) {
        let left = Fixed(left.into(), 3);
        self.add(format_args!("item\t{id}:{kind}\t{left}\t{value}"));
    }
    /// The same with a number and its unit beside it. See `measure`.
    pub fn item_measure(
        &mut self,
        id: i32,
        kind: i32,
        left: f32,
        value: impl fmt::Display,
        unit: &str,
    ) {
        let left = Fixed(left.into(), 3);
        self.add(format_args!("item\t{id}:{kind}\t{left}\t{value}\t{unit}"));
    }
    /// An effect such as Speed, with its picture.
    pub fn effect(&mut self, id: i32, name: impl fmt::Display, value: impl fmt::Display) {
        self.add(format_args!("effect\t{id}\t{name}\t{value}"));
    }
    /// The same with its value in a color.
    pub fn effect_in(
        &mut self,
        tint: i32,
        id: i32,
        name: impl fmt::Display,
        value: impl fmt::Display,
    ) {
        self.add(format_args!("effect\t{id}\t{name}\t{value}\t{tint}"));
    }
    /// A stack of items in a grid. An `id` of 0 is an empty place.
    pub fn slot(&mut self, id: i32, kind: i32, count: i32) {
        self.add(format_args!("slot\t{id}\t{kind}\t{count}"));
    }
    /// A word or picture on a line, such as a compass. `at` runs from 0 to 1.
    /// `kind` is up to the plugin and the theme.
    pub fn mark(&mut self, at: f32, kind: &str, name: impl fmt::Display) {
        let at = Fixed(at.into(), 4);
        self.add(format_args!("mark\t{at}\t{kind}\t{name}"));
    }
    /// A row of bars from 0 to 1. The second value marks a bar.
    pub fn bars(&mut self, all: impl Iterator<Item = (f32, bool)>) {
        self.all_bars(format_args!("bars\t"), all);
    }
    /// A row of bars with a name above them and a number below each.
    pub fn chart(&mut self, name: &str, all: impl Iterator<Item = (f32, bool)>) {
        self.all_bars(format_args!("chart\t{name}\t"), all);
    }
    fn all_bars(&mut self, first: fmt::Arguments<'_>, all: impl Iterator<Item = (f32, bool)>) {
        let start = self.used;
        let mut done = self.write_fmt(first);
        for (high, marked) in all {
            let high = (high.clamp(0., 1.) * 100.) as i32;
            let end = if marked { "!," } else { "," };
            done = done.and_then(|()| write!(self, "{high}{end}"));
        }
        if done.and_then(|()| self.write_str("\n")).is_err() {
            self.used = start;
        }
    }
    /// A button. See [`Game::clicked`]. Names have up to 32 letters.
    pub fn button(&mut self, name: &str) {
        self.add(format_args!("button\t{name}"));
    }
    /// The button for the main step.
    pub fn main_button(&mut self, name: &str) {
        self.add(format_args!("main\t{name}"));
    }
    /// A button that asks first, with a question and what would happen.
    pub fn careful_button(&mut self, name: &str, question: &str, text: &str) {
        self.add(format_args!("button\t{name}\t{question}\t{text}"));
    }
    /// A text field with a button, whose name [`Game::typed`] takes. `hint` shows while it is empty.
    pub fn field(&mut self, hint: &str, button: &str) {
        self.add(format_args!("field\t{hint}\t{button}"));
    }
    /// Something to tick off. See [`Game::checked`] and [`Game::deleted`].
    pub fn check(&mut self, id: i32, name: &str, done: bool) {
        self.add(format_args!("check\t{id}\t{name}\t{}", u8::from(done)));
    }
    /// One line of text that is as large as it gets.
    pub fn huge(&mut self, text: impl fmt::Display) {
        self.add(format_args!("huge\t{text}"));
    }
    /// A sentence.
    pub fn note(&mut self, text: impl fmt::Display) {
        self.add(format_args!("note\t{text}"));
    }
    /// What a screen says while there is nothing on it.
    pub fn nothing(&mut self, text: impl fmt::Display) {
        self.add(format_args!("nothing\t{text}"));
    }
    /// One of a few pages. The plugin keeps which one is open, and hears of the
    /// others through [`Game::clicked`].
    pub fn tab(&mut self, name: &str, open: bool) {
        self.add(format_args!("tab\t{name}\t{}", u8::from(open)));
    }
    /// The names above a table's columns.
    pub fn head(&mut self, all: &[&dyn fmt::Display]) {
        self.cells(None, all, "head");
    }
    /// A line of a table. The color is for its last value.
    pub fn line(&mut self, tint: Option<i32>, all: &[&dyn fmt::Display]) {
        self.cells(tint, all, "line");
    }
    fn cells(&mut self, tint: Option<i32>, all: &[&dyn fmt::Display], what: &str) {
        let start = self.used;
        let mut done = match tint {
            Some(tint) => write!(self, "{what}\t{tint}"),
            None => write!(self, "{what}\t"),
        };
        for one in all {
            done = done.and_then(|()| write!(self, "\t{one}"));
        }
        if done.and_then(|()| self.write_str("\n")).is_err() {
            self.used = start;
        }
    }
    /// What follows is for the plugin's widget in the pause menu.
    pub fn widget(&mut self) {
        self.add(format_args!("widget"));
    }
    /// What follows is for the plugin's own screen.
    pub fn screen(&mut self) {
        self.add(format_args!("screen"));
    }
    /// Ask for one of the changes in the plugin's description. It lasts until
    /// an answer that leaves it out.
    pub fn set(&mut self, change: &str, value: f32) {
        self.add(format_args!("set\t{change}\t{}", Fixed(value.into(), 4)));
    }
}

/// Declare a plugin: its description as JSON, what it remembers between
/// updates, and the update itself.
#[macro_export]
macro_rules! plugin {
    ($about:expr, $state:ty = $first:expr, $update:expr) => {
        const ABOUT: &str = $about;
        #[cfg_attr(target_arch = "wasm32", unsafe(link_section = "kestrel"))]
        #[used]
        static SECTION: [u8; ABOUT.len()] = {
            let mut bytes = [0; ABOUT.len()];
            let mut i = 0;
            while i < bytes.len() {
                bytes[i] = ABOUT.as_bytes()[i];
                i += 1;
            }
            bytes
        };
        static mut INPUT: [u8; $crate::live::ROOM] = [0; $crate::live::ROOM];
        static mut OUTPUT: $crate::live::Out = $crate::live::Out::new();
        static mut STATE: $state = $first;

        #[unsafe(no_mangle)]
        pub extern "C" fn kestrel_input_v2() -> i32 {
            &raw mut INPUT as i32
        }
        #[unsafe(no_mangle)]
        pub extern "C" fn kestrel_update_v2(length: i32) -> i64 {
            let update: fn(&mut $state, &$crate::live::Game, &mut $crate::live::Out) = $update;
            // SAFETY: Kestrel never calls in twice at once, and the module has one thread.
            let (input, out, state) = unsafe {
                (
                    &*&raw const INPUT,
                    &mut *&raw mut OUTPUT,
                    &mut *&raw mut STATE,
                )
            };
            let mut input = &input[..(length as usize).min($crate::live::ROOM)];
            out.clear();
            update(state, &$crate::live::Wire::take(&mut input), out);
            let bytes = out.bytes();
            ((bytes.as_ptr() as i64) << 32) | bytes.len() as i64
        }
    };
}

/// Counts the clicks of both mouse buttons in the last second.
pub struct Clicks {
    /// When the latest clicks of each button came.
    times: [[i32; 32]; 2],
    next: [usize; 2],
    last: [i32; 2],
    begun: bool,
}
impl Clicks {
    #[allow(clippy::new_without_default)]
    pub const fn new() -> Self {
        Self {
            times: [[0; 32]; 2],
            next: [0; 2],
            last: [0; 2],
            begun: false,
        }
    }
    /// Take in how many clicks each button had since the game started. `now`
    /// is in milliseconds. Answers with the clicks of the last second.
    pub fn count(&mut self, totals: [i32; 2], now: i32) -> [usize; 2] {
        for (side, total) in totals.iter().enumerate() {
            let new = (*total - self.last[side]).clamp(0, 8);
            self.last[side] = *total;
            for _ in 0..if self.begun { new } else { 0 } {
                self.times[side][self.next[side]] = now;
                self.next[side] = (self.next[side] + 1) % 32;
            }
        }
        self.begun = true;
        self.times
            .each_ref()
            .map(|all| all.iter().filter(|t| **t != 0 && now - **t < 1000).count())
    }
}
