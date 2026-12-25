//! Terrain beyond what the game draws, in larger and larger steps.
//!
//! Only what the game has loaded before is shown: chunks the player has been
//! near since entering this world and, in worlds of their own, chunks in the
//! save. Nothing is made up and nothing is asked of a server.
use crate::block::Block;
use flate2::read::{GzDecoder, ZlibDecoder};
use std::{
    collections::{HashMap, HashSet},
    fs::File,
    io::{Read, Seek, SeekFrom},
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicBool, Ordering},
        mpsc::{Receiver, SyncSender, sync_channel},
    },
    time::{Duration, Instant},
};
use wgpu::{self as g, util::DeviceExt};

/// Blocks along each side of the smallest step.
const STEP: i32 = 2;
/// Steps along each side of one mesh, and of a chunk.
const WIDE: i32 = 16;
const CHUNK: usize = 8;
/// Steps double in size up to this often.
const LEVELS: u8 = 4;
/// Chunks from the eye to where the smallest steps end. Each larger size goes
/// twice as far.
const NEAR: f32 = 20.;
/// Positions count in these parts of a block.
const PARTS: i32 = 16;
/// Bytes for one corner, as `far.wgsl` and `plain.wgsl` read it.
pub const CORNER: u64 = 12;
/// How long meshes may take in one frame.
const TIME: Duration = Duration::from_millis(3);

const SOLID: u8 = 1;
const LEAVES: u8 = 2;
const LOG: u8 = 3;
const WATER: u8 = 4;

/// What a block looks like from far away.
#[derive(Clone, Copy, Default)]
struct Look {
    kind: u8,
    top: [u8; 3],
    /// Black for what is too thin to have one.
    side: [u8; 3],
    /// Which color of the biome goes over it: 1 grass, 2 leaves, 3 water.
    tint: u8,
}
struct Table {
    looks: Vec<Look>,
    biomes: Vec<[[u8; 3]; 3]>,
}
impl Table {
    fn read(block: &mut Block) -> Result<Self, String> {
        let mut looks = Vec::with_capacity(4096);
        for _ in 0..4096 {
            let [kind, r, g, b] = block.int()?.to_be_bytes();
            let [tint, x, y, z] = block.int()?.to_be_bytes();
            looks.push(Look {
                kind,
                top: [r, g, b],
                side: [x, y, z],
                tint,
            });
        }
        let mut biomes = Vec::with_capacity(256);
        for _ in 0..256 {
            let mut three = [[0; 3]; 3];
            for color in &mut three {
                let [_, r, g, b] = block.int()?.to_be_bytes();
                *color = [r, g, b];
            }
            biomes.push(three);
        }
        Ok(Self { looks, biomes })
    }
    fn top(&self, look: Look, biome: u8) -> [u8; 3] {
        let Some(tint) = usize::from(look.tint).checked_sub(1) else {
            return look.top;
        };
        let over = self.biomes[usize::from(biome)][tint.min(2)];
        [0, 1, 2].map(|i| (u16::from(look.top[i]) * u16::from(over[i]) / 255) as u8)
    }
}

/// A square of ground. Heights are where something ends, so 0 is nothing.
#[derive(Clone, Copy, Default, Debug, PartialEq)]
struct Cell {
    ground: u8,
    /// Where solid ground begins, for islands in the air.
    base: u8,
    top: [u8; 3],
    side: [u8; 3],
    deep: [u8; 3],
    water: u8,
    wet: [u8; 3],
    leaves: [u8; 2],
    leafy: [u8; 3],
    /// The sections with the tops of all that, one bit for each.
    tops: u16,
}
/// One for several.
fn merge(all: &[Cell]) -> Cell {
    let mean = |some: &[Cell], of: &dyn Fn(&Cell) -> u8| {
        let sum: u32 = some.iter().map(|c| u32::from(of(c))).sum();
        let count = some.len() as u32;
        (sum + count / 2).checked_div(count).unwrap_or(0) as u8
    };
    let color =
        |some: &[Cell], of: &dyn Fn(&Cell) -> [u8; 3]| [0, 1, 2].map(|i| mean(some, &|c| of(c)[i]));
    let that = |has: &dyn Fn(&Cell) -> bool| -> Vec<Cell> {
        all.iter().filter(|c| has(c)).copied().collect()
    };
    let mut out = Cell {
        tops: all.iter().fold(0, |sum, c| sum | c.tops),
        ..Default::default()
    };
    let land = that(&|c| c.ground > 0);
    if land.len() * 2 >= all.len() {
        out.ground = mean(&land, &|c| c.ground);
        out.base = land.iter().map(|c| c.base).min().unwrap_or(0);
        out.top = color(&land, &|c| c.top);
        out.side = color(&land, &|c| c.side);
        out.deep = color(&land, &|c| c.deep);
    }
    let wet = that(&|c| c.water > 0);
    if wet.len() * 2 >= all.len() {
        out.water = mean(&wet, &|c| c.water);
        out.wet = color(&wet, &|c| c.wet);
        if out.ground >= out.water {
            out.ground = out.water - 1;
        }
    }
    let trees = that(&|c| c.leaves[1] > 0);
    if trees.len() * 5 >= all.len() * 2 {
        out.leaves = [0, 1].map(|i| mean(&trees, &|c| c.leaves[i]));
        out.leafy = color(&trees, &|c| c.leafy);
    }
    out
}
type Chunk = [Cell; CHUNK * CHUNK];

/// `sections` are the numbers of 4096 blocks each, by height.
fn chunk(table: &Table, sections: &[Option<Vec<u16>>; 16], biomes: &[u8]) -> Chunk {
    let look = |x: usize, y: usize, z: usize| {
        let section = sections[y >> 4].as_ref();
        section.map_or(Look::default(), |s| {
            table.looks[usize::from(s[(y & 15) << 8 | z << 4 | x] & 4095)]
        })
    };
    let highest = (0..16).rev().find(|i| sections[*i].is_some());
    let column = |x: usize, z: usize| {
        let mut cell = Cell::default();
        let Some(highest) = highest else { return cell };
        let biome = biomes.get(z << 4 | x).copied().unwrap_or(1);
        let mut y = highest * 16 + 16;
        while y > 0 {
            y -= 1;
            if sections[y >> 4].is_none() {
                y &= !15;
                continue;
            }
            let now = look(x, y, z);
            let high = (y + 1).min(255) as u8;
            match now.kind {
                LEAVES => {
                    if cell.leaves[1] == 0 {
                        cell.tops |= 1 << (y >> 4);
                        cell.leaves[1] = high;
                        cell.leafy = table.top(now, biome);
                    }
                    cell.leaves[0] = y as u8;
                }
                WATER => {
                    if cell.water == 0 {
                        cell.tops |= 1 << (y >> 4);
                        cell.water = high;
                        cell.wet = table.top(now, biome);
                    }
                }
                LOG if cell.leaves[1] > 0 => {}
                SOLID | LOG => {
                    cell.ground = high;
                    cell.tops |= 1 << (y >> 4);
                    cell.top = table.top(now, biome);
                    let below = look(x, y.saturating_sub(1), z);
                    cell.side = if now.side == [0; 3] {
                        below.side
                    } else {
                        now.side
                    };
                    let deep = look(x, y.saturating_sub(5), z);
                    cell.deep = if deep.kind == SOLID {
                        deep.side
                    } else {
                        cell.side
                    };
                    let base = (0..y).find(|y| matches!(look(x, *y, z).kind, SOLID | LOG));
                    cell.base = base.unwrap_or(y) as u8;
                    break;
                }
                _ => {}
            }
        }
        cell
    };
    std::array::from_fn(|i| {
        let (x, z) = (i % CHUNK * 2, i / CHUNK * 2);
        merge(&[(0, 0), (1, 0), (0, 1), (1, 1)].map(|(a, b)| column(x + a, z + b)))
    })
}

/// The part of the game's file format that a chunk needs.
struct Nbt<'a>(&'a [u8]);
impl<'a> Nbt<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let (now, rest) = self.0.split_at_checked(n)?;
        self.0 = rest;
        Some(now)
    }
    fn number(&mut self, bytes: usize) -> Option<i64> {
        let some = self.take(bytes)?;
        let first = i64::from(*some.first()? as i8);
        Some(some[1..].iter().fold(first, |n, b| n << 8 | i64::from(*b)))
    }
    fn size(&mut self) -> Option<usize> {
        usize::try_from(self.number(4)?).ok()
    }
    fn name(&mut self) -> Option<&'a [u8]> {
        let n = self.number(2)? as u16;
        self.take(n.into())
    }
    /// The next entry of a compound, or nothing at its end.
    fn next(&mut self) -> Option<Option<(u8, &'a [u8])>> {
        let kind = *self.take(1)?.first()?;
        Some(if kind == 0 {
            None
        } else {
            Some((kind, self.name()?))
        })
    }
    fn skip(&mut self, kind: u8, deep: u8) -> Option<()> {
        if deep > 32 {
            return None;
        }
        match kind {
            1 => drop(self.take(1)?),
            2 => drop(self.take(2)?),
            3 | 5 => drop(self.take(4)?),
            4 | 6 => drop(self.take(8)?),
            7 => {
                let n = self.size()?;
                self.take(n)?;
            }
            8 => drop(self.name()?),
            9 => {
                let kind = *self.take(1)?.first()?;
                for _ in 0..self.number(4)?.max(0) {
                    self.skip(kind, deep + 1)?;
                }
            }
            10 => {
                while let Some((kind, _)) = self.next()? {
                    self.skip(kind, deep + 1)?;
                }
            }
            11 => {
                let n = self.size()?.checked_mul(4)?;
                self.take(n)?;
            }
            // An empty list may name no kind.
            _ => return None,
        }
        Some(())
    }
}
/// Nothing for a chunk that isn't finished or can't be read.
fn saved(table: &Table, bytes: &[u8]) -> Option<Chunk> {
    let mut nbt = Nbt(bytes);
    let (10, _) = nbt.next()?? else { return None };
    let mut sections: [Option<Vec<u16>>; 16] = Default::default();
    let mut biomes: &[u8] = &[];
    let mut populated = false;
    while let Some((kind, name)) = nbt.next()? {
        if (kind, name) != (10, b"Level") {
            nbt.skip(kind, 0)?;
            continue;
        }
        while let Some((kind, name)) = nbt.next()? {
            match (kind, name) {
                (1, b"TerrainPopulated") => populated = nbt.number(1)? != 0,
                (7, b"Biomes") => {
                    let n = nbt.size()?;
                    biomes = nbt.take(n)?;
                }
                (9, b"Sections") => {
                    let kind = *nbt.take(1)?.first()?;
                    for _ in 0..nbt.number(4)?.max(0) {
                        if kind != 10 {
                            return None;
                        }
                        section(&mut nbt, &mut sections)?;
                    }
                }
                _ => nbt.skip(kind, 0)?,
            }
        }
    }
    (populated && sections.iter().any(Option::is_some)).then(|| chunk(table, &sections, biomes))
}
fn section(nbt: &mut Nbt<'_>, to: &mut [Option<Vec<u16>>; 16]) -> Option<()> {
    let (mut y, mut ids, mut more, mut data): (_, &[u8], &[u8], &[u8]) = (None, &[], &[], &[]);
    while let Some((kind, name)) = nbt.next()? {
        match (kind, name) {
            (1, b"Y") => y = usize::try_from(nbt.number(1)?).ok(),
            (7, b"Blocks" | b"Add" | b"Data") => {
                let n = nbt.size()?;
                let list = nbt.take(n)?;
                match name {
                    b"Blocks" => ids = list,
                    b"Add" => more = list,
                    _ => data = list,
                }
            }
            _ => nbt.skip(kind, 0)?,
        }
    }
    if ids.len() != 4096 || data.len() != 2048 {
        return None;
    }
    let half = |list: &[u8], i: usize| list.get(i / 2).map_or(0, |b| b >> (i % 2 * 4) & 15);
    let all = ids.iter().enumerate().map(|(i, id)| {
        // Kestrel's table ends where the game's own blocks do.
        let id = if half(more, i) > 0 { 0 } else { u16::from(*id) };
        id << 4 | u16::from(half(data, i))
    });
    *to.get_mut(y?)? = Some(all.collect());
    Some(())
}

/// Reads a world's save on a thread of its own, nearest chunks first.
struct Reader {
    /// Around which chunk, and how far.
    wanted: Arc<Mutex<([i32; 2], i32)>>,
    stop: Arc<AtomicBool>,
    done: Receiver<([i32; 2], Box<Chunk>)>,
}
impl Drop for Reader {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}
impl Reader {
    fn new(folder: PathBuf, table: Arc<Table>, middle: [i32; 2], range: i32) -> Self {
        let wanted = Arc::new(Mutex::new((middle, range)));
        let stop = Arc::new(AtomicBool::new(false));
        let (send, done) = sync_channel(256);
        let (ask, end) = (wanted.clone(), stop.clone());
        // Without a thread there is only less to see.
        let _ = std::thread::Builder::new()
            .name("Kestrel far view".into())
            .spawn(move || read(&folder, &table, &ask, &end, &send));
        Self { wanted, stop, done }
    }
    fn follow(&self, middle: [i32; 2], range: i32) {
        *self.wanted.lock().unwrap_or_else(PoisonError::into_inner) = (middle, range);
    }
}
fn away(a: [i32; 2], b: [i32; 2]) -> i64 {
    let [x, z] = [0, 1].map(|i| i64::from(a[i]) - i64::from(b[i]));
    x * x + z * z
}
fn read(
    folder: &Path,
    table: &Table,
    wanted: &Mutex<([i32; 2], i32)>,
    stop: &AtomicBool,
    to: &SyncSender<([i32; 2], Box<Chunk>)>,
) {
    let mut have: HashSet<[i32; 2]> = HashSet::new();
    let mut last = None;
    while !stop.load(Ordering::Relaxed) {
        let now = *wanted.lock().unwrap_or_else(PoisonError::into_inner);
        let (middle, range) = now;
        let moved = |(old, reach): ([i32; 2], i32)| reach != range || away(old, middle) >= 16;
        if !last.is_none_or(moved) {
            std::thread::sleep(Duration::from_millis(500));
            continue;
        }
        last = Some(now);
        let reach = i64::from(range).pow(2);
        have.retain(|c| away(*c, middle) <= i64::from(range + 8).pow(2));
        // Where each chunk begins in its file.
        let mut list: Vec<([i32; 2], u32)> = Vec::new();
        let region = |n: i32| n >> 5;
        for x in region(middle[0] - range)..=region(middle[0] + range) {
            for z in region(middle[1] - range)..=region(middle[1] + range) {
                let mut head = [0; 4096];
                let file = File::open(folder.join(format!("r.{x}.{z}.mca")));
                if file.and_then(|mut f| f.read_exact(&mut head)).is_err() {
                    continue;
                }
                for (i, at) in (0..).zip(head.as_chunks::<4>().0) {
                    let at = u32::from_be_bytes(*at) >> 8;
                    let place = [x * 32 + i % 32, z * 32 + i / 32];
                    if at > 0 && away(place, middle) <= reach && !have.contains(&place) {
                        list.push((place, at));
                    }
                }
            }
        }
        list.sort_by_key(|(place, _)| away(*place, middle));
        let mut open: Option<([i32; 2], File)> = None;
        for (n, (place, at)) in list.into_iter().enumerate() {
            if stop.load(Ordering::Relaxed) {
                return;
            }
            if n % 64 == 63 {
                let ([x, z], _) = *wanted.lock().unwrap_or_else(PoisonError::into_inner);
                if away([x, z], middle) >= 64 {
                    // Others are nearer by now.
                    last = None;
                    break;
                }
            }
            let of = place.map(region);
            if open.as_ref().is_none_or(|o| o.0 != of) {
                let [x, z] = of;
                open = File::open(folder.join(format!("r.{x}.{z}.mca")))
                    .ok()
                    .map(|f| (of, f));
            }
            have.insert(place);
            // The game may write there right now. Then this chunk stays away.
            let found = open.as_mut().and_then(|(_, file)| unpack(file, at));
            if let Some(cells) = found.and_then(|bytes| saved(table, &bytes))
                && to.send((place, Box::new(cells))).is_err()
            {
                return;
            }
            // Leaves most of the processor to the game.
            std::thread::sleep(Duration::from_micros(300));
        }
    }
}
fn unpack(file: &mut File, at: u32) -> Option<Vec<u8>> {
    const MOST: u64 = 1 << 24;
    file.seek(SeekFrom::Start(u64::from(at) * 4096)).ok()?;
    let mut head = [0; 5];
    file.read_exact(&mut head).ok()?;
    let size = u32::from_be_bytes([head[0], head[1], head[2], head[3]]);
    let packed = file.take(u64::from(size.clamp(1, 1 << 20) - 1));
    let mut out = Vec::new();
    match head[4] {
        1 => GzDecoder::new(packed).take(MOST).read_to_end(&mut out),
        2 => ZlibDecoder::new(packed).take(MOST).read_to_end(&mut out),
        _ => return None,
    }
    .ok()?;
    Some(out)
}

/// The corners of one mesh, four for each side.
#[derive(Default)]
struct Sides {
    bytes: Vec<u8>,
    quads: u32,
}
/// Up, down, north, south, west and east.
type Side = u8;
impl Sides {
    fn add(&mut self, side: Side, low: [i32; 3], high: [i32; 3], color: [u8; 3]) {
        let ([x, y, z], [a, b, c]) = (low, high);
        // Counterclockwise from outside.
        let corners = match side {
            0 => [[x, b, z], [x, b, c], [a, b, c], [a, b, z]],
            1 => [[x, y, c], [x, y, z], [a, y, z], [a, y, c]],
            2 => [[a, b, z], [a, y, z], [x, y, z], [x, b, z]],
            3 => [[x, b, c], [x, y, c], [a, y, c], [a, b, c]],
            4 => [[x, b, z], [x, y, z], [x, y, c], [x, b, c]],
            _ => [[a, b, c], [a, y, c], [a, y, z], [a, b, z]],
        };
        for corner in corners {
            for n in corner {
                self.bytes.extend((n as i16).to_ne_bytes());
            }
            self.bytes.extend(i16::from(side).to_ne_bytes());
            self.bytes.extend([color[0], color[1], color[2], 255]);
        }
        self.quads += 1;
    }
}

pub struct Mesh {
    pub buffer: g::Buffer,
    pub quads: u32,
}
struct Unit {
    land: Option<Mesh>,
    water: Option<Mesh>,
    low: i32,
    high: i32,
}
/// One mesh in the picture and the world's block at its corner.
pub struct Shown<'a> {
    pub at: [i32; 3],
    pub land: Option<&'a Mesh>,
    pub water: Option<&'a Mesh>,
}

/// Size of a mesh, then its place in meshes of that size.
type Key = (u8, [i32; 2]);

pub struct Far {
    device: g::Device,
    table: Option<Arc<Table>>,
    chunks: HashMap<[i32; 2], Box<Chunk>>,
    units: HashMap<Key, Unit>,
    /// Meshes for this frame, and whether they have to be chosen again.
    chosen: Vec<Key>,
    stale: bool,
    /// Chunks that the game draws itself, and which of their sections.
    real: HashMap<[i32; 2], u16>,
    reader: Option<Reader>,
    /// In chunks, or 0.
    range: i32,
    middle: [i32; 2],
    count: u32,
    /// How far there is something to see, in blocks, or 0 if that isn't farther
    /// than the game's own picture. It grows and shrinks slowly.
    reach: f32,
    goal: f32,
    /// The picture of water if water is drawn as the renderer's own, or nothing
    /// for a plain color.
    fluid: Option<u32>,
}

impl Far {
    pub fn new(device: &g::Device) -> Self {
        Self {
            device: device.clone(),
            table: None,
            chunks: HashMap::new(),
            units: HashMap::new(),
            chosen: Vec::new(),
            stale: true,
            real: HashMap::new(),
            reader: None,
            range: 0,
            middle: [0; 2],
            count: 0,
            reach: 0.,
            goal: 0.,
            fluid: None,
        }
    }
    /// How far the player wants to see, in chunks. 0 lets go of everything.
    pub fn wish(&mut self, range: i32) {
        if self.range != range {
            self.range = range;
            self.stale = true;
            if range == 0 {
                self.forget();
            }
        }
    }
    pub fn reach(&self) -> f32 {
        if self.range > 0 { self.reach } else { 0. }
    }
    fn forget(&mut self) {
        self.reader = None;
        self.stale = true;
        self.chunks.clear();
        self.units.clear();
        self.chosen.clear();
        (self.reach, self.goal) = (0., 0.);
    }

    /// Take in what the game says.
    pub fn feed(&mut self, block: &mut Block) -> Result<(), String> {
        loop {
            match block.int()? {
                0 => return Ok(()),
                1 => {
                    self.forget();
                    self.table = Some(Arc::new(Table::read(block)?));
                }
                // Another world, and where its save is if it is the player's own.
                2 => {
                    let folder = block.text()?;
                    self.middle = [block.int()?, block.int()?];
                    self.forget();
                    if let Some(table) = &self.table
                        && !folder.is_empty()
                        && self.range > 0
                    {
                        let table = table.clone();
                        let folder = PathBuf::from(folder);
                        self.reader = Some(Reader::new(folder, table, self.middle, self.range));
                    }
                }
                3 => {
                    let at = [block.int()?, block.int()?];
                    let used = block.int()?;
                    let mut sections: [Option<Vec<u16>>; 16] = Default::default();
                    for (i, section) in sections.iter_mut().enumerate() {
                        if used >> i & 1 != 0 {
                            let ids = block.bytes(8192)?.as_chunks::<2>().0;
                            *section = Some(ids.iter().map(|n| u16::from_ne_bytes(*n)).collect());
                        }
                    }
                    let biomes = block.bytes(256)?;
                    if let Some(table) = &self.table {
                        let made = chunk(table, &sections, biomes);
                        self.take(at, Box::new(made));
                    }
                }
                other => return Err(format!("Unknown far change {other}.")),
            }
        }
    }
    fn take(&mut self, at: [i32; 2], made: Box<Chunk>) {
        if self.chunks.get(&at).is_none_or(|old| *old != made) {
            self.chunks.insert(at, made);
            self.stale(at);
        }
    }
    /// Meshes with this chunk in or next to them have to be made again.
    fn stale(&mut self, at: [i32; 2]) {
        self.stale = true;
        for level in 0..LEVELS {
            let size = level + 1;
            let [x, z] = at.map(|n| [(n - 1) >> size, (n + 1) >> size]);
            for x in x[0]..=x[1] {
                for z in z[0]..=z[1] {
                    self.units.remove(&(level, [x, z]));
                }
            }
        }
    }
    /// Which chunks the game draws, now and then.
    pub fn drawn<'a>(&mut self, sections: impl Iterator<Item = &'a [i32; 3]>) {
        if self.range == 0 || !self.count.is_multiple_of(8) {
            return;
        }
        let mut now: HashMap<[i32; 2], u16> = HashMap::new();
        for [x, y, z] in sections {
            *now.entry([*x, *z]).or_default() |= 1 << (y & 15);
        }
        let news = now.iter().filter(|(at, m)| self.real.get(*at) != Some(m));
        let gone = self.real.keys().filter(|at| !now.contains_key(*at));
        let changed: Vec<_> = news.map(|(at, _)| at).chain(gone).copied().collect();
        self.real = now;
        for at in changed {
            self.stale(at);
        }
    }

    /// Get ready for a picture from this block.
    pub fn prepare(&mut self, eye: [i32; 3], fluid: Option<u32>) {
        self.count = self.count.wrapping_add(1);
        if self.range == 0 {
            return;
        }
        if self.fluid != fluid {
            self.fluid = fluid;
            self.units.clear();
            self.stale = true;
        }
        let middle = [eye[0] >> 4, eye[2] >> 4];
        self.stale |= self.middle != middle;
        self.middle = middle;
        if let Some(reader) = &self.reader {
            reader.follow(self.middle, self.range);
            let new: Vec<_> = reader.done.try_iter().take(64).collect();
            for (at, made) in new {
                // What the game has loaded is newer than its save.
                if !self.chunks.contains_key(&at) {
                    self.take(at, made);
                }
            }
        }
        if self.count % 256 == 1 {
            let (middle, most) = (self.middle, i64::from(self.range + 8).pow(2));
            self.chunks.retain(|at, _| away(*at, middle) <= most);
        }
        if self.count % 16 == 1 {
            self.goal = self.measure();
        }
        self.reach = if self.goal == 0. && self.reach < 170. {
            0.
        } else {
            let from = self.reach.max(160.);
            from + (self.goal.max(160.) - from) * 0.03
        };
        if !std::mem::take(&mut self.stale) {
            return;
        }
        // Meshes for all of the surroundings.
        self.chosen.clear();
        let top = LEVELS - 1;
        let size = 2 << top;
        let mut wanted = Vec::new();
        let ends = self.middle.map(|n| [n - self.range, n + self.range]);
        for x in ends[0][0].div_euclid(size)..=ends[0][1].div_euclid(size) {
            for z in ends[1][0].div_euclid(size)..=ends[1][1].div_euclid(size) {
                self.choose((top, [x, z]), &mut wanted);
            }
        }
        wanted.sort_by(|a, b| a.0.total_cmp(&b.0));
        let start = Instant::now();
        for (_, key) in wanted {
            if !self.units.contains_key(&key) {
                if start.elapsed() > TIME {
                    self.stale = true;
                    continue;
                }
                let made = self.build(key);
                self.units.insert(key, made);
            }
            self.chosen.push(key);
        }
        if self.units.len() > self.chosen.len() * 2 + 512 {
            let kept: HashSet<Key> = self.chosen.iter().copied().collect();
            self.units.retain(|key, _| kept.contains(key));
        }
    }
    fn choose(&self, (level, at): Key, to: &mut Vec<(f32, Key)>) {
        let size = 2 << level;
        let far = [0, 1].map(|i| {
            let low = at[i] * size - self.middle[i];
            low.max(-(low + size - 1)).max(0) as f32
        });
        let far = far[0].hypot(far[1]);
        if far > self.range as f32 {
            return;
        }
        let chunks = || {
            let [x, z] = at.map(|n| n * size);
            (0..size * size).map(move |i| [x + i % size, z + i / size])
        };
        let splits = level > 0
            && (far < NEAR * (1 << (level - 1)) as f32
                || chunks().any(|c| self.real.contains_key(&c)));
        if splits {
            for i in 0..4 {
                let part = [at[0] * 2 + i % 2, at[1] * 2 + i / 2];
                self.choose((level - 1, part), to);
            }
        } else if chunks().any(|c| self.chunks.contains_key(&c)) {
            to.push((far, (level, at)));
        }
    }
    /// How far most directions have something to see, in blocks.
    fn measure(&self) -> f32 {
        const WAYS: usize = 32;
        let mut known = Vec::with_capacity(WAYS);
        let mut real = Vec::with_capacity(WAYS);
        for i in 0..WAYS {
            let (z, x) = (i as f32 / WAYS as f32 * std::f32::consts::TAU).sin_cos();
            let at = |r: i32| [x, z].map(|n| (n * r as f32).round() as i32);
            let there = |r: &i32| {
                at(*r)
                    .iter()
                    .zip(self.middle)
                    .map(|(a, b)| a + b)
                    .collect::<Vec<_>>()
            };
            let has = |r: &i32| {
                let c = there(r);
                self.real.contains_key(&[c[0], c[1]])
            };
            let knows = |r: &i32| {
                let c = there(r);
                self.chunks.contains_key(&[c[0], c[1]])
            };
            real.push((0..self.range).take_while(has).count() as i32);
            known.push((0..self.range).take_while(|r| has(r) || knows(r)).count() as i32);
        }
        real.sort_unstable();
        known.sort_unstable();
        // One missing corner of the world isn't worth hiding the rest.
        let far = known[WAYS * 2 / 5];
        if far > real[WAYS / 2] + 2 {
            far as f32 * 16.
        } else {
            0.
        }
    }

    fn cell(&self, level: u8, x: i32, z: i32) -> Option<Cell> {
        let size = 1 << level;
        let one = |x: i32, z: i32| {
            let chunk = self.chunks.get(&[x >> 3, z >> 3])?;
            Some(chunk[((z & 7) << 3 | x & 7) as usize])
        };
        if size == 1 {
            return one(x, z);
        }
        let all: Vec<Cell> = (0..size * size)
            .filter_map(|i| one(x * size + i % size, z * size + i / size))
            .collect();
        (!all.is_empty()).then(|| merge(&all))
    }
    fn build(&self, (level, at): Key) -> Unit {
        let step = STEP << level;
        let first = at.map(|n| n * WIDE);
        // With one more on each side.
        const ROW: i32 = WIDE + 2;
        let cells: Vec<Option<Cell>> = (0..ROW * ROW)
            .map(|i| self.cell(level, first[0] + i % ROW - 1, first[1] + i / ROW - 1))
            .collect();
        let (mut land, mut water) = (Sides::default(), Sides::default());
        let (mut low, mut high) = (255, 0);
        let deep = |c: Option<Cell>| c.map(|c| i32::from(c.ground));
        for i in 0..WIDE * WIDE {
            let (x, z) = (i % WIDE, i / WIDE);
            let near = |dx: i32, dz: i32| cells[((z + 1 + dz) * ROW + x + 1 + dx) as usize];
            let Some(c) = near(0, 0) else { continue };
            // Only the smallest meshes touch chunks that the game draws. It may
            // still be building some of their sections.
            let own = [first[0] + x, first[1] + z].map(|n| n >> 3);
            let own = self.real.get(&own).copied().unwrap_or(0);
            if level == 0 && c.tops & !own == 0 {
                continue;
            }
            let size = step * PARTS;
            let (a, b) = ([x * size, z * size], [(x + 1) * size, (z + 1) * size]);
            let sides = [(2, 0, -1), (3, 0, 1), (4, -1, 0), (5, 1, 0)];
            let mut wall = |side: u8, from: i32, to: i32, color| {
                let (mut p, mut q) = ([a[0], from, a[1]], [b[0], to, b[1]]);
                match side {
                    2 => q[2] = a[1],
                    3 => p[2] = b[1],
                    4 => q[0] = a[0],
                    5 => p[0] = b[0],
                    0 => p[1] = to,
                    _ => q[1] = from,
                }
                land.add(side, p, q, color);
            };
            let ground = i32::from(c.ground);
            if ground > 0 {
                let base = i32::from(c.base);
                wall(0, base * PARTS, ground * PARTS, c.top);
                if base > 0 {
                    wall(1, base * PARTS, ground * PARTS, c.deep);
                }
                for (side, dx, dz) in sides {
                    let edge = [x + dx, z + dz].iter().any(|n| !(0..WIDE).contains(n));
                    let mut to = deep(near(dx, dz)).unwrap_or(ground);
                    if edge {
                        // The next mesh may have other steps.
                        to = to.min(ground - step);
                    }
                    let to = to.max(base);
                    let soil = (ground - 3).max(to);
                    if to < ground {
                        wall(side, soil * PARTS, ground * PARTS, c.side);
                    }
                    if to < soil {
                        wall(side, to * PARTS, soil * PARTS, c.deep);
                    }
                }
                (low, high) = (low.min(base.min(ground - step)), high.max(ground));
            }
            if c.leaves[1] > c.leaves[0] {
                let [from, to] = c.leaves.map(|n| i32::from(n) * PARTS);
                wall(0, from, to, c.leafy);
                if i32::from(c.leaves[0]) > ground {
                    wall(1, from, to, c.leafy);
                }
                for (side, dx, dz) in sides {
                    let hidden = near(dx, dz)
                        .is_some_and(|n| n.leaves[0] <= c.leaves[0] && n.leaves[1] >= c.leaves[1]);
                    if !hidden {
                        wall(side, from, to, c.leafy);
                    }
                }
                low = low.min(from / PARTS);
                high = high.max(to / PARTS);
            }
            if c.water > 0 {
                let top = i32::from(c.water) * PARTS - 2;
                // A little wider where another mesh begins, or dots of light show there.
                let every = if level == 0 { CHUNK as i32 } else { WIDE };
                let less = [x, z].map(|n| i32::from(n % every == 0));
                let more = [x, z].map(|n| i32::from(n % every == every - 1));
                let from = [a[0] - less[0], top, a[1] - less[1]];
                water.add(0, from, [b[0] + more[0], top, b[1] + more[1]], c.wet);
                low = low.min(i32::from(c.water) - 1);
                high = high.max(c.water.into());
            }
        }
        let mesh = |bytes: &[u8], quads| {
            (quads > 0).then(|| Mesh {
                buffer: self
                    .device
                    .create_buffer_init(&g::util::BufferInitDescriptor {
                        label: Some("far"),
                        contents: bytes,
                        usage: g::BufferUsages::VERTEX,
                    }),
                quads,
            })
        };
        Unit {
            land: mesh(&land.bytes, land.quads),
            water: match self.fluid {
                Some(tile) => mesh(&fluid(&water.bytes, tile), water.quads),
                None => mesh(&water.bytes, water.quads),
            },
            low,
            high,
        }
    }
    /// What `sees` lets through of the last frame's meshes, nearest first. It
    /// gets two corners of the world.
    pub fn shown(&self, sees: impl Fn([i32; 3], [i32; 3]) -> bool) -> Vec<Shown<'_>> {
        let some = self.chosen.iter().filter_map(|key| {
            let unit = self.units.get(key)?;
            let size = (STEP * WIDE) << key.0;
            let [x, z] = key.1.map(|n| n * size);
            sees([x, unit.low, z], [x + size, unit.high, z + size]).then_some(Shown {
                at: [x, 0, z],
                land: unit.land.as_ref(),
                water: unit.water.as_ref(),
            })
        });
        some.collect()
    }
    /// No mesh has more.
    pub const QUADS: u32 = (WIDE * WIDE * 16) as u32;
}
/// Water as `fluids.wgsl` wants it: still, and in full daylight.
fn fluid(plain: &[u8], tile: u32) -> Vec<u8> {
    const STILL: u32 = 240 | 222 << 8;
    let corners = plain.as_chunks::<{ CORNER as usize }>().0;
    let mut out = Vec::with_capacity(corners.len() * 32);
    for (i, c) in corners.iter().enumerate() {
        for at in [0, 2, 4] {
            let n = f32::from(i16::from_ne_bytes([c[at], c[at + 1]])) / PARTS as f32;
            out.extend(n.to_ne_bytes());
        }
        for n in [[0f32, 0.], [0., 1.], [1., 1.], [1., 0.]][i % 4] {
            out.extend(n.to_ne_bytes());
        }
        out.extend(tile.to_ne_bytes());
        out.extend(&c[8..]);
        out.extend(STILL.to_ne_bytes());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn table() -> Table {
        let mut looks = vec![Look::default(); 4096];
        let mut set = |id: usize, kind, top, tint| {
            looks[id << 4] = Look {
                kind,
                top,
                side: [9; 3],
                tint,
            };
        };
        set(1, SOLID, [100; 3], 0);
        set(2, SOLID, [200; 3], 1);
        set(9, WATER, [255; 3], 3);
        set(17, LOG, [50; 3], 0);
        set(18, LEAVES, [255; 3], 2);
        let biome = [[128, 255, 0], [0, 128, 0], [0, 0, 255]];
        Table {
            looks,
            biomes: vec![biome; 256],
        }
    }
    fn blocks(at: impl Fn(usize, usize, usize) -> u16) -> Vec<u16> {
        (0..4096)
            .map(|i| at(i & 15, i >> 8, i >> 4 & 15) << 4)
            .collect()
    }

    #[test]
    fn a_column_has_ground_water_and_trees() {
        let mut all: [Option<Vec<u16>>; 16] = Default::default();
        all[0] = Some(blocks(|x, y, _| match (x < 8, y) {
            (_, 0..4) => 1,
            (true, 4) => 2,
            (false, 4..6) => 9,
            _ => 0,
        }));
        // A tree over the first corner.
        all[1] = Some(blocks(|x, y, z| match (x < 2 && z < 2, y) {
            (true, 0..3) => 17,
            (true, 3..6) => 18,
            _ => 0,
        }));
        let made = chunk(&table(), &all, &[1; 256]);
        let tree = made[0];
        assert_eq!((tree.leaves, tree.leafy), ([19, 22], [0, 128, 0]));
        assert_eq!((tree.ground, tree.base), (5, 0), "The trunk is no hill");
        assert_eq!(tree.top, [100, 200, 0], "Grass has the color of its biome");
        let sea = made[7];
        assert_eq!((sea.ground, sea.water, sea.wet), (4, 6, [0, 0, 255]));
        assert_eq!(made[3].water, 0);
    }

    #[test]
    fn islands_have_a_lower_end_and_nothing_is_nothing() {
        let mut all: [Option<Vec<u16>>; 16] = Default::default();
        assert_eq!(chunk(&table(), &all, &[]), [Cell::default(); 64]);
        all[4] = Some(blocks(|_, y, _| u16::from((3..9).contains(&y))));
        let made = chunk(&table(), &all, &[]);
        assert_eq!((made[0].base, made[0].ground), (67, 73));
    }

    #[test]
    fn a_save_is_read_nearest_first_and_broken_parts_are_left_out() {
        let name = |to: &mut Vec<u8>, kind: u8, name: &str| {
            to.push(kind);
            to.extend((name.len() as u16).to_be_bytes());
            to.extend(name.as_bytes());
        };
        let list = |to: &mut Vec<u8>, bytes: &[u8]| {
            to.extend((bytes.len() as u32).to_be_bytes());
            to.extend(bytes);
        };
        let mut nbt = Vec::new();
        name(&mut nbt, 10, "");
        name(&mut nbt, 10, "Level");
        name(&mut nbt, 1, "TerrainPopulated");
        nbt.push(1);
        name(&mut nbt, 11, "HeightMap");
        nbt.extend([0, 0, 0, 1, 0, 0, 0, 7]);
        name(&mut nbt, 7, "Biomes");
        list(&mut nbt, &[1; 256]);
        name(&mut nbt, 9, "Entities");
        nbt.extend([10, 0, 0, 0, 0]);
        name(&mut nbt, 9, "Sections");
        nbt.extend([10, 0, 0, 0, 1]);
        name(&mut nbt, 1, "Y");
        nbt.push(3);
        name(&mut nbt, 7, "Blocks");
        list(&mut nbt, &[1; 4096]);
        name(&mut nbt, 7, "Data");
        list(&mut nbt, &[0; 2048]);
        nbt.extend([0, 0, 0]);
        let mut zip = flate2::write::ZlibEncoder::new(Vec::new(), Default::default());
        zip.write_all(&nbt).unwrap();
        let packed = zip.finish().unwrap();

        let mut file = vec![0; 4096 * 5];
        let mut put = |slot: usize, sector: usize, bytes: &[u8]| {
            file[slot * 4..slot * 4 + 4].copy_from_slice(&((sector as u32) << 8 | 1).to_be_bytes());
            let at = sector * 4096;
            file[at..at + 4].copy_from_slice(&(bytes.len() as u32 + 1).to_be_bytes());
            file[at + 4] = 2;
            file[at + 5..at + 5 + bytes.len()].copy_from_slice(bytes);
        };
        put(9, 2, &packed);
        put(3, 3, &packed);
        put(4, 4, b"nonsense");
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("r.0.0.mca"), &file).unwrap();
        let reader = Reader::new(dir.path().into(), Arc::new(table()), [2, 0], 16);
        let next = || reader.done.recv_timeout(Duration::from_secs(20)).unwrap();
        let (first, cells) = next();
        assert_eq!((first, cells[0].ground, cells[0].base), ([3, 0], 64, 48));
        assert_eq!(next().0, [9, 0]);
        let more = reader.done.recv_timeout(Duration::from_millis(200));
        assert!(more.is_err(), "The broken chunk is left out");
        // Another far away comes when the player does.
        reader.follow([200, 0], 16);
        assert!(
            reader
                .done
                .recv_timeout(Duration::from_millis(900))
                .is_err()
        );
        reader.follow([5, 0], 16);
        assert_eq!(next().0, [3, 0], "It was forgotten on the way");
    }

    #[test]
    fn sides_face_outward() {
        let normal = |side| {
            let mut one = Sides::default();
            let high = match side {
                0 | 1 => [1, 0, 1],
                2 | 3 => [1, 1, 0],
                _ => [0, 1, 1],
            };
            one.add(side, [0; 3], high, [0; 3]);
            let corners: Vec<[i32; 3]> = one.bytes[..]
                .as_chunks::<12>()
                .0
                .iter()
                .map(|c| [0, 2, 4].map(|i| i32::from(i16::from_ne_bytes([c[i], c[i + 1]]))))
                .collect();
            let [a, b] = [1, 2].map(|i| [0, 1, 2].map(|k| corners[i][k] - corners[0][k]));
            [
                a[1] * b[2] - a[2] * b[1],
                a[2] * b[0] - a[0] * b[2],
                a[0] * b[1] - a[1] * b[0],
            ]
        };
        let all = [0, 1, 2, 3, 4, 5].map(normal);
        let wanted = [
            [0, 1, 0],
            [0, -1, 0],
            [0, 0, -1],
            [0, 0, 1],
            [-1, 0, 0],
            [1, 0, 0],
        ];
        assert_eq!(all, wanted);
    }
}
