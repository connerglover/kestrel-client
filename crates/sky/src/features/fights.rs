//! Fights at the end of each floor of the Catacombs, and the room of the Watcher.
//!
//! Places and times are from Odin, Copyright (c) 2025 odtheking, under the BSD 3-Clause License
//! in `data/LICENSE-Odin`.
use super::{
    pre::*,
    puzzles::{boss, phase},
};

#[derive(Default)]
pub struct Fights {
    /// Something that comes, its name, and when.
    soon: Vec<(&'static str, f64)>,
    /// Something that comes again and again: since when, and after how many seconds.
    beats: Vec<(&'static str, f64, f64)>,
    pots: Vec<(Cell, f64)>,
    /// Dragons that hatch.
    eggs: Vec<(usize, f64)>,
    /// Heads that fly to where a creature will stand: from where, since when, and where now.
    heads: BTreeMap<u32, (Place, f64, Place)>,
    /// The Watcher's first four take longer.
    moves: bool,
    livid: String,
    lit: usize,
    bear: bool,
}
const DRAGONS: [(&str, [f64; 2], u32); 5] = [
    ("Red", [27., 59.], BAD),
    ("Orange", [85., 56.], WARN),
    ("Green", [26., 94.], GOOD),
    ("Blue", [85., 94.], BLUE),
    ("Purple", [56., 125.], PURPLE),
];
const RELICS: [(&str, Cell, u32); 5] = [
    ("GREEN", [49, 7, 44], GOOD),
    ("PURPLE", [54, 7, 41], PURPLE),
    ("BLUE", [59, 7, 44], BLUE),
    ("ORANGE", [57, 7, 42], WARN),
    ("RED", [51, 7, 42], BAD),
];
const LIVIDS: [(&str, &str); 9] = [
    ("white", "Vendetta"),
    ("magenta", "Crossed"),
    ("yellow", "Arcade"),
    ("lime", "Smile"),
    ("gray", "Doctor"),
    ("purple", "Purple"),
    ("blue", "Scream"),
    ("green", "Frog"),
    ("red", "Hockey"),
];
/// The ring of blocks that lights up until the Spirit Bear comes.
const RING: [[i32; 2]; 25] = [
    [-3, 33],
    [-9, 31],
    [-16, 26],
    [-20, 20],
    [-23, 13],
    [-24, 6],
    [-24, 0],
    [-22, -7],
    [-18, -13],
    [-12, -19],
    [-5, -22],
    [1, -24],
    [8, -24],
    [14, -23],
    [21, -19],
    [27, -14],
    [31, -8],
    [33, -1],
    [34, 5],
    [33, 12],
    [31, 19],
    [27, 25],
    [20, 30],
    [14, 33],
    [7, 34],
];
const RING_HARD: [[i32; 2]; 30] = [
    [-2, 33],
    [-7, 32],
    [-13, 28],
    [-17, 24],
    [-21, 18],
    [-23, 13],
    [-24, 7],
    [-24, 2],
    [-23, -4],
    [-21, -9],
    [-17, -14],
    [-12, -19],
    [-6, -22],
    [-1, -23],
    [5, -24],
    [10, -24],
    [16, -22],
    [21, -19],
    [27, -15],
    [30, -10],
    [32, -5],
    [34, 1],
    [34, 7],
    [33, 12],
    [31, 18],
    [28, 23],
    [23, 28],
    [18, 31],
    [12, 33],
    [7, 34],
];
impl Fights {
    fn soon(&mut self, c: &Ctx, what: &'static str, seconds: f64) {
        self.soon.retain(|s| s.0 != what);
        self.soon.push((what, c.now + seconds));
    }
    fn blood(&mut self, c: &mut Ctx) {
        let seen = c.seen;
        let here = c.rooms.room().is_some_and(|r| r.about.kind == "BLOOD");
        let head = |b: &Being| b.gear.iter().any(|t| t.kind == "player_head");
        let watcher = { seen.beings.iter() }
            .find(|b| b.kind == "zombie" && head(b))
            .filter(|_| here);
        let Some(watcher) = watcher else {
            self.heads.clear();
            return;
        };
        self.heads.retain(|id, _| seen.being(*id).is_some());
        for b in &seen.beings {
            if b.kind != "armor_stand" || !head(b) || far(b.at, watcher.at) > 20. {
                continue;
            }
            let (from, since, last) = self.heads.entry(b.id).or_insert((b.at, c.now, b.at));
            // One that stands still is waiting or is part of the room.
            if far(*from, b.at) < 0.1 {
                (*since, *last) = (c.now, b.at);
                continue;
            }
            *last = b.at;
            let len = far(*from, b.at);
            let whole = if self.moves { 11.9 } else { 16.1 };
            let [x, y, z] = [0, 1, 2].map(|i| from[i] + (b.at[i] - from[i]) / len * whole);
            let left = if self.moves { 1.94 } else { 3.94 } - (c.now - *since);
            if left > -0.5 {
                let color = if left > seen.ping / 1000. + 0.1 {
                    WARN
                } else {
                    GOOD
                };
                c.mark(
                    Shape::Cube(
                        [[x - 0.5, y + 1.5, z - 0.5], [x + 0.5, y + 2.5, z + 0.5]],
                        0.2,
                    ),
                    color,
                    false,
                );
                c.label([x, y + 3., z], format!("{:.1}", left.max(0.)), color);
            }
        }
    }
}
impl Feature for Fights {
    fn id(&self) -> &'static str {
        "sky_fights"
    }
    fn arrived(&mut self, _: &mut Ctx) {
        *self = Self::default();
    }
    fn tick(&mut self, c: &mut Ctx) {
        let seen = c.seen;
        if seen.floor().is_empty() {
            return;
        }
        self.soon.retain(|s| s.1 > c.now);
        let hard = seen.floor().starts_with('M');
        let Some(floor) = boss(c) else {
            if c.on("blood") {
                self.blood(c);
            }
            return;
        };
        let depth = phase(c);
        match floor {
            '3' if c.on("guardians") => {
                for b in seen.beings.iter().filter(|b| b.kind.ends_with("guardian")) {
                    c.around(b, WARN);
                    let [x, y, z] = b.at;
                    c.label([x, y + 2.5, z], short(b.health.into()), WHITE);
                }
            }
            '4' if c.on("bear") => {
                let ring: &[[i32; 2]] = if hard { &RING_HARD } else { &RING };
                let lit = |[x, z]: &&[i32; 2]| c.world.block([*x, 77, *z]).name == "sea_lantern";
                self.lit = ring.iter().filter(lit).count();
                let full = self.lit == ring.len();
                if full && !self.bear {
                    self.soon(c, "Spirit Bear", 3.4);
                }
                self.bear = full;
                for b in seen
                    .beings
                    .iter()
                    .filter(|b| b.name.contains("Spirit Bow") || b.name.contains("Spirit Bear"))
                {
                    c.label(b.middle(), b.name.clone(), PURPLE);
                    if b.name.contains("Bow") {
                        c.alert_every(20., "Pick up the Spirit Bow", PURPLE);
                    }
                }
            }
            '5' if c.on("livid") => {
                let wool = c.world.block([5, 108, 43]).name;
                let who = LIVIDS
                    .iter()
                    .find(|l| wool.strip_suffix("_wool") == Some(l.0));
                if let Some((_, name)) = who {
                    self.livid = format!("{name} Livid");
                }
                for b in seen
                    .beings
                    .iter()
                    .filter(|b| b.player() && b.name == self.livid)
                {
                    c.around(b, GOOD);
                    let [x, y, z] = b.at;
                    c.label([x, y + 2.3, z], "Livid", GOOD);
                }
            }
            '6' => {
                self.pots.retain(|p| p.1 > c.now);
                for (at, until) in &self.pots {
                    let left = until - c.now;
                    let color = if left < 2. { BAD } else { WARN };
                    c.label(middle(*at), format!("{left:.1}"), color);
                }
                if c.on("giants") {
                    for b in seen.beings.iter().filter(|b| b.kind == "giant") {
                        let [x, y, z] = b.at;
                        c.label([x, y + 13., z], short(b.health.into()), BAD);
                    }
                }
            }
            '7' if depth == 1 && c.on("crystals") => {
                for b in seen.beings.iter().filter(|b| b.kind == "end_crystal") {
                    c.around(b, BLUE);
                }
            }
            '7' if depth == 5 => {
                if c.on("relics") {
                    let mut bag = seen.bag.iter().take(9).flatten();
                    let held = bag
                        .find_map(|t| t.plain_id().strip_suffix("_KING_RELIC").map(String::from));
                    if let Some((_, at, color)) =
                        RELICS.iter().find(|r| held.as_deref() == Some(r.0))
                    {
                        c.place(*at, "Relic", *color);
                    }
                }
                if c.on("dragons") {
                    self.eggs.retain(|e| e.1 > c.now);
                    for (i, until) in &self.eggs {
                        let (name, [x, z], color) = DRAGONS[*i];
                        c.label([x, 18., z], format!("{name} {:.1}", until - c.now), color);
                    }
                    for b in seen
                        .beings
                        .iter()
                        .filter(|b| b.kind == "ender_dragon" && b.health > 0.)
                    {
                        c.label(b.middle(), short(b.health.into()), WHITE);
                    }
                }
            }
            _ => {}
        }
    }
    fn hear(&mut self, c: &mut Ctx, event: &Event) {
        match event {
            Event::Changed { at, to, .. }
                if boss(c) == Some('6') && to.name.starts_with("potted_")
                    || matches!(event, Event::Changed { to, .. } if to.name == "flower_pot") =>
            {
                let hard = c.seen.floor().starts_with('M');
                if boss(c) == Some('6')
                    && c.on("terracotta")
                    && !self.pots.iter().any(|p| p.0 == *at)
                {
                    self.pots.push((*at, c.now + if hard { 12. } else { 15. }));
                }
            }
            Event::Particle {
                kind,
                at,
                count: 20,
                speed,
                spread,
            } if kind == "flame" && phase(c) == 5 && c.on("dragons") => {
                let near = |d: &(&str, [f64; 2], u32)| {
                    (d.1[0] - at[0]).abs() <= 3.5 && (d.1[1] - at[2]).abs() <= 3.5
                };
                if at[1] == 19.
                    && *speed == 0.
                    && *spread == [2., 3., 2.]
                    && let Some(i) = DRAGONS.iter().position(near)
                    && !self.eggs.iter().any(|e| e.0 == i)
                {
                    self.eggs.push((i, c.now + 5.));
                    c.alert(format!("{} dragon", DRAGONS[i].0), DRAGONS[i].2);
                }
            }
            _ => {}
        }
    }
    fn chat(&mut self, c: &mut Ctx, text: &str) {
        let Some(said) = text.strip_prefix("[BOSS] ") else {
            if text == "The Core entrance is opening!" {
                self.beats.clear();
                self.soon.clear();
            }
            if is(text, "*/2 Energy Crystals are now active!") && c.on("crystals") {
                c.alert(text, BLUE);
            }
            return;
        };
        if c.on("blood") {
            if said == "The Watcher: Let's see how you can handle this." {
                self.moves = true;
            }
            const HELLO: &[&str] = &[
                "Congratulations, you made it through the Entrance.",
                "Ah, you've finally arrived.",
                "Ah, we meet again...",
                "So you made it this far... interesting.",
                "You've managed to scratch and claw your way here, eh?",
                "I'm starting to get tired of seeing you around here...",
                "Oh.. hello?",
                "Things feel a little more roomy now, eh?",
            ];
            if said
                .strip_prefix("The Watcher: ")
                .is_some_and(|s| HELLO.contains(&s))
            {
                self.soon(c, "The Watcher moves", 20.5);
            }
        }
        if !c.on("times") {
            return;
        }
        match said {
            "The Professor: Oh? You found my Guardians' one weakness?" => {
                self.soon(c, "Fire Freeze now", 8.);
                self.soon(c, "Fire Freeze", 3.);
            }
            "Livid: Welcome, you've arrived right on time. I am Livid, the Master of Shadows." => {
                self.soon(c, "Livid can be hurt", 17.);
            }
            "Storm: Pathetic Maxor, just like expected." => {
                self.beats = vec![("Pad", c.now, 1.)];
                self.soon(c, "Lightning", 26.);
            }
            "Storm: ENERGY HEED MY CALL!" | "Storm: THUNDER LET ME BE YOUR CATALYST!" => {
                self.soon(c, "Purple pillar", 2.75);
            }
            "Storm: I should have known that I stood no chance." => {
                self.beats.clear();
                self.soon(c, "Goldor", 3.2);
            }
            "Goldor: Who dares trespass into my domain?" => {
                self.beats = vec![("Goldor hits", c.now, 3.)]
            }
            _ => {}
        }
    }
    fn rows(&mut self, c: &mut Ctx, out: &mut Vec<Row>) {
        for (what, at) in &self.soon {
            let left = at - c.now;
            let tint = if left < 1.5 { WARN_ROW } else { None };
            tinted(out, tint, what, format!("{:.1} s", left.max(0.)));
        }
        for (what, from, every) in &self.beats {
            let left = every - (c.now - from).rem_euclid(*every);
            row(out, what, format!("{left:.1} s"));
        }
        if boss(c) == Some('4') && self.lit > 0 && c.on("bear") {
            let most = if c.seen.floor().starts_with('M') {
                30
            } else {
                25
            };
            row(out, "Spirit Bear", format!("{}/{most}", self.lit));
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::{live::Text, tests::*};

    #[test]
    fn the_right_livid_and_the_dragons_are_told() {
        let mut t = Try::new(&["sky_fights"]);
        for s in ["livid", "dragons", "times"] {
            t.set("sky_fights", s, json!(true));
        }
        t.sky.seen().sky.floor = Text::new("F5");
        t.sky.seen().me.at = [5., 100., 40.];
        t.world.0.insert([5, 108, 43], block("green_wool"));
        t.sky.seen().beings = vec![
            being(1, "player", "Frog Livid", [3., 100., 40.]),
            being(2, "player", "Smile Livid", [9., 100., 40.]),
        ];
        assert_eq!(t.tick().labels(), ["Livid"]);
        assert!(
            t.sky
                .shown()
                .marks
                .iter()
                .any(|m| m.shape == Shape::Around(1, 0.15))
        );
        t.sky.seen().beings.clear();
        t.sky.seen().sky.floor = Text::new("M7");
        t.sky.seen().me.at = [50., 20., 80.];
        t.hear(Event::Particle {
            kind: "flame".into(),
            at: [27., 19., 59.],
            count: 20,
            speed: 0.,
            spread: [2., 3., 2.],
        });
        assert_eq!(t.alerts(), ["Red dragon"]);
        assert_eq!(t.tick().labels(), ["Red 5.0"]);
        t.chat("[BOSS] Storm: Pathetic Maxor, just like expected.");
        assert!(
            t.wait(1.)
                .rows("sky_fights")
                .contains(&"Lightning: 25.0 s".to_string()),
            "{:?}",
            t.rows("sky_fights")
        );
    }
}
