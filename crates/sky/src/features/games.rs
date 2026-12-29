//! Small games: experiments, the harp, and the carnival.
use super::pre::*;

#[derive(Default)]
pub struct Games {
    title: String,
    /// Whether the table shows what to remember right now.
    shows: bool,
    /// What to repeat, how far that got, and which color shone last.
    order: Vec<String>,
    slots: Vec<usize>,
    at: usize,
    shone: Option<String>,
    /// What was seen below each card.
    cards: BTreeMap<usize, (String, i32)>,
    dug: Option<Cell>,
    hints: Vec<(Cell, String)>,
}
/// The color of a block such as lime_terracotta or lime_stained_glass.
fn color(t: &Thing) -> &str {
    let kind = &*t.kind;
    {
        [
            "_terracotta",
            "_stained_glass",
            "_stained_glass_pane",
            "_wool",
        ]
        .iter()
    }
    .find_map(|e| kind.strip_suffix(e))
    .unwrap_or("")
}
impl Games {
    fn chronomatron(&mut self, c: &mut Ctx, menu: &Menu) {
        let shines = menu
            .all()
            .find(|(i, t)| *i < 45 && t.shines && t.kind.ends_with("_terracotta"));
        let now = shines.map(|(_, t)| color(t).to_string());
        if self.shows {
            if let Some(new) = now.clone().filter(|n| self.shone.as_ref() != Some(n)) {
                self.order.push(new);
            }
            self.shone = now;
            return;
        }
        self.shone = None;
        let Some(next) = self.order.get(self.at).cloned() else {
            return;
        };
        for (i, t) in menu.all().filter(|(i, _)| *i < 45) {
            if color(t) == next {
                c.paint(MENU + i, GOOD);
            }
        }
        if let Some(after) = self.order.get(self.at + 1).cloned() {
            for (i, t) in menu.all().filter(|(i, _)| *i < 45) {
                if color(t) == after && after != next {
                    c.paint(MENU + i, WARN);
                }
            }
        }
    }
    fn ultrasequencer(&mut self, c: &mut Ctx, menu: &Menu) {
        if self.shows {
            let mut all: Vec<(i32, usize)> = { menu.all() }
                .filter(|(i, t)| {
                    (9..45).contains(i)
                        && !t.kind.ends_with("glass_pane")
                        && t.name.trim().parse::<i32>().is_ok()
                })
                .map(|(i, t)| (t.name.trim().parse().unwrap_or(t.count), i))
                .collect();
            all.sort_unstable();
            if all.len() >= self.slots.len() {
                self.slots = all.into_iter().map(|a| a.1).collect();
            }
            return;
        }
        for (n, slot) in self.slots.iter().enumerate().skip(self.at) {
            let first = n == self.at;
            if first || n == self.at + 1 {
                c.paint(MENU + slot, if first { GOOD } else { WARN });
            }
            c.slot(MENU + slot).text = (n + 1).to_string();
        }
    }
    fn superpairs(&mut self, c: &mut Ctx, menu: &Menu) {
        for (i, t) in menu.all().filter(|(i, _)| (9..45).contains(i)) {
            if !t.kind.contains("glass") && !t.name.trim().is_empty() && t.name != "?" {
                self.cards.insert(i, (t.name.clone(), t.count));
            }
        }
        const COLORS: [u32; 8] = [GOOD, BLUE, PURPLE, WARN, BAD, 0x55ffff, 0xffff55, 0xff99cc];
        let mut kinds: Vec<&(String, i32)> = Vec::new();
        for (slot, card) in &self.cards {
            let twin = self
                .cards
                .iter()
                .any(|(s, other)| s != slot && other == card);
            let n = kinds.iter().position(|k| *k == card).unwrap_or_else(|| {
                if twin {
                    kinds.push(card);
                }
                kinds.len().max(1) - 1
            });
            if twin {
                c.paint(MENU + slot, COLORS[n % COLORS.len()]);
            }
            // The first letters of its words are enough to know it again.
            let sign: String = card
                .0
                .split_whitespace()
                .filter_map(|w| w.chars().next())
                .take(3)
                .collect();
            c.slot(MENU + slot).low = sign;
        }
    }
}
impl Feature for Games {
    fn id(&self) -> &'static str {
        "sky_games"
    }
    fn arrived(&mut self, _: &mut Ctx) {
        *self = Self::default();
    }
    fn tick(&mut self, c: &mut Ctx) {
        let seen = c.seen;
        if seen.menu.is_none() && !self.title.is_empty() {
            let hints = std::mem::take(&mut self.hints);
            *self = Self {
                hints,
                ..Self::default()
            };
        }
        if !seen.area().contains("Carnival") {
            self.hints.clear();
            return;
        }
        for ([x, y, z], text) in self.hints.clone() {
            c.label(
                [f64::from(x) + 0.5, f64::from(y) + 1.3, f64::from(z) + 0.5],
                text,
                WARN,
            );
        }
        if c.on("carnival") {
            // Better helmets are worth more points.
            for b in seen.beings.iter().filter(|b| b.kind == "zombie") {
                let hat = b
                    .gear
                    .iter()
                    .find(|t| t.kind.ends_with("_helmet"))
                    .map_or("", |t| &*t.kind);
                let color = match hat {
                    "diamond_helmet" => BLUE,
                    "golden_helmet" => WARN,
                    "iron_helmet" => WHITE,
                    _ => continue,
                };
                c.around(b, color);
            }
        }
    }
    fn hear(&mut self, _: &mut Ctx, event: &Event) {
        if let Event::Attack {
            block: Some(at), ..
        } = event
        {
            self.dug = Some(*at);
        }
    }
    fn chat(&mut self, c: &mut Ctx, text: &str) {
        if !c.seen.area().contains("Carnival") || !c.on("carnival") {
            return;
        }
        if text.contains("Carnival Pirateman: Good luck, matey!") || text == "Fruit Digging" {
            self.hints.clear();
        }
        let hint = like(text, "MINES! There * bomb* hidden nearby.")
            .and_then(|l| Some(format!("{} bombs", text::num(l[0])?)))
            .or_else(|| {
                Some(format!(
                    "Near {}",
                    like(text, "TREASURE! There is a* * nearby.")?[1]
                ))
            })
            .or_else(|| {
                (text == "TREASURE! There are no fruits nearby!").then(|| "Nothing near".into())
            });
        if let (Some(hint), Some(at)) = (hint, self.dug) {
            self.hints.push((at, hint));
        }
    }
    fn menu(&mut self, c: &mut Ctx, menu: &Menu) {
        if self.title != menu.title {
            *self = Self {
                title: menu.title.clone(),
                ..Self::default()
            };
        }
        let title = &*menu.title;
        let sign = menu.at(49).map_or("", |t| &*t.name);
        let shows = sign == "Remember the pattern!";
        if shows && !self.shows {
            self.order.clear();
            self.slots.clear();
            self.shone = None;
        }
        if shows != self.shows {
            self.at = 0;
        }
        self.shows = shows;
        if title.starts_with("Chronomatron (") && c.on("chronomatron") {
            self.chronomatron(c, menu);
        } else if title.starts_with("Ultrasequencer (") && c.on("ultrasequencer") {
            self.ultrasequencer(c, menu);
        } else if title.starts_with("Superpairs (") && c.on("superpairs") {
            self.superpairs(c, menu);
        } else if title.starts_with("Harp - ") && c.on("harp") {
            for (i, t) in menu.all() {
                if t.kind == "quartz_block" {
                    c.paint(MENU + i, GOOD);
                } else if t.kind.ends_with("_wool") && (27..36).contains(&i) {
                    c.paint(MENU + i, WARN);
                }
            }
        }
    }
    fn click(&mut self, c: &mut Ctx, press: &Press) -> bool {
        let Some(slot) = press
            .slot
            .filter(|s| (MENU..MENU + 45).contains(s))
            .map(|s| s - MENU)
        else {
            return false;
        };
        let good = if self.title.starts_with("Chronomatron (") && c.on("chronomatron") {
            let thing = c.seen.menu.as_ref().and_then(|m| m.at(slot));
            match self.order.get(self.at) {
                Some(next) => thing.is_some_and(|t| color(t) == next),
                None => return false,
            }
        } else if self.title.starts_with("Ultrasequencer (") && c.on("ultrasequencer") {
            match self.slots.get(self.at) {
                Some(next) => *next == slot,
                None => return false,
            }
        } else {
            return false;
        };
        if good && !self.shows {
            self.at += 1;
        }
        // Nothing can be clicked while it shows the pattern anyway.
        !good && c.on("stop") && !self.shows
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::*;

    #[test]
    fn a_pattern_is_remembered() {
        let mut t = Try::new(&["sky_games"]);
        t.set("sky_games", "chronomatron", json!(true))
            .set("sky_games", "stop", json!(true));
        let clay = |color: &str, shines| Thing {
            kind: format!("{color}_terracotta"),
            shines,
            ..thing("x", json!({}), &[])
        };
        let show = |t: &mut Try, sign: &str, red: bool, blue: bool| {
            let all = [
                (10, clay("red", red)),
                (11, clay("blue", blue)),
                (49, thing(sign, json!({}), &[])),
            ];
            t.menu("Chronomatron (High)", 54, &all);
        };
        let remember = "Remember the pattern!";
        for (red, blue) in [
            (false, true),
            (false, false),
            (false, true),
            (false, false),
            (true, false),
            (false, false),
        ] {
            show(&mut t, remember, red, blue);
        }
        show(&mut t, "Timer: 10s", false, false);
        let press = |t: &mut Try, slot: usize| t.press(Some(MENU + slot), How::Left, None);
        assert!(press(&mut t, 10), "Blue comes first");
        assert!(!press(&mut t, 11));
        assert!(!press(&mut t, 11));
        assert!(press(&mut t, 11), "And red at the end");
        assert!(!press(&mut t, 10));
    }
}
