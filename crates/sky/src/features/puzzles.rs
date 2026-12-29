//! Puzzles of the Catacombs, and the terminals and devices of its last floor. All of it starts off.
//!
//! How these are solved is mostly from Odin, Copyright (c) 2025 odtheking, under the BSD 3-Clause
//! License in `data/LICENSE-Odin`, and so are their files in `data`.
use super::pre::*;
use crate::rooms::Room;
use serde::Deserialize;
use std::{collections::HashMap, sync::LazyLock};

type Water = HashMap<String, HashMap<String, HashMap<String, HashMap<String, Vec<f64>>>>>;
#[derive(Deserialize)]
struct Spot {
    x: i32,
    y: i32,
    z: i32,
}
#[derive(Deserialize)]
struct Ice {
    identifier: Vec<Vec<Vec<Spot>>>,
    easy: Vec<Vec<Vec<Spot>>>,
}
struct Data {
    boulder: HashMap<String, Vec<[i32; 4]>>,
    beams: Vec<[i32; 6]>,
    ice: Ice,
    quiz: HashMap<String, Vec<String>>,
    water: Water,
}
static DATA: LazyLock<Data> = LazyLock::new(|| {
    fn read<T: for<'a> Deserialize<'a>>(text: &str) -> T {
        serde_json::from_str(text).expect("It is part of the program.")
    }
    Data {
        boulder: read(include_str!("../../data/boulder-solutions.json")),
        beams: read(include_str!("../../data/creeper-beams-solutions.json")),
        ice: read(include_str!("../../data/ice-fill-floors.json")),
        quiz: read(include_str!("../../data/quiz-answers.json")),
        water: read(include_str!("../../data/water-solutions.json")),
    }
});

/// What someone with the reward says, and what someone without it can only say.
const RIGHT: &[&str] = &[
    "The reward is not in my chest!",
    "At least one of them is lying, and the reward is not in *'s chest*",
    "My chest doesn't have the reward. We are all telling the truth*",
    "My chest has the reward and I'm telling the truth!",
    "The reward isn't in any of our chests*",
    "Both of them are telling the truth. Also, * has the reward in their chest*",
];
const LEVERS: [(&str, Cell); 7] = [
    ("coal_block", [20, 61, 10]),
    ("gold_block", [20, 61, 15]),
    ("quartz_block", [20, 61, 20]),
    ("diamond_block", [10, 61, 20]),
    ("emerald_block", [10, 61, 15]),
    ("hardened_clay", [10, 61, 10]),
    ("water", [15, 60, 5]),
];
/// Pads of the maze, four for each of its rooms, and the last two.
const PADS: [[i32; 2]; 30] = [
    [4, 12],
    [4, 6],
    [10, 12],
    [10, 6],
    [4, 20],
    [4, 14],
    [10, 20],
    [10, 14],
    [4, 28],
    [4, 22],
    [10, 28],
    [10, 22],
    [12, 28],
    [12, 22],
    [18, 28],
    [18, 22],
    [20, 28],
    [20, 22],
    [26, 28],
    [26, 22],
    [26, 20],
    [26, 14],
    [20, 20],
    [20, 14],
    [26, 12],
    [26, 6],
    [20, 12],
    [20, 6],
    [15, 14],
    [15, 12],
];
/// How the arrows have to point, in columns from the lowest up. -1 has no arrow.
#[rustfmt::skip]
const ARROWS: [[i8; 25]; 9] = [
    [7, 7, -1, -1, -1, 1, -1, -1, -1, -1, 1, 3, 3, 3, 3, -1, -1, -1, -1, 1, -1, -1, -1, 7, 1],
    [-1, -1, 7, 7, 5, -1, 7, 1, -1, 5, -1, -1, -1, -1, -1, -1, 7, 5, -1, 1, -1, -1, 7, 7, 1],
    [7, 7, -1, -1, -1, 1, -1, -1, -1, -1, 1, 3, -1, 7, 5, -1, -1, -1, -1, 5, -1, -1, -1, 3, 3],
    [5, 3, 3, 3, -1, 5, -1, -1, -1, -1, 7, 7, -1, -1, -1, 1, -1, -1, -1, -1, 1, 3, 3, 3, -1],
    [5, 3, 3, 3, 3, 5, -1, -1, -1, 1, 7, 7, -1, -1, 1, -1, -1, -1, -1, 1, -1, 7, 7, 7, 1],
    [7, 7, 7, 7, -1, 1, -1, -1, -1, -1, 1, 3, 3, 3, 3, -1, -1, -1, -1, 1, -1, 7, 7, 7, 1],
    [-1, -1, -1, -1, -1, 1, -1, 1, -1, 1, 1, -1, 1, -1, 1, 1, -1, 1, -1, 1, -1, -1, -1, -1, -1],
    [-1, -1, -1, -1, -1, 1, 3, 3, 3, 3, -1, -1, -1, -1, 1, 7, 7, 7, 7, 1, -1, -1, -1, -1, -1],
    [-1, -1, -1, -1, -1, -1, 1, -1, 1, -1, 7, 1, 7, 1, 3, 1, -1, 1, -1, 1, -1, -1, -1, -1, -1],
];
/// Where shots land on the device with nine places.
fn shots() -> impl Iterator<Item = Cell> {
    (0..9).map(|i| [68 - i % 3 * 2, 130 - i / 3 * 2, 50])
}

#[derive(Default)]
pub struct Puzzles {
    room: String,
    /// Places in the world with a color, and lines between places.
    spots: Vec<(Cell, u32)>,
    path: Vec<Place>,
    /// Blocks of the boulder room: the one to move and the button for it.
    boxes: Vec<[Cell; 2]>,
    answers: Vec<String>,
    /// How often each lever was used, what has to happen, and when the water began.
    #[allow(clippy::type_complexity)]
    water: Option<(HashMap<String, Vec<f64>>, [usize; 7], Option<f64>)>,
    pads: Vec<Cell>,
    seen: BTreeSet<Cell>,
    last: Place,
    /// Of the device with buttons: what lit up, how many are done, and if it is the first time.
    lights: Vec<Cell>,
    done: usize,
    later: bool,
    lit: f64,
    shot: BTreeSet<Cell>,
    target: Option<Cell>,
    /// Slots of the terminal that is open, in their order, with how often to click them.
    term: Vec<(usize, i32)>,
    opened: Option<(String, f64)>,
    /// Numbers for practice, which one comes next, and when it began.
    game: Option<(Vec<usize>, usize, f64)>,
}
/// Whether this floor's last fight goes on. Its rooms lie on the other side of the map's origin.
pub fn boss(c: &Ctx) -> Option<char> {
    let [x, _, z] = c.seen.me.at;
    (x > -8. && z > -8.)
        .then(|| c.seen.floor().chars().last())
        .flatten()
}
/// Which part of the last floor's fight, by how deep the player is.
pub fn phase(c: &Ctx) -> i32 {
    if boss(c) != Some('7') {
        return 0;
    }
    match c.seen.me.at[1] {
        y if y > 210. => 1,
        y if y > 155. => 2,
        y if y > 100. => 3,
        y if y > 45. => 4,
        _ => 5,
    }
}
/// The shortest way for something that slides until it hits a wall, or out through the gate.
fn slide(
    wall: impl Fn(i32, i32) -> bool,
    from: [i32; 2],
    goal: impl Fn([i32; 2]) -> bool,
) -> Vec<[i32; 2]> {
    let mut back = HashMap::from([(from, from)]);
    let mut open = std::collections::VecDeque::from([from]);
    while let Some(at) = open.pop_front() {
        if goal(at) {
            let mut way = vec![at];
            while back[way.last().unwrap()] != *way.last().unwrap() {
                way.push(back[way.last().unwrap()]);
            }
            way.reverse();
            return way;
        }
        for [dx, dz] in [[1, 0], [-1, 0], [0, 1], [0, -1]] {
            let mut to = at;
            while !wall(to[0] + dx, to[1] + dz) {
                to = [to[0] + dx, to[1] + dz];
                if goal(to) {
                    break;
                }
            }
            back.entry(to).or_insert_with(|| {
                open.push_back(to);
                at
            });
        }
    }
    Vec::new()
}
/// The best place for `me` on a board of nine, where 0 is free, and how good that is.
fn best(board: &mut [u8; 9], turn: u8, me: u8) -> (i32, Option<usize>) {
    const LINES: [[usize; 3]; 8] = [
        [0, 1, 2],
        [3, 4, 5],
        [6, 7, 8],
        [0, 3, 6],
        [1, 4, 7],
        [2, 5, 8],
        [0, 4, 8],
        [2, 4, 6],
    ];
    let left = board.iter().filter(|b| **b == 0).count() as i32;
    for [a, b, c] in LINES {
        if board[a] != 0 && board[a] == board[b] && board[b] == board[c] {
            return (if board[a] == me { 1 + left } else { -1 - left }, None);
        }
    }
    let mut found = (0, None);
    for i in 0..9 {
        if board[i] == 0 {
            board[i] = turn;
            let good = best(board, 3 - turn, me).0;
            board[i] = 0;
            let better = if turn == me {
                good > found.0
            } else {
                good < found.0
            };
            if found.1.is_none() || better {
                found = (good, Some(i));
            }
        }
    }
    found
}
/// What has to be clicked in a terminal: slots in their order, and how often. Below 0 is with the
/// right button.
fn solve(menu: &Menu) -> Option<Vec<(usize, i32)>> {
    let inside = menu.slots.len().saturating_sub(9);
    let all = || {
        menu.all()
            .filter(move |(i, t)| *i < inside && t.kind != "black_stained_glass_pane")
    };
    let red = "red_stained_glass_pane";
    let title = &*menu.title;
    if title == "Correct all the panes!" {
        return Some(
            all()
                .filter(|(_, t)| t.kind == red)
                .map(|(i, _)| (i, 1))
                .collect(),
        );
    }
    if title == "Click in order!" {
        let mut left: Vec<_> = all().filter(|(_, t)| t.kind == red).collect();
        left.sort_by_key(|(_, t)| t.count);
        return Some(left.into_iter().map(|(i, _)| (i, 1)).collect());
    }
    if title == "Change all to same color!" {
        const ORDER: [&str; 5] = ["orange", "yellow", "green", "blue", "red"];
        let of = |t: &Thing| {
            let color = t.kind.strip_suffix("_stained_glass_pane")?;
            ORDER.iter().position(|o| *o == color)
        };
        let panes: Vec<_> = all()
            .filter_map(|(i, t)| Some((i, of(t)? as i32)))
            .collect();
        let ways = (0..5).map(|goal| -> Vec<(usize, i32)> {
            let each = panes.iter().map(|(i, at)| {
                let on = (goal - at).rem_euclid(5);
                (*i, if on > 2 { on - 5 } else { on })
            });
            each.filter(|e| e.1 != 0).collect()
        });
        return ways.min_by_key(|w| w.iter().map(|c| c.1.abs()).sum::<i32>());
    }
    if let Some(l) = like(title, "What starts with: '*'?") {
        let letter = l[0].to_lowercase();
        // These always shine.
        let shine = [
            "experience_bottle",
            "enchanted_golden_apple",
            "nether_star",
            "end_crystal",
            "enchanted_book",
        ];
        let fits = |t: &Thing| {
            t.name.to_lowercase().starts_with(&letter) && (!t.shines || shine.contains(&&*t.kind))
        };
        return Some(
            all()
                .filter(|(_, t)| fits(t))
                .map(|(i, _)| (i, 1))
                .collect(),
        );
    }
    if let Some(l) = like(title, "Select all the * items!") {
        let color = l[0].to_lowercase().replace("silver", "light gray");
        let mut names = vec![&*color];
        names.extend(match &*color {
            "black" => &["ink"][..],
            "blue" => &["lapis"],
            "brown" => &["cocoa"],
            "white" => &["bone", "wool"],
            "green" => &["cactus"],
            "red" => &["rose"],
            "yellow" => &["dandelion"],
            "light gray" => &["silver"],
            _ => &[],
        });
        let fits = |t: &Thing| {
            let name = t.name.to_lowercase();
            !t.shines && names.iter().any(|n| name.starts_with(n))
        };
        return Some(
            all()
                .filter(|(_, t)| fits(t))
                .map(|(i, _)| (i, 1))
                .collect(),
        );
    }
    if title == "Click the button on time!" {
        let column = |kind: &str| all().filter(|(_, t)| t.kind == kind).map(|(i, _)| i).last();
        let goal = column("magenta_stained_glass_pane").map(|i| i % 9);
        let now = column("lime_stained_glass_pane");
        let button =
            column("lime_terracotta").filter(|_| goal.is_some() && now.map(|i| i % 9) == goal);
        return Some(button.map(|i| (i, 1)).into_iter().collect());
    }
    None
}
impl Puzzles {
    fn enter(&mut self, c: &Ctx, room: &Room) {
        let real = |at: Cell| room.real(at);
        let world = c.world;
        match &*room.about.name {
            "Boulder" if c.on("boulder") => {
                let mut key = String::new();
                for z in 0..6 {
                    for x in 0..7 {
                        let Some(at) = real([24 - x * 3, 66, 24 - z * 3]) else {
                            return;
                        };
                        key.push(if world.block(at).none() { '0' } else { '1' });
                    }
                }
                let all = DATA.boulder.get(&key).into_iter().flatten();
                self.boxes = {
                    all.filter_map(|[a, b, x, z]| Some([real([*a, 65, *b])?, real([*x, 65, *z])?]))
                }
                .collect();
            }
            "Ice Fill" if c.on("ice") => {
                let of = |s: &Spot| real([s.x, s.y, s.z]);
                let none = |s: &Spot| of(s).is_some_and(|at| world.block(at).none());
                for (signs, ways) in DATA.ice.identifier.iter().zip(&DATA.ice.easy) {
                    if let Some(i) = signs.iter().position(|s| none(&s[0]) && !none(&s[1])) {
                        let way = ways[i].iter().filter_map(of);
                        self.path.extend(
                            way.map(|[x, y, z]| [x, y, z].map(f64::from))
                                .map(|[x, y, z]| [x + 0.5, y + 0.1, z + 0.5]),
                        );
                    }
                }
            }
            "Teleport Maze" if c.on("maze") => {
                self.pads = PADS
                    .iter()
                    .filter_map(|[x, z]| real([*x, 69, *z]))
                    .collect();
            }
            _ => {}
        }
    }
    /// The board with the numbers of whose sign lies where, and where that is in the world.
    fn board(c: &Ctx, room: &Room) -> Option<([u8; 9], [Cell; 9])> {
        let mut board = [0; 9];
        let mut at = [[0; 3]; 9];
        for i in 0..9 {
            at[i as usize] = room.real([8, 72 - i / 3, 17 - i % 3])?;
        }
        for frame in c
            .seen
            .beings
            .iter()
            .filter(|b| b.kind.ends_with("item_frame"))
        {
            let place = cell(frame.at);
            if let Some(i) = at.iter().position(|a| *a == place) {
                board[i] = match frame.ink {
                    114 => 1,
                    33 => 2,
                    _ => 0,
                };
            }
        }
        Some((board, at))
    }
    fn blazes<'a>(&self, c: &'a Ctx, low: bool) -> Vec<&'a Being> {
        let mut all: Vec<_> = { c.seen.beings.iter() }
            .filter(|b| b.name.contains("Blaze") && b.name.ends_with('❤'))
            .filter_map(|b| Some((text::pair(&b.name)?[1], b)))
            .collect();
        all.sort_by(|a, b| a.0.total_cmp(&b.0));
        if low {
            all.reverse();
        }
        all.into_iter().map(|a| a.1).collect()
    }
    /// The player was put on another pad.
    fn jumped(&mut self, me: &Me) {
        let near = |p: &Cell| {
            (f64::from(p[0]) + 0.5 - me.at[0]).abs() < 2.
                && (f64::from(p[2]) + 0.5 - me.at[2]).abs() < 2.
        };
        self.seen.extend(self.pads.iter().copied().filter(near));
        let was = |p: Place, q: &Cell| {
            (f64::from(q[0]) + 0.5 - p[0]).abs() < 2. && (f64::from(q[2]) + 0.5 - p[2]).abs() < 2.
        };
        let last = self.last;
        self.seen
            .extend(self.pads.iter().copied().filter(|p| was(last, p)));
        // The way out is where the player looks after each jump.
        let ahead = me.ahead();
        let len = ahead[0].hypot(ahead[2]).max(1e-6);
        let on = |p: &Cell| {
            let [x, z] = [
                f64::from(p[0]) + 0.5 - me.at[0],
                f64::from(p[2]) + 0.5 - me.at[2],
            ];
            let along = (x * ahead[0] + z * ahead[2]) / len;
            let beside = (x * ahead[2] - z * ahead[0]).abs() / len;
            (0. ..32.).contains(&along) && beside < 1.4
        };
        let left: Vec<Cell> = if self.spots.is_empty() {
            self.pads.clone()
        } else {
            self.spots.iter().map(|s| s.0).collect()
        };
        let still: Vec<_> = left
            .into_iter()
            .filter(|p| !self.seen.contains(p) && on(p))
            .collect();
        let color = if still.len() == 1 { GOOD } else { WARN };
        self.spots = still.into_iter().map(|p| (p, color)).collect();
    }
    fn water(&mut self, c: &Ctx, room: &Room) {
        let name = |at| {
            room.real(at)
                .map(|at| c.world.block(at).name)
                .unwrap_or_default()
        };
        if self.water.is_none() {
            let wool: String = (0..5)
                .filter(|i| !matches!(&*name([15, 56, 19 - i]), "" | "air" | "cave_air"))
                .map(|i| i.to_string())
                .collect();
            let kind = if name([14, 77, 27]) == "terracotta" {
                "0"
            } else if name([16, 78, 27]) == "emerald_block" {
                "1"
            } else if name([14, 78, 27]) == "diamond_block" {
                "2"
            } else if name([14, 78, 27]) == "quartz_block" {
                "3"
            } else {
                return;
            };
            let way = DATA.water["true"].get(kind).and_then(|k| k.get(&wool));
            self.water = way.map(|w| (w.clone(), [0; 7], None));
        }
    }
    fn waters(&self, c: &mut Ctx, room: &Room) {
        let Some((way, used, from)) = &self.water else {
            return;
        };
        let mut next: Option<(f64, Cell)> = None;
        for (i, (name, at)) in LEVERS.iter().enumerate() {
            let Some(at) = room.real(*at) else {
                return;
            };
            for (n, time) in way
                .get(*name)
                .into_iter()
                .flatten()
                .enumerate()
                .skip(used[i])
            {
                let left = from.map_or(*time, |f| f + time - c.now);
                let [x, y, z] = middle(at);
                let up = y + 1. + 0.5 * n as f64;
                let now = left <= 0.;
                // The water comes last of what is done at the start.
                let order = if now && *name == "water" { 0.01 } else { left };
                if next.is_none_or(|n| order < n.0) {
                    next = Some((order, at));
                }
                c.label(
                    [x, up, z],
                    if now {
                        "Now".into()
                    } else {
                        format!("{left:.1}")
                    },
                    if now { GOOD } else { WARN },
                );
            }
        }
        if let Some((_, at)) = next {
            c.cube(at, GOOD, true);
        }
    }
    fn devices(&mut self, c: &mut Ctx) {
        let seen = c.seen;
        if c.on("lights") {
            if !self.later && c.now - self.lit > 0.6 && !self.lights.is_empty() {
                let grid = (0..16).map(|i| [110, 120 + i / 4, 92 + i % 4]);
                if grid
                    .filter(|at| c.world.block(*at).name == "stone_button")
                    .count()
                    > 8
                {
                    self.later = true;
                }
            }
            for (i, [x, y, z]) in self.lights.iter().skip(self.done).enumerate() {
                let [x, y, z] = [*x, *y, *z].map(f64::from);
                let color = [GOOD, WARN, BAD][i.min(2)];
                c.mark(
                    Shape::Cube(
                        [[x - 0.15, y + 0.37, z + 0.3], [x + 0.05, y + 0.63, z + 0.7]],
                        0.6,
                    ),
                    color,
                    false,
                );
            }
        }
        if c.on("arrows") && far(seen.me.at, [0., 120., 77.]) < 14. {
            let mut now = [-1i8; 25];
            for frame in seen
                .beings
                .iter()
                .filter(|b| b.kind.ends_with("item_frame"))
            {
                let [x, y, z] = cell(frame.at);
                let i = (y - 120) + (z - 75) * 5;
                let arrow = frame.gear.iter().any(|t| t.kind == "arrow");
                if x == -2 && (0..5).contains(&(y - 120)) && (0..25).contains(&i) && arrow {
                    now[i as usize] = frame.turn as i8;
                }
            }
            let fits =
                |way: &&[i8; 25]| way.iter().zip(&now).all(|(a, b)| (*a == -1) == (*b == -1));
            if let Some(way) = ARROWS.iter().find(fits) {
                for (i, (to, is)) in way.iter().zip(now).enumerate() {
                    let left = (to - is).rem_euclid(8);
                    if left > 0 {
                        let i = i as i32;
                        let color = if left < 3 { GOOD } else { WARN };
                        c.label(
                            middle([-2, 120 + i % 5, 75 + i / 5]),
                            left.to_string(),
                            color,
                        );
                    }
                }
            }
        }
        if c.on("shots") {
            for at in &self.shot {
                c.cube(*at, BAD, false);
            }
            if let Some(at) = self.target {
                c.cube(at, GOOD, false);
            }
        }
    }
}
impl Feature for Puzzles {
    fn id(&self) -> &'static str {
        "sky_puzzles"
    }
    fn arrived(&mut self, _: &mut Ctx) {
        *self = Self::default();
    }
    fn tick(&mut self, c: &mut Ctx) {
        let seen = c.seen;
        if seen.menu.is_none() {
            self.opened = None;
            self.term.clear();
        }
        if seen.floor().is_empty() {
            return;
        }
        if phase(c) == 3 {
            self.devices(c);
            return;
        }
        let rooms = c.rooms;
        // It is only known how a room is turned once its corner was seen.
        let Some(room) = rooms.room().filter(|r| r.real([0; 3]).is_some()) else {
            return;
        };
        let name = &*room.about.name;
        if self.room != name {
            self.room = name.into();
            self.spots.clear();
            self.path.clear();
            self.boxes.clear();
            self.pads.clear();
            self.enter(c, room);
        }
        for [at, _] in self.boxes.clone().iter().take(1) {
            c.cube(*at, GOOD, false);
        }
        for (at, color) in self.spots.clone() {
            c.cube(at, color, true);
        }
        if !self.path.is_empty() {
            c.mark(Shape::Path(self.path.clone()), GOOD, true);
        }
        match name {
            "Creeper Beams" if c.on("beams") => {
                const COLORS: [u32; 6] = [GOOD, BAD, PURPLE, BLUE, WARN, WHITE];
                let mut n = 0;
                for [x, y, z, a, b, d] in &DATA.beams {
                    let two =
                        [[*x, *y, *z], [*a, *b, *d]].map(|at| room.real(at).unwrap_or_default());
                    if two
                        .iter()
                        .all(|at| c.world.block(*at).name == "sea_lantern")
                    {
                        let color = COLORS[n % 6];
                        n += 1;
                        two.iter().for_each(|at| c.cube(*at, color, false));
                        c.mark(Shape::Path(two.map(middle).to_vec()), color, true);
                    }
                }
            }
            "Lower Blaze" | "Higher Blaze" if c.on("blaze") => {
                let all: Vec<(u32, Place)> = self
                    .blazes(c, name == "Lower Blaze")
                    .iter()
                    .map(|b| (b.id, b.at))
                    .collect();
                for (i, (_, [x, y, z])) in all.iter().enumerate() {
                    let color = [GOOD, WARN, BAD, GRAY][i.min(3)];
                    let low = [x - 0.6, y - 2., z - 0.6];
                    c.mark(
                        Shape::Cube([low, [x + 0.6, *y, z + 0.6]], 0.2),
                        color,
                        false,
                    );
                }
                if let [a, b, ..] = &*all {
                    c.mark(
                        Shape::Path([a, b].map(|p| [p.1[0], p.1[1] - 1., p.1[2]]).to_vec()),
                        WARN,
                        false,
                    );
                }
            }
            "Tic Tac Toe" if c.on("tictactoe") => {
                if let Some((mut board, at)) = Self::board(c, room) {
                    let n = board.iter().filter(|b| **b != 0).count();
                    // The room begins, so it is the player's turn after an odd number.
                    if n % 2 == 1
                        && let (_, Some(i)) = best(&mut board, 2, 2)
                    {
                        c.cube(at[i], GOOD, false);
                    }
                }
            }
            "Water Board" if c.on("water") => {
                self.water(c, room);
                self.waters(c, room);
            }
            "Ice Path" if c.on("path") => {
                let fish = seen.beings.iter().find(|b| b.kind == "silverfish");
                let from = fish.and_then(|f| room.within(cell(f.at)));
                if let Some([x, y, z]) = from {
                    let wall = |x, z| {
                        let inside = (7..=23).contains(&x) && (8..=24).contains(&z);
                        !inside
                            || room
                                .real([x, y, z])
                                .is_none_or(|at| !c.world.block(at).none())
                    };
                    let way = slide(wall, [x, z], |[x, z]| z == 24 && (14..=16).contains(&x));
                    let way = way
                        .iter()
                        .filter_map(|[x, z]| Some(middle(room.real([*x, y, *z])?)));
                    let way: Vec<Place> = way.collect();
                    c.mark(Shape::Path(way), GOOD, true);
                }
            }
            "Teleport Maze" if c.on("maze") => {
                for at in &self.seen {
                    c.cube(*at, BAD, false);
                }
                let me = &seen.me;
                if far(self.last, me.at) > 2.
                    && self.last != [0.; 3]
                    && (me.at[1] - 69.5).abs() < 0.6
                {
                    self.jumped(me);
                }
            }
            _ => {}
        }
        self.last = seen.me.at;
    }
    fn hear(&mut self, c: &mut Ctx, event: &Event) {
        if c.seen.floor().is_empty() {
            return;
        }
        let rooms = c.rooms;
        match event {
            Event::Use {
                block: Some(at), ..
            } => {
                self.boxes.retain(|b| b[1] != *at);
                if let (Some((_, used, from)), Some(room)) = (&mut self.water, rooms.room())
                    && let Some(i) = LEVERS.iter().position(|l| room.real(l.1) == Some(*at))
                {
                    used[i] += 1;
                    if i == 6 && from.is_none() {
                        *from = Some(c.now);
                    }
                }
            }
            Event::Changed { at, from, to } if phase(c) == 3 => {
                let [x, y, z] = *at;
                let pressed = to.name == "stone_button" && to.is("powered=true");
                if *at == [110, 121, 91] && pressed {
                    self.lights.clear();
                    (self.done, self.later) = (0, false);
                }
                let here = (120..=123).contains(&y) && (92..=95).contains(&z);
                if here
                    && x == 111
                    && to.name == "obsidian"
                    && from.name == "sea_lantern"
                    && !self.lights.contains(at)
                {
                    self.lights.push(*at);
                    self.lit = c.now;
                    // The first round shows some of them in another order.
                    if !self.later && self.lights.len() == 2 {
                        self.lights.reverse();
                    } else if !self.later && self.lights.len() == 3 {
                        self.lights.remove(1);
                    }
                }
                if here && x == 110 && pressed {
                    self.done = self
                        .lights
                        .iter()
                        .position(|l| *l == [x + 1, y, z])
                        .map_or(0, |i| i + 1);
                    if self.done >= self.lights.len() {
                        self.lights.clear();
                        (self.done, self.later) = (0, true);
                    }
                }
                if shots().any(|s| s == *at) {
                    if to.name == "emerald_block" {
                        self.shot.remove(at);
                        self.target = Some(*at);
                    } else if from.name == "emerald_block" {
                        self.shot.insert(*at);
                        self.target = self.target.filter(|t| t != at);
                    }
                }
            }
            _ => {}
        }
    }
    fn chat(&mut self, c: &mut Ctx, text: &str) {
        if c.seen.floor().is_empty() {
            return;
        }
        let rooms = c.rooms;
        let room = rooms.room();
        if let Some(l) = like(text, "[NPC] *: *")
            && self.room == "Three Weirdos"
            && c.on("weirdos")
            && let Some(room) = room
            && let Some(who) = c.seen.beings.iter().find(|b| b.name == l[0])
            && let Some([x, y, z]) = room.within([cell(who.at)[0], 69, cell(who.at)[2]])
            && let Some(chest) = room.real([x + 1, y, z])
        {
            let right = RIGHT.iter().any(|r| is(l[1], r));
            self.spots.push((chest, if right { GOOD } else { BAD }));
            if right {
                c.alert(l[0], GOOD);
            }
        }
        if !c.on("quiz") {
            return;
        }
        if text.starts_with("[STATUE] Oruo the Omniscient: ") && text.contains("answered") {
            self.spots.clear();
        }
        if text == "What SkyBlock year is it?" {
            let year = ((c.seen.clock - 1_560_276_000.) / 446_400.) as i64 + 1;
            self.answers = vec![format!("Year {year}")];
        } else if let Some((_, all)) = DATA.quiz.iter().find(|(q, _)| text.contains(&**q)) {
            self.answers = all.clone();
        } else if let Some(i) = text
            .chars()
            .next()
            .and_then(|s| ['ⓐ', 'ⓑ', 'ⓒ'].iter().position(|c| *c == s))
            && self.answers.iter().any(|a| text.ends_with(&**a))
            && let Some(at) = room.and_then(|r| r.real([[20, 69, 6], [15, 69, 9], [10, 69, 6]][i]))
        {
            self.spots.push((at, GOOD));
        }
    }
    fn menu(&mut self, c: &mut Ctx, menu: &Menu) {
        if !c.on("terminals") {
            return;
        }
        let Some(all) = solve(menu) else {
            return;
        };
        if self.opened.is_none() {
            self.opened = Some((menu.title.clone(), c.now));
        }
        let numbers = menu.title == "Click in order!";
        for (n, (slot, times)) in all.iter().enumerate() {
            let color = if numbers {
                [GOOD, WARN, BAD, GRAY][n.min(3)]
            } else if *times < 0 {
                BLUE
            } else {
                GOOD
            };
            c.paint(MENU + slot, color);
            if *times != 1 {
                c.slot(MENU + slot).text = times.to_string();
            }
        }
        self.term = all;
    }
    fn click(&mut self, c: &mut Ctx, press: &Press) -> bool {
        if self.term.is_empty() || !c.on("stop") {
            return false;
        }
        let slot = press.slot.map(|s| s.wrapping_sub(MENU));
        let ordered = self
            .opened
            .as_ref()
            .is_some_and(|o| o.0 == "Click in order!");
        let fits = |t: &(usize, i32)| Some(t.0) == slot && (press.how == How::Right) == (t.1 < 0);
        let good = if ordered {
            self.term.first().is_some_and(fits)
        } else {
            self.term.iter().any(fits)
        };
        !good
    }
    fn screen(&mut self, c: &mut Ctx, out: &mut Vec<Row>) {
        out.push(Row::Note(
            "Practice for the terminal with numbers: click them from 1 to 14.".into(),
        ));
        if let Some(best) = c.kept()["best"].as_f64() {
            row(out, "Best time", format!("{best:.2} s"));
        }
        if let Some(last) = c.kept()["last"].as_f64() {
            row(out, "Last time", format!("{last:.2} s"));
        }
        match &self.game {
            Some((all, next, _)) => {
                for n in all.iter().filter(|n| *n >= next) {
                    button(out, &n.to_string());
                }
            }
            None => button(out, "Start"),
        }
    }
    fn press(&mut self, c: &mut Ctx, button: &str, _: &str) {
        if button == "Start" {
            // Mixed by the time, which nobody can guess.
            let mut seed = (c.now * 1000.) as usize;
            let mut all: Vec<usize> = (1..=14).collect();
            for i in (1..14).rev() {
                seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
                all.swap(i, (seed >> 8) % (i + 1));
            }
            self.game = Some((all, 1, c.now));
        } else if let Some((_, next, from)) = &mut self.game
            && button.parse() == Ok(*next)
        {
            *next += 1;
            if *next == 15 {
                let took = c.now - *from;
                self.game = None;
                let best = c.kept()["best"].as_f64().map_or(took, |b| b.min(took));
                c.kept_map().insert("best".into(), best.into());
                c.kept_map().insert("last".into(), took.into());
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::*;

    #[test]
    fn terminals_are_solved_and_wrong_clicks_stopped() {
        let pane = |color: &str, n: i32| Thing {
            kind: format!("{color}_stained_glass_pane"),
            count: n,
            ..thing("", json!({}), &[])
        };
        let mut t = Try::new(&["sky_puzzles"]);
        t.set("sky_puzzles", "terminals", json!(true))
            .set("sky_puzzles", "stop", json!(true));
        t.menu(
            "Click in order!",
            36,
            &[
                (10, pane("red", 3)),
                (11, pane("red", 2)),
                (12, pane("lime", 1)),
            ],
        );
        assert!(t.press(Some(MENU + 10), How::Left, None), "2 comes first");
        assert!(!t.press(Some(MENU + 11), How::Left, None));
        let colors = Menu {
            title: "Change all to same color!".into(),
            slots: { ["orange", "orange", "yellow", "red"].iter() }
                .map(|k| Some(std::sync::Arc::new(pane(k, 1))))
                .chain((0..41).map(|_| None))
                .collect(),
        };
        assert_eq!(solve(&colors), Some(vec![(2, -1), (3, 1)]));
    }
    #[test]
    fn a_board_is_never_lost() {
        // Two in a row have to be stopped.
        assert_eq!(best(&mut [1, 1, 0, 0, 2, 0, 0, 0, 0], 2, 2).1, Some(2));
        // And a win is taken before that.
        assert_eq!(best(&mut [1, 1, 0, 2, 2, 0, 1, 0, 0], 2, 2).1, Some(5));
    }
    #[test]
    fn things_slide_until_a_wall() {
        let walls = [[3, 0], [2, 3]];
        let wall = |x: i32, z: i32| {
            !(0..5).contains(&x) || !(0..5).contains(&z) || walls.contains(&[x, z])
        };
        assert_eq!(
            slide(wall, [0, 0], |p| p == [2, 2]),
            [[0, 0], [2, 0], [2, 2]]
        );
        assert_eq!(
            slide(|_, _| true, [0, 0], |p| p == [2, 2]),
            Vec::<[i32; 2]>::new()
        );
    }
    #[test]
    fn the_files_can_be_read() {
        assert!(DATA.boulder.len() > 3 && DATA.quiz.len() > 30 && DATA.water["true"].len() == 4);
        assert_eq!(DATA.ice.easy.len(), 3);
    }
}
