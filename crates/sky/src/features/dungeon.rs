//! A run through a dungeon, from the first door to the last chest.
use super::pre::*;

#[derive(Default)]
pub struct Dungeon {
    /// When the run began, and when each part ended.
    from: Option<f64>,
    splits: Vec<(String, f64)>,
    best: Vec<String>,
    blessings: BTreeMap<String, i32>,
    milestone: String,
    mimic: bool,
    prince: bool,
    /// When the next run can start.
    wait: f64,
    warned: bool,
    /// What the player list says about each teammate.
    team: Vec<(String, String, String)>,
}
/// Messages that end a part of a run, and the name of that part.
const PARTS: &[(&str, &str)] = &[
    ("The BLOOD DOOR has been opened!", "Blood open"),
    (
        "[BOSS] The Watcher: You have proven yourself. You may pass.",
        "Blood clear",
    ),
    (
        "[BOSS] Bonzo: Gratz for making it this far, but I'm basically unbeatable.",
        "Boss entry",
    ),
    (
        "[BOSS] Scarf: This is where the journey ends for you, Adventurers.",
        "Boss entry",
    ),
    (
        "[BOSS] The Professor: I was burdened with terrible news recently...",
        "Boss entry",
    ),
    (
        "[BOSS] Thorn: Welcome Adventurers! I am Thorn, the Spirit! And host of the Vegan Trials!",
        "Boss entry",
    ),
    (
        "[BOSS] Livid: Welcome, you've arrived right on time. I am Livid, the Master of Shadows.",
        "Boss entry",
    ),
    (
        "[BOSS] Sadan: So you made it all the way here... Now you wish to defy me? Sadan?!",
        "Boss entry",
    ),
    ("[BOSS] Sadan: ENOUGH!", "Terracottas"),
    (
        "[BOSS] Sadan: You did it. I understand now, you have earned my respect.",
        "Giants",
    ),
    (
        "[BOSS] Maxor: WELL! WELL! WELL! LOOK WHO'S HERE!",
        "Boss entry",
    ),
    ("[BOSS] Storm: Pathetic Maxor, just like expected.", "Maxor"),
    ("[BOSS] Goldor: Who dares trespass into my domain?", "Storm"),
    ("The Core entrance is opening!", "Terminals"),
    (
        "[BOSS] Necron: You went further than any human before, congratulations.",
        "Goldor",
    ),
    ("[BOSS] Necron: All this, for nothing...", "Necron"),
];
impl Dungeon {
    fn split(&mut self, c: &mut Ctx, name: &str) {
        let Some(from) = self.from else {
            return;
        };
        if self.splits.iter().any(|s| s.0 == name) {
            return;
        }
        let before = self.splits.last().map_or(0., |s| s.1);
        let at = c.now - from;
        self.splits.push((name.into(), at));
        let key = format!("{} {name}", c.seen.floor());
        let took = at - before;
        if c.kept()["best"][&key].as_f64().is_none_or(|b| took < b) {
            if !c.kept()["best"].is_object() {
                c.kept()["best"] = json!({});
            }
            c.kept()["best"][key] = took.into();
            self.best.push(name.into());
        }
    }
}
/// `[312] Wren (Mage XXXIV)` as the name, class and level, and whoever is dead without them.
pub fn mate(line: &str) -> Option<(String, String, String)> {
    let line = line.trim();
    let (who, class) = line.strip_suffix(')')?.rsplit_once(" (")?;
    let who = who.strip_prefix('[')?.split_once("] ")?.1;
    let name = who.split(' ').find(|w| {
        !w.starts_with('[')
            && w.len() > 1
            && w.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
    })?;
    let (class, level) = class.split_once(' ').unwrap_or((class, ""));
    let known = [
        "Healer", "Mage", "Berserk", "Archer", "Tank", "DEAD", "EMPTY",
    ];
    known
        .contains(&class)
        .then(|| (name.into(), class.into(), level.into()))
}
/// Damage of all floors, and what each class can do, is not here: only what the game says.
impl Feature for Dungeon {
    fn id(&self) -> &'static str {
        "sky_dungeon"
    }
    fn tick(&mut self, c: &mut Ctx) {
        let seen = c.seen;
        if seen.floor().is_empty() {
            return;
        }
        self.team = seen.tab.iter().filter_map(|l| mate(l)).collect();
        let s = &seen.sky;
        if self.from.is_none() && s.passed > 0 {
            self.from = Some(c.now - f64::from(s.passed));
        }
        let mut classes: Vec<&str> = self.team.iter().map(|t| &*t.1).collect();
        classes.sort_unstable();
        let twice = classes
            .windows(2)
            .find(|w| w[0] == w[1] && !["DEAD", "EMPTY"].contains(&w[0]));
        if let Some(w) = twice
            && c.on("twice")
            && !self.warned
            && self.team.len() > 1
        {
            self.warned = true;
            c.alert(format!("Two players are {}", w[0]), WARN);
        }
        // The Blessings stand below the list.
        self.blessings.clear();
        for line in &seen.below {
            if let Some(l) = like(line.trim(), "Blessing of * *") {
                self.blessings.insert(l[0].into(), text::level(l[1]));
            }
        }
        if s.score >= 270 && c.on("score") {
            let (mark, least) = if s.score >= 300 {
                ("S+", "300")
            } else {
                ("S", "270")
            };
            if c.once(least, 600.) {
                c.alert(format!("{mark}: score {}", s.score), GOOD);
            }
        }
    }
    fn chat(&mut self, c: &mut Ctx, text: &str) {
        if text.starts_with("[NPC] Mort: Here, I found this map") {
            *self = Self {
                from: Some(c.now),
                wait: self.wait,
                ..Self::default()
            };
            return;
        }
        if let Some((_, name)) = PARTS.iter().find(|p| p.0 == text) {
            self.split(c, name);
        }
        if text.contains("Defeated ") && text.contains(" in ") && text.contains('☠') {
            self.split(c, "Boss");
            self.wait = c.now + 30.;
        }
        if let Some((_, rest)) = text.split_once(" Milestone ") {
            self.milestone = rest.split(':').next().unwrap_or("").into();
        }
        let low = text.to_lowercase();
        if low.contains("mimic dead")
            || low.contains("mimic killed")
            || low.contains("$skytils-dungeon-score-mimic$")
        {
            self.mimic = true;
        }
        if low.contains("prince dead") || text == "A Prince falls. +1 Bonus Score" {
            self.prince = true;
        }
        if text.contains(" entered The Catacombs") || text.contains(" entered MM The Catacombs") {
            self.wait = c.now + 30.;
        }
        if let Some(l) = like(text, "Party Finder > * joined the dungeon group! (*)")
            && c.on("joined")
        {
            let line = format!("{}: {}", l[0], l[1]);
            c.alert_with(line, BLUE, "block.note_block.chime");
        }
        for (form, what) in [
            ("* opened a WITHER door!", "Wither door"),
            ("A Wither Key was picked up!", "Wither key"),
            ("* has obtained Wither Key!", "Wither key"),
            ("* has obtained Blood Key!", "Blood key"),
        ] {
            if is(text, form) && c.on("keys") {
                c.alert(what, PURPLE);
            }
        }
        if (text.starts_with("PUZZLE FAIL!") || text.contains(" chose the wrong answer!"))
            && c.on("failed")
        {
            c.alert("Puzzle failed", BAD);
        }
    }
    fn hear(&mut self, c: &mut Ctx, event: &Event) {
        // A mimic is the only small zombie with a chest on its head.
        if let Event::Gone(id) = event
            && !c.seen.floor().is_empty()
            && let Some(b) = c.seen.being(*id)
            && b.kind == "zombie"
            && b.high < 1.2
            && b.gear
                .iter()
                .any(|t| t.name.contains("Mimic") || t.kind == "chest")
        {
            self.mimic = true;
        }
    }
    fn arrived(&mut self, c: &mut Ctx) {
        if c.seen.floor().is_empty() {
            *self = Self {
                wait: self.wait,
                ..Self::default()
            };
        }
    }
    fn rows(&mut self, c: &mut Ctx, out: &mut Vec<Row>) {
        if c.now < self.wait && c.on("wait") {
            row(out, "Next run in", format!("{:.0} s", self.wait - c.now));
        }
        if c.seen.floor().is_empty() {
            return;
        }
        if c.on("names") {
            for line in c.seen.part("Puzzles") {
                let Some(l) = like(line, "*: [*]*") else {
                    continue;
                };
                let tint = match l[1] {
                    "✔" => GOOD_ROW,
                    "✖" => BAD_ROW,
                    _ => None,
                };
                let state = match l[1] {
                    "✔" => "Done",
                    "✖" => "Failed",
                    _ => "Open",
                };
                tinted(out, tint, l[0], state);
            }
        }
        if c.on("mimic") {
            let floor = c
                .seen
                .floor()
                .trim_start_matches(['F', 'M'])
                .parse()
                .unwrap_or(0);
            if floor >= 6 {
                let (tint, text) = if self.mimic {
                    (GOOD_ROW, "Dead")
                } else {
                    (None, "Alive")
                };
                tinted(out, tint, "Mimic", text);
            }
            if self.prince {
                tinted(out, GOOD_ROW, "Prince", "Dead");
            }
        }
        if c.on("milestone") && !self.milestone.is_empty() {
            row(out, "Milestone", &self.milestone);
        }
        if c.on("blessings") {
            for (name, level) in &self.blessings {
                row(out, name, level);
            }
        }
        if c.on("team") {
            for (name, class, level) in &self.team {
                let tint = (class == "DEAD").then_some(kestrel_plugins::live::BAD);
                tinted(
                    out,
                    tint,
                    name,
                    format!("{} {level}", text::title(class)).trim_end(),
                );
            }
        }
        if c.on("splits") {
            let mut before = 0.;
            for (name, at) in &self.splits {
                let best = self.best.contains(name);
                let took = format!("{} ({})", span(at - before), span(*at));
                tinted(out, if best { GOOD_ROW } else { None }, name, took);
                before = *at;
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn teammates_are_read_from_the_list() {
        let some = |a: &str, b: &str, c: &str| Some((a.into(), b.into(), c.into()));
        assert_eq!(
            mate(" [312] [MVP+] Wren ⚔ (Mage XXXIV)"),
            some("Wren", "Mage", "XXXIV")
        );
        assert_eq!(mate("[45] Kit (DEAD)"), some("Kit", "DEAD", ""));
        assert_eq!(mate("Puzzles: (4)"), None);
    }
}
