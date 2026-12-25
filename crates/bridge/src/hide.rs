//! Finds the sections of the world that other terrain hides.
//!
//! A straight line only moves one way along each axis. So a section can only be
//! seen if a chain of sections leads there from the eye, always moving away from
//! it, and each lets sight through from the side where the line comes in to the
//! side where it leaves. The game works out which sides those are when it builds
//! a section. The same goes for the light of the sun, which comes from far away.
use std::{
    collections::HashMap,
    hash::{BuildHasherDefault, Hasher},
};

/// Something for each section, by its place. Those are looked up thousands of
/// times a frame, and nobody can choose them to make that slow.
pub type Sections<T> = HashMap<[i32; 3], T, BuildHasherDefault<Quick>>;
#[derive(Default)]
pub struct Quick(u64);
impl Hasher for Quick {
    fn write(&mut self, bytes: &[u8]) {
        for four in bytes.chunks(4) {
            let n = four.iter().rev().fold(0, |n, b| n << 8 | u64::from(*b));
            self.0 = (self.0.rotate_left(5) ^ n).wrapping_mul(0x517c_c1b7_2722_0a95);
        }
    }
    fn finish(&self) -> u64 {
        self.0
    }
}

/// Down, up, north, south, west and east, as the game counts them.
const SIDES: [(usize, i32); 6] = [(1, -1), (1, 1), (2, -1), (2, 1), (0, -1), (0, 1)];
/// Every pair of sides sees through to the other.
pub const OPEN: u64 = (1 << 36) - 1;
/// Any side.
const ALL: u8 = 63;

/// Which sides of a section can be reached from a side: six bits for each.
fn beyond(sides: u64, from: u8) -> u8 {
    (0..6)
        .filter(|s| from >> s & 1 == 1)
        .fold(0, |all, s| all | (sides >> (s * 6)) as u8 & ALL)
}

/// The part of the world that is looked at. Kept, so its memory is used again.
#[derive(Default)]
pub struct Walk {
    low: [i32; 3],
    size: [i32; 3],
    /// Through which sides each section was reached. `START` is where it began.
    entered: Vec<u8>,
    queue: Vec<[i32; 3]>,
    next: Vec<[i32; 3]>,
}
const START: u8 = 1 << 6;
/// Not in the picture.
const OUT: u8 = 1 << 7;

impl Walk {
    fn at(&self, p: [i32; 3]) -> Option<usize> {
        let q = [0, 1, 2].map(|i| p[i] - self.low[i]);
        let inside = (0..3).all(|i| (0..self.size[i]).contains(&q[i]));
        inside.then(|| ((q[1] * self.size[2] + q[2]) * self.size[0] + q[0]) as usize)
    }
    fn clear(&mut self, low: [i32; 3], high: [i32; 3]) {
        self.low = low;
        self.size = [0, 1, 2].map(|i| (high[i] - low[i] + 1).max(0));
        let whole = self.size.iter().map(|n| *n as usize).product();
        self.entered.clear();
        self.entered.resize(whole, 0);
        self.queue.clear();
        self.next.clear();
    }
    /// Whether the last walk came here.
    pub fn reached(&self, p: [i32; 3]) -> bool {
        self.at(p).is_some_and(|i| self.entered[i] & !OUT != 0)
    }
    /// Go on from every section that was reached, one step at a time. All ways to
    /// a section are equally long, so each is done when its turn comes.
    fn spread(
        &mut self,
        sides: &Sections<u64>,
        ways: impl Fn([i32; 3], usize, i32) -> bool,
        seen: impl Fn([i32; 3]) -> bool,
    ) {
        while !self.queue.is_empty() {
            let now = std::mem::take(&mut self.queue);
            for &p in &now {
                let Some(i) = self.at(p) else { continue };
                let from = self.entered[i];
                // What the game hasn't described could be open.
                let out = if from & START != 0 {
                    ALL
                } else {
                    beyond(sides.get(&p).copied().unwrap_or(OPEN), from)
                };
                for (side, &(axis, way)) in SIDES.iter().enumerate() {
                    if out >> side & 1 == 0 || !ways(p, axis, way) {
                        continue;
                    }
                    let mut to = p;
                    to[axis] += way;
                    let Some(i) = self.at(to) else { continue };
                    if self.entered[i] == 0 {
                        if !seen(to) {
                            self.entered[i] = OUT;
                            continue;
                        }
                        self.next.push(to);
                    }
                    if self.entered[i] != OUT {
                        self.entered[i] |= 1 << (side ^ 1);
                    }
                }
            }
            self.queue = std::mem::replace(&mut self.next, now);
            self.next.clear();
        }
    }
    /// Reach every section that is `inside`, whatever is in front of it.
    pub fn all(&mut self, [low, high]: [[i32; 3]; 2], inside: impl Fn([i32; 3]) -> bool) {
        self.clear(low, high);
        for y in low[1]..=high[1] {
            for z in low[2]..=high[2] {
                for x in low[0]..=high[0] {
                    let i = self.at([x, y, z]);
                    if let Some(i) = i.filter(|_| inside([x, y, z])) {
                        self.entered[i] = START;
                    }
                }
            }
        }
    }
    /// What an eye in this section can see between two corners. `seen` leaves out
    /// what isn't in its picture.
    pub fn look(
        &mut self,
        [low, high]: [[i32; 3]; 2],
        eye: [i32; 3],
        sides: &Sections<u64>,
        seen: impl Fn([i32; 3]) -> bool,
    ) {
        self.clear(low, high);
        // Above and below the world there is only air. Lines that come from there
        // pass its first layer, which `low` and `high` leave room for.
        let eye = [0, 1, 2].map(|i| eye[i].clamp(low[i], high[i].max(low[i])));
        let Some(i) = self.at(eye) else { return };
        self.entered[i] = START;
        self.queue.push(eye);
        let away = |p: [i32; 3], axis: usize, way: i32| (p[axis] - eye[axis]) * way >= 0;
        self.spread(sides, away, seen);
    }
    /// What the sun shines on between two corners. `toward` points at the sun, and
    /// `inside` says which sections matter. Light comes in wherever they end.
    pub fn shine(
        &mut self,
        [low, high]: [[i32; 3]; 2],
        toward: [f32; 3],
        sides: &Sections<u64>,
        inside: impl Fn([i32; 3]) -> bool,
    ) {
        self.clear(low, high);
        // Away from the sun along each axis, so whatever lights a section is done.
        let along = |axis: usize| {
            let (a, b) = (low[axis], high[axis]);
            (a..=b).map(move |n| if toward[axis] > 0. { a + b - n } else { n })
        };
        for y in along(1) {
            for z in along(2) {
                for x in along(0) {
                    let i = self.at([x, y, z]);
                    if let Some(i) = i.filter(|_| !inside([x, y, z])) {
                        self.entered[i] = OUT;
                    }
                }
            }
        }
        for y in along(1) {
            for z in along(2) {
                for x in along(0) {
                    self.light([x, y, z], toward, sides);
                }
            }
        }
    }
    /// Let light into a section from those before it.
    fn light(&mut self, p: [i32; 3], toward: [f32; 3], sides: &Sections<u64>) {
        let Some(here) = self.at(p).filter(|i| self.entered[*i] != OUT) else {
            return;
        };
        let mut from = 0;
        for (side, &(axis, way)) in SIDES.iter().enumerate() {
            // Only the sides that face the sun. At noon and in the plane that the
            // sun moves in, light runs beside the others and never through.
            if toward[axis].abs() < 1e-5 || (way > 0) != (toward[axis] > 0.) {
                continue;
            }
            let mut before = p;
            before[axis] += way;
            let lit = match self.at(before).map(|i| self.entered[i]) {
                None | Some(OUT) => true,
                Some(0) => false,
                Some(entered) => {
                    let through = sides.get(&before).copied().unwrap_or(OPEN);
                    beyond(through, entered) >> (side ^ 1) & 1 == 1
                }
            };
            from |= u8::from(lit) << side;
        }
        self.entered[here] = from;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BOX: [[i32; 3]; 2] = [[-4, -1, -4], [4, 5, 4]];
    /// Nothing passes, not even back out of the side it came in.
    const SHUT: u64 = 0;
    /// Sight passes between these sides only.
    fn between(pairs: &[(u64, u64)]) -> u64 {
        let one = |a: u64, b: u64| 1 << (a * 6 + b) | 1 << (b * 6 + a);
        pairs.iter().fold(0, |all, &(a, b)| all | one(a, b))
    }
    fn wall(x: i32) -> Sections<u64> {
        let cells = (-1..=5).flat_map(|y| (-4..=4).map(move |z| [x, y, z]));
        cells.map(|p| (p, SHUT)).collect()
    }

    #[test]
    fn a_wall_hides_what_is_behind_it() {
        let mut walk = Walk::default();
        let mut sides = wall(2);
        walk.look(BOX, [0, 1, 0], &sides, |_| true);
        assert!(walk.reached([1, 0, 3]) && walk.reached([2, 0, 0]) && walk.reached([-4, 5, 4]));
        assert!(!walk.reached([3, 1, 0]) && !walk.reached([4, 5, 4]));
        // A tunnel from west to east opens a view, but only straight on: a line
        // that comes through can still go up, never back.
        sides.insert([2, 1, 0], between(&[(4, 5)]));
        walk.look(BOX, [0, 1, 0], &sides, |_| true);
        assert!(walk.reached([3, 1, 0]) && walk.reached([4, 3, 2]));
        // From the side, no line leads in at the west and out at the east.
        sides.insert([2, 1, 0], between(&[(4, 1)]));
        walk.look(BOX, [0, 1, 0], &sides, |_| true);
        assert!(!walk.reached([3, 1, 0]));
        // Inside the wall everything around is open.
        walk.look(BOX, [2, 1, 0], &sides, |_| true);
        assert!(walk.reached([3, 1, 0]) && walk.reached([1, 1, 0]));
    }

    #[test]
    fn lines_never_turn_back() {
        // The way around a wall with one end is only open to those beside it.
        let mut sides = wall(2);
        for y in -1..=5 {
            sides.remove(&[2, y, 4]);
        }
        let mut walk = Walk::default();
        walk.look(BOX, [0, 1, 0], &sides, |_| true);
        assert!(walk.reached([3, 1, 4]) && !walk.reached([3, 1, 0]));
        // Nor through what isn't in the picture.
        walk.look(BOX, [0, 1, 0], &sides, |p| p[2] < 3);
        assert!(!walk.reached([3, 1, 4]) && !walk.reached([0, 1, 3]));
    }

    #[test]
    fn the_sun_stops_at_the_ground() {
        // A floor at height 2. Only what is above it or in the middle matters, so
        // no light comes in from below its edge.
        let floor = (-4..=4).flat_map(|z| (-4..=4).map(move |x| ([x, 2, z], SHUT)));
        let mut sides: Sections<_> = floor.collect();
        let mut walk = Walk::default();
        let sun = [0.01, 0.9, 0.02];
        walk.shine(BOX, sun, &sides, |p| p[1] >= 1);
        assert!(walk.reached([0, 3, 0]) && walk.reached([0, 2, 0]));
        // Where the world ends, light comes in below the floor as well.
        assert!(walk.reached([4, 1, 0]));
        let all: Sections<_> = floor_around(&sides);
        walk.shine(BOX, sun, &all, |p| p[1] >= 1);
        assert!(!walk.reached([1, 1, 1]));
        // A hole lets it through, away from the sun.
        sides = all;
        sides.remove(&[1, 2, 1]);
        walk.shine(BOX, sun, &sides, |p| p[1] >= 1);
        assert!(walk.reached([1, 1, 1]) && walk.reached([0, 1, 1]) && !walk.reached([2, 1, 1]));
        // From straight above it only gets through right below the hole.
        walk.shine(BOX, [0., 1., 0.], &sides, |p| p[1] >= 1);
        assert!(walk.reached([1, 1, 1]) && !walk.reached([0, 1, 1]) && walk.reached([2, 2, 2]));
    }
    /// The same floor with walls down from its edges.
    fn floor_around(floor: &Sections<u64>) -> Sections<u64> {
        let edge = |p: &&[i32; 3]| p[0].abs() == 4 || p[2].abs() == 4;
        let walls = floor.keys().filter(edge).map(|p| ([p[0], 1, p[2]], SHUT));
        floor.iter().map(|(p, s)| (*p, *s)).chain(walls).collect()
    }

    /// The walk may never hide a section that a real line reaches.
    #[test]
    fn it_agrees_with_real_lines() {
        // A world of small sections, 4 blocks wide, filled at random.
        const N: i32 = 4;
        let mut seed = 7_u32;
        let mut random = move || {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 16) as f32 / 65536.
        };
        let mut tried = 0;
        for round in 0..24 {
            let much = 0.35 + (round / 2) as f32 * 0.03;
            let mut full = HashMap::new();
            let blocks = BOX[1][0] * 2 + 1;
            let (low, tall) = (BOX[0].map(|n| n * N), (BOX[1][1] - BOX[0][1] + 1) * N);
            for y in 0..tall {
                for z in 0..blocks * N {
                    for x in 0..blocks * N {
                        full.insert([low[0] + x, low[1] + y, low[2] + z], random() < much);
                    }
                }
            }
            let mut sides = Sections::default();
            for y in BOX[0][1]..=BOX[1][1] {
                for z in BOX[0][2]..=BOX[1][2] {
                    for x in BOX[0][0]..=BOX[1][0] {
                        sides.insert([x, y, z], flood([x, y, z], &full, N));
                    }
                }
            }
            let eye = [0.5 + N as f32 / 2.; 3];
            let cell = |p: [f32; 3]| p.map(|n| n.floor() as i32);
            if full[&cell(eye)] {
                continue;
            }
            tried += 1;
            let (mut walk, mut sun) = (Walk::default(), Walk::default());
            walk.look(BOX, [0; 3], &sides, |_| true);
            // Every other sun is in the plane that the game's sun moves in.
            let light = [[0.31, 0.83, -0.46], [0.6, 0.8, 0.]][round % 2];
            sun.shine(BOX, light, &sides, |_| true);
            let inside = |p: [i32; 3]| full.contains_key(&p);
            for _ in 0..4000 {
                let away = [0; 3].map(|_| random() * 2. - 1.);
                let corner = [0, 1, 2].map(|i| {
                    let whole = (BOX[1][i] - BOX[0][i] + 1) * N;
                    low[i] as f32 + random() * whole as f32
                });
                for (from, by, walk) in [
                    (eye, away, &walk),
                    // Back to where the light came in, then along with it.
                    (back(corner, light, &inside), light.map(|n| -n), &sun),
                ] {
                    // From block to block, through one side at a time.
                    let mut p = cell(from);
                    while inside(p) {
                        let section = p.map(|n| n.div_euclid(N));
                        assert!(walk.reached(section), "{section:?} from {from:?} by {by:?}");
                        if full[&p] {
                            break;
                        }
                        let until = |i: usize| {
                            if by[i] == 0. {
                                return f32::INFINITY;
                            }
                            let edge = p[i] + i32::from(by[i] > 0.);
                            (edge as f32 - from[i]) / by[i]
                        };
                        let first = (0..3).min_by(|a, b| until(*a).total_cmp(&until(*b)));
                        let axis = first.unwrap();
                        p[axis] += if by[axis] > 0. { 1 } else { -1 };
                    }
                }
            }
        }
        assert!(tried > 2);
    }
    fn back(mut p: [f32; 3], light: [f32; 3], inside: &dyn Fn([i32; 3]) -> bool) -> [f32; 3] {
        loop {
            let next = [0, 1, 2].map(|i| p[i] + light[i] * 0.02);
            if !inside(next.map(|n| n.floor() as i32)) {
                return p;
            }
            p = next;
        }
    }
    /// Which sides of a section the air inside connects.
    fn flood(at: [i32; 3], full: &HashMap<[i32; 3], bool>, n: i32) -> u64 {
        let corner = at.map(|v| v * n);
        let mut left: Vec<[i32; 3]> = (0..n * n * n)
            .map(|i| [i % n, i / n % n, i / n / n])
            .filter(|p| !full[&[0, 1, 2].map(|i| corner[i] + p[i])])
            .collect();
        let mut all = 0;
        while let Some(first) = left.pop() {
            let (mut queue, mut touched) = (vec![first], 0_u8);
            while let Some(p) = queue.pop() {
                for (side, &(axis, way)) in SIDES.iter().enumerate() {
                    let mut to = p;
                    to[axis] += way;
                    if !(0..n).contains(&to[axis]) {
                        touched |= 1 << side;
                    } else if let Some(i) = left.iter().position(|q| *q == to) {
                        queue.push(left.swap_remove(i));
                    }
                }
            }
            for a in (0..6).filter(|a| touched >> a & 1 == 1) {
                all |= u64::from(touched) << (a * 6);
            }
        }
        all
    }
}
