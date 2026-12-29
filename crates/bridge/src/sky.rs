//! Hypixel SkyBlock tells the player everything as text: beside the picture, in the
//! list of players, above the hotbar and in the chat. This turns it into values, so
//! plugins get those and never the text.
use kestrel_plugins::live::{Drop, Sky, Task, Text, Timer};
use serde_json::Value as Json;

/// Headings in the list of players that have lines below them.
const PARTS: &[&str] = &[
    "Commissions",
    "Powders",
    "Pet",
    "Forges",
    "Pests",
    "Visitors",
    "Jacob's Contest",
    "Event",
    "Puzzles",
];
const SEASONS: &[&str] = &["Spring", "Summer", "Autumn", "Winter"];
const CROPS: &[&str] = &[
    "Wheat",
    "Carrot",
    "Potato",
    "Pumpkin",
    "Sugar Cane",
    "Melon",
    "Cactus",
    "Cocoa Beans",
    "Mushroom",
    "Nether Wart",
    "Sunflower",
    "Moonflower",
    "Wild Rose",
];

#[derive(Default)]
pub struct Reader {
    pub sky: Sky,
    /// The ability that was above the hotbar last.
    used: String,
    /// What else stands there, beyond health, defense, mana and a skill.
    rest: String,
}

/// Without the pictures that Hypixel hides in its lines to tell them apart.
fn clean(text: &str) -> String {
    let mut out = String::new();
    let mut all = text.chars();
    while let Some(c) = all.next() {
        match c {
            '§' => _ = all.next(),
            '\u{200b}'..='\u{200f}' | '\u{fe00}'..='\u{fe0f}' | '\u{10000}'.. => {}
            c => out.push(c),
        }
    }
    out
}
/// The first number, such as 1,234.5 or 1.2M.
fn num(text: &str) -> Option<f64> {
    let from = text.find(|c: char| c.is_ascii_digit())?;
    let text = &text[from..];
    let end = text.find(|c: char| !c.is_ascii_digit() && c != ',' && c != '.');
    let (digits, rest) = text.split_at(end.unwrap_or(text.len()));
    let number: f64 = digits.replace(',', "").trim_end_matches('.').parse().ok()?;
    let mut rest = rest.chars();
    let times = match (rest.next(), rest.next()) {
        (_, Some(c)) if c.is_alphabetic() => 1.,
        (Some('k' | 'K'), _) => 1e3,
        (Some('M'), _) => 1e6,
        (Some('B'), _) => 1e9,
        _ => 1.,
    };
    Some(number * times)
}
fn whole(text: &str) -> i32 {
    num(text).unwrap_or(0.) as i32
}
/// Two numbers with a stroke between them.
fn pair(text: &str) -> Option<[f64; 2]> {
    let (a, b) = text.split_once('/')?;
    let from = a.rfind(|c: char| !c.is_ascii_alphanumeric() && c != ',' && c != '.');
    let from = from.map_or(0, |i| i + a[i..].chars().next().map_or(0, char::len_utf8));
    Some([num(&a[from..])?, num(b)?])
}
/// A percentage as a part of 1.
fn part(text: &str) -> Option<f32> {
    let before = text.split_once('%')?.0;
    let from = before.rfind(|c: char| !c.is_ascii_digit() && c != '.' && c != ',');
    let from = from.map_or(0, |i| {
        i + before[i..].chars().next().map_or(0, char::len_utf8)
    });
    num(&before[from..]).map(|n| (n / 100.) as f32)
}
/// Seconds in a time such as 1d 3h, 05m 12s or 3 Hours.
fn seconds(text: &str) -> Option<i32> {
    let mut all = text.chars().peekable();
    let mut sum = None;
    while let Some(c) = all.next() {
        let Some(mut n) = c.to_digit(10) else {
            continue;
        };
        while let Some(d) = all.peek().and_then(|c| c.to_digit(10)) {
            n = n.checked_mul(10)?.checked_add(d)?;
            all.next();
        }
        all.next_if_eq(&' ');
        let unit = match all.peek().map(char::to_ascii_lowercase) {
            Some('d') => 86400,
            Some('h') => 3600,
            Some('m') => 60,
            Some('s') => 1,
            _ => continue,
        };
        while all.next_if(|c| c.is_alphabetic()).is_some() {}
        let more = i32::try_from(n).ok()?.checked_mul(unit)?;
        sum = Some(sum.unwrap_or(0i32).checked_add(more)?);
    }
    sum
}
fn roman(text: &str) -> i32 {
    let all = ["I", "II", "III", "IV", "V"];
    let at = all.iter().position(|r| *r == text);
    at.map_or(0, |i| i as i32 + 1)
}

impl Reader {
    /// What stands on the screen now. See `News` of the newer game for its shape.
    pub fn see(&mut self, all: &Json) {
        let lines = |name: &str| -> Vec<String> {
            let list = all[name].as_array().into_iter().flatten();
            list.map(|l| clean(l.as_str().unwrap_or_default()))
                .collect()
        };
        let title = clean(all["title"].as_str().unwrap_or_default());
        if !title.to_uppercase().contains("SKYBLOCK") {
            *self = Self::default();
            return;
        }
        let old = self.sky;
        self.sky = Sky {
            on: 1,
            // These come and go, and the last ones stay true.
            health: old.health,
            health_most: old.health_most,
            defense: old.defense,
            mana: old.mana,
            mana_most: old.mana_most,
            skill: old.skill,
            skill_gain: old.skill_gain,
            skill_part: old.skill_part,
            skill_have: old.skill_have,
            skill_need: old.skill_need,
            skills: old.skills,
            ability: old.ability,
            ability_mana: old.ability_mana,
            abilities: old.abilities,
            slain: old.slain,
            drop: old.drop,
            ..Sky::default()
        };
        self.board(&lines("side"));
        self.tab(&lines("tab"));
        self.below(&lines("under"));
        self.bar(&clean(all["over"].as_str().unwrap_or_default()));
    }

    fn board(&mut self, lines: &[String]) {
        let s = &mut self.sky;
        let mut quest = 0;
        for line in lines {
            let line = line.trim();
            if quest > 0 {
                quest -= 1;
            }
            if let Some(area) = line.strip_prefix(['⏣', 'ф']) {
                s.area = Text::new(area.trim());
                if let Some((_, floor)) = area.split_once("The Catacombs (") {
                    s.floor = Text::new(floor.trim_end_matches(')'));
                }
                continue;
            }
            if line == "Slayer Quest" {
                quest = 3;
                continue;
            }
            if quest == 2 {
                let (name, tier) = line.rsplit_once(' ').unwrap_or((line, ""));
                let tier = roman(tier);
                s.slayer = Text::new(if tier > 0 { name } else { line });
                (s.slayer_tier, s.slayer_state) = (tier, 1);
                continue;
            }
            if quest == 1 {
                match line {
                    "Slay the boss!" => s.slayer_state = 2,
                    "Boss slain!" => s.slayer_state = 3,
                    _ => {
                        let [have, need] = pair(line).unwrap_or_default();
                        (s.slayer_have, s.slayer_need) = (have as i32, need as i32);
                    }
                }
                continue;
            }
            if let Some((name, value)) = line.split_once(": ") {
                match name {
                    // What was just added follows in brackets.
                    "Purse" | "Piggy" => s.purse = num(value).unwrap_or(0.),
                    "Bits" => s.bits = whole(value),
                    "Copper" => s.copper = whole(value),
                    "Motes" => s.motes = whole(value),
                    "Cleared" => {
                        s.cleared = part(value).unwrap_or(0.);
                        s.score = value.split_once('(').map_or(0, |v| whole(v.1));
                    }
                    "Time Elapsed" => s.passed = seconds(value).unwrap_or(0),
                    _ => {}
                }
                continue;
            }
            let first = line.split(' ').next().unwrap_or_default();
            if first.contains(':') && (first.ends_with("am") || first.ends_with("pm")) {
                s.time = Text::new(first);
            } else if SEASONS.iter().any(|n| line.contains(n)) {
                s.date = Text::new(line);
            }
        }
    }

    fn tab(&mut self, lines: &[String]) {
        let s = &mut self.sky;
        let (mut tasks, mut forges, mut puzzles) = (0, 0, 0);
        let mut crops: Vec<&str> = Vec::new();
        let mut under = "";
        let mut event = String::new();
        for line in lines {
            let line = line.trim();
            if line.is_empty() {
                under = "";
                continue;
            }
            let (name, value) = line.split_once(':').unwrap_or((line, ""));
            let value = value.trim();
            if let Some(heading) = PARTS.iter().find(|p| **p == name) {
                under = heading;
                match under {
                    "Visitors" => s.visitors = whole(value),
                    "Event" => event = value.into(),
                    "Jacob's Contest" => s.contest_left = seconds(value).unwrap_or(0),
                    _ => {}
                }
                continue;
            }
            match name {
                "Area" | "Dungeon" => s.island = Text::new(value),
                "Secrets Found" => {
                    if let Some(found) = part(value) {
                        s.secrets = found;
                    }
                }
                "Crypts" => s.crypts = whole(value),
                "Team Deaths" | "Deaths" => s.deaths = whole(value),
                "SB Level" => {
                    s.level = whole(value);
                    let xp = value.split_once(']').map_or("", |v| v.1);
                    s.level_part = pair(xp).map_or(0., |[a, b]| (a / b.max(1.)) as f32);
                }
                "Copper" => s.copper = whole(value),
                _ => {}
            }
            match under {
                "Commissions" => {
                    let done = value.starts_with("DONE");
                    let part = if done { Some(1.) } else { part(value) };
                    if let (Some(task), Some(part)) = (s.tasks.get_mut(tasks), part) {
                        *task = Task {
                            name: Text::new(name),
                            part,
                        };
                        tasks += 1;
                    }
                }
                "Powders" => {
                    let kinds = ["Mithril", "Gemstone", "Glacite"];
                    if let Some(i) = kinds.iter().position(|k| *k == name) {
                        s.powders[i] = whole(value);
                    }
                }
                "Pet" => {
                    if let Some((level, name)) =
                        line.strip_prefix("[Lvl ").and_then(|l| l.split_once("] "))
                    {
                        s.pet_level = whole(level);
                        s.pet = Text::new(name.trim_end_matches([' ', '✦']));
                    } else if line.contains("MAX") || line.starts_with('+') {
                        s.pet_part = 1.;
                    } else if let Some(part) = part(line) {
                        s.pet_part = part;
                    }
                }
                "Forges" => {
                    let Some((_, thing)) = name.split_once(") ") else {
                        continue;
                    };
                    let left = seconds(value).or(value.contains("Ready").then_some(0));
                    if let (Some(forge), Some(left)) = (s.forges.get_mut(forges), left) {
                        *forge = Timer {
                            name: Text::new(thing),
                            left,
                        };
                        forges += 1;
                    }
                }
                "Pests" => match name {
                    "Alive" => s.pests = whole(value),
                    "Cooldown" => s.pest_wait = seconds(value).unwrap_or(0),
                    _ => {}
                },
                "Visitors" if name == "Next Visitor" => {
                    s.next_visitor = seconds(value).unwrap_or(0);
                }
                "Jacob's Contest" => {
                    if let Some(crop) = CROPS.iter().find(|c| line.contains(**c)) {
                        crops.push(crop);
                    } else if let Some(left) = seconds(value) {
                        s.contest_left = left;
                        s.contest_on = (!name.starts_with("Starts")).into();
                    }
                }
                "Event" if name == "Starts In" || name == "Ends In" => {
                    s.event = Timer {
                        name: Text::new(&event),
                        left: seconds(value).unwrap_or(0),
                    };
                    s.event_on = (name == "Ends In").into();
                }
                "Puzzles" if value.starts_with('[') => {
                    puzzles += 1;
                    if value.contains('✔') {
                        s.puzzles_done += 1;
                    }
                }
                _ => {}
            }
        }
        s.puzzles = puzzles;
        s.contest = Text::new(&crops.join(", "));
    }

    /// Below the list of players.
    fn below(&mut self, lines: &[String]) {
        let mut cookie = false;
        for line in lines {
            if line.contains("God Potion") {
                self.sky.potion = seconds(line).unwrap_or(0);
            } else if cookie {
                self.sky.cookie = seconds(line).unwrap_or(0);
            }
            cookie = line.contains("Cookie Buff");
        }
    }

    /// Above the hotbar, with several spaces between its parts.
    fn bar(&mut self, text: &str) {
        let s = &mut self.sky;
        let (mut used, mut rest) = ("", Vec::new());
        for one in text.split("  ").map(str::trim).filter(|t| !t.is_empty()) {
            if one.contains('❤') {
                if let Some([now, most]) = pair(one) {
                    (s.health, s.health_most) = (now as i32, most as i32);
                }
            } else if one.contains('❈') {
                s.defense = whole(one);
            } else if one.contains('✎') {
                if let Some([now, most]) = pair(one) {
                    (s.mana, s.mana_most) = (now as i32, most as i32);
                }
                let more = one.split_once('✎').map_or("", |o| o.1);
                s.overflow = if more.contains('ʬ') { whole(more) } else { 0 };
            } else if one.contains('ф') {
                s.rift = seconds(one).unwrap_or(0);
                rest.push(one);
            } else if one.contains("Drill Fuel") {
                let [now, most] = pair(one).unwrap_or_default();
                (s.fuel, s.fuel_most) = (now as i32, most as i32);
                rest.push(one);
            } else if let Some((mana, name)) = one.split_once(" Mana (") {
                used = one;
                rest.push(one);
                if self.used != one {
                    s.ability = Text::new(name.trim_end_matches(')'));
                    s.ability_mana = whole(mana);
                    s.abilities += 1;
                }
            } else if let Some((gain, rest)) = one.strip_prefix('+').and_then(|o| o.split_once(' '))
                && let Some((skill, rest)) = rest.split_once(" (")
            {
                let [have, need] = pair(rest).unwrap_or_default();
                // There is nothing to reach at the highest level.
                let done = if need > 0. { have / need } else { 1. };
                let done = part(rest).unwrap_or(done as f32);
                let new = (Text::new(skill), num(gain).unwrap_or(0.) as f32, done);
                if (s.skill, s.skill_gain, s.skill_part) != new || s.skill_have != have {
                    s.skills += 1;
                }
                (s.skill, s.skill_gain, s.skill_part) = new;
                (s.skill_have, s.skill_need) = (have, need);
            } else {
                rest.push(one);
            }
        }
        self.used = used.into();
        self.rest = rest.join("   ");
    }

    /// What the scoreboard and the line above the hotbar say beyond what the SkyBlock HUD
    /// shows, since that hides both. `dungeon` and `slayer` tell whether those plugins show.
    pub fn leave(&self, game: &Json, dungeon: bool, slayer: bool) -> Option<Json> {
        if self.sky.on == 0 {
            return None;
        }
        let mut quest = 0;
        let mut kept = |row: &&Json| {
            let runs = row["runs"].as_array().into_iter().flatten();
            let line: String = runs.filter_map(|r| r["text"].as_str()).collect();
            let line = clean(&line);
            let line = line.trim();
            quest = if line == "Slayer Quest" {
                3
            } else {
                i32::max(quest - 1, 0)
            };
            let name = line.split_once(": ").map_or("", |l| l.0);
            let first = line.split(' ').next().unwrap_or_default();
            let known = line.is_empty()
                || slayer && quest > 0
                || line.starts_with(['⏣', 'ф'])
                || line.ends_with("hypixel.net")
                // The day in the real world and the number of the server.
                || first.split('/').count() == 3
                || first.contains(':') && (first.ends_with("am") || first.ends_with("pm"))
                || SEASONS.iter().any(|n| line.contains(n))
                || ["Purse", "Piggy", "Bits"].contains(&name)
                || dungeon && ["Cleared", "Time Elapsed"].contains(&name);
            !known
        };
        let rows = game["board"]["rows"].as_array().into_iter().flatten();
        let lines: Vec<_> = rows.filter(&mut kept).cloned().collect();
        Some(serde_json::json!({"rest": self.rest, "lines": lines}))
    }

    /// A message that no player wrote.
    pub fn hear(&mut self, text: &str) {
        if self.sky.on == 0 {
            return;
        }
        let text = clean(text);
        let text = text.trim();
        if text.starts_with("NICE! SLAYER BOSS SLAIN!") {
            self.sky.slain += 1;
        }
        let loud = |t: &str| t.chars().all(|c| c.is_ascii_uppercase() || c == ' ');
        if let Some((kind, thing)) = text.split_once("DROP! ")
            && loud(kind)
        {
            let (name, more) = match thing.rsplit_once(" (+") {
                Some((name, more)) => (name, more),
                None => (thing, ""),
            };
            self.sky.drop = Drop {
                count: self.sky.drop.count + 1,
                // Pets and the luckiest ones get a color.
                rare: (kind.contains("PET") || kind.contains("INSANE") || kind.contains("RNG"))
                    .into(),
                find: whole(more),
                name: Text::new(name.trim_matches(['(', ')'])),
            };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn numbers_and_times_are_read() {
        assert_eq!(num("Purse: 1,234,567.8 (+12)"), Some(1234567.8));
        assert_eq!(num("1.5M"), Some(1.5e6));
        assert_eq!(num("300 Mana"), Some(300.));
        assert_eq!(pair("(12,345/20,000) Combat XP"), Some([12345., 20000.]));
        assert_eq!(pair("2,714/3k Drill Fuel"), Some([2714., 3000.]));
        assert_eq!(part("1,234/5,678 XP (21.7%)"), Some(0.217));
        assert_eq!(seconds("1d 3h"), Some(97200));
        assert_eq!(seconds("05m 12s"), Some(312));
        assert_eq!(seconds("God Potion active! 22 Hours"), Some(79200));
        assert_eq!(seconds("EMPTY"), None);
        assert_eq!(seconds("99999999999d"), None);
    }

    #[test]
    fn what_stands_beside_the_picture_becomes_values() {
        let mut all = Reader::default();
        all.see(&json!({"title": "§e§lSKYBLOCK CO-OP", "side": [
            "12/29/26 m12A", "", " Late Winter 2🍫6th", " 9:50pm ☽", " ⏣ Coal Mine", "",
            "Purse: 1,234,567 (+5)", "Bits: 1,234", "", "Slayer Quest", "Revenant Horror IV",
            "(1,200/2,400) Combat XP", "", "www.hypixel.net"
        ]}));
        let s = &all.sky;
        assert_eq!((s.on, s.purse, s.bits), (1, 1234567., 1234));
        assert_eq!(
            [s.area.str(), s.time.str(), s.date.str(), s.slayer.str()],
            ["Coal Mine", "9:50pm", "Late Winter 26th", "Revenant Horror"]
        );
        assert_eq!((s.slayer_tier, s.slayer_state), (4, 1));
        assert_eq!((s.slayer_have, s.slayer_need), (1200, 2400));

        all.see(&json!({"title": "SKYBLOCK", "side": [
            "⏣ The Catacombs (F7)", "Time Elapsed: 05m 12s", "Cleared: 45% (123)",
            "Slayer Quest", "Sven Packmaster I", "Slay the boss!"
        ]}));
        let s = &all.sky;
        assert_eq!((s.floor.str(), s.passed, s.score), ("F7", 312, 123));
        assert_eq!((s.cleared, s.slayer_state, s.purse), (0.45, 2, 0.));
        all.see(&json!({"title": "BED WARS"}));
        assert_eq!(all.sky, Sky::default());
    }

    #[test]
    fn the_list_of_players_becomes_values() {
        let mut all = Reader::default();
        all.see(&json!({"title": "SKYBLOCK", "tab": [
            "Area: Dwarven Mines", " Server: mini12A", "", " SB Level: [123] 45/100 XP", "",
            "Pet:", " [Lvl 87] Golden Dragon ✦", " 1,234/5,678 XP (21.7%)", "",
            "Commissions:", " Titanium Miner: 33.3%", " Goblin Slayer: DONE", "",
            "Powders:", " Mithril: 1,234", " Glacite: 56", "",
            "Forges:", " 1) Refined Mithril: 3h 2m", " 2) EMPTY", " 3) Drill Motor: Ready!", "",
            "Pests:", " Alive: 3", " Cooldown: 2m 5s", "", "Visitors: (4)",
            " Next Visitor: 5m 30s", "", "Jacob's Contest:", " Starts In: 20m", " ○ Wheat",
            " ☘ Sugar Cane", "", "Event: Spooky Festival", " Ends In: 1h", "",
            "Puzzles: (2)", " Ice Fill: [✔]", " Quiz: [✦]", " Secrets Found: 45.2%"
        ], "under": ["Cookie Buff", "2d 3h", "", "You have a God Potion active! 22h 5m"]}));
        let s = &all.sky;
        assert_eq!(
            (s.island.str(), s.level, s.level_part),
            ("Dwarven Mines", 123, 0.45)
        );
        assert_eq!((s.pet.str(), s.pet_level), ("Golden Dragon", 87));
        assert_eq!(s.pet_part, 0.217);
        assert_eq!(
            (s.tasks[1].name.str(), s.tasks[1].part),
            ("Goblin Slayer", 1.)
        );
        assert_eq!(s.powders, [1234, 0, 56]);
        assert_eq!(
            (s.forges[0].left, s.forges[1].name.str()),
            (10920, "Drill Motor")
        );
        assert_eq!(
            (s.pests, s.pest_wait, s.visitors, s.next_visitor),
            (3, 125, 4, 330)
        );
        assert_eq!(
            (s.contest.str(), s.contest_left),
            ("Wheat, Sugar Cane", 1200)
        );
        assert_eq!((s.event.name.str(), s.event_on), ("Spooky Festival", 1));
        assert_eq!((s.puzzles, s.puzzles_done, s.secrets), (2, 1, 0.452));
        assert_eq!((s.cookie, s.potion), (183600, 79500));
    }

    #[test]
    fn the_line_above_the_hotbar_becomes_values() {
        let mut all = Reader::default();
        let mut see = |text: &str| {
            all.see(&json!({"title": "SKYBLOCK", "over": text}));
            all.sky
        };
        let s = see("§c934/1086❤     §a159§a❈ Defense     §b548/562✎ §3200ʬ");
        assert_eq!((s.health, s.health_most, s.defense), (934, 1086, 159));
        assert_eq!((s.mana, s.mana_most, s.overflow), (548, 562, 200));
        let s = see("934/1086❤     -20 Mana (Instant Transmission)     512/562✎ Mana");
        assert_eq!(
            (s.ability.str(), s.ability_mana),
            ("Instant Transmission", 20)
        );
        assert_eq!((s.abilities, s.overflow, s.defense), (1, 0, 159));
        let s = see("934/1086❤     -20 Mana (Instant Transmission)     532/562✎ Mana");
        assert_eq!(s.abilities, 1);
        let s = see("934/1086❤     +12.5 Mining (1,500/5,000)     2,714/3k Drill Fuel");
        assert_eq!(
            (s.skill.str(), s.skill_gain, s.skill_part),
            ("Mining", 12.5, 0.3)
        );
        assert_eq!((s.fuel, s.fuel_most, s.skills), (2714, 3000, 1));
        assert_eq!(see("7m31sф Left     562/562✎ Mana").rift, 451);
    }

    #[test]
    fn drops_are_heard() {
        let mut all = Reader::default();
        all.hear("RARE DROP! Too early");
        assert_eq!(all.sky.drop.count, 0);
        all.see(&json!({"title": "SKYBLOCK"}));
        all.hear("§6§lRARE DROP! §9Revenant Viscera §b(+212 ✯ Magic Find)");
        assert_eq!(all.sky.drop.name.str(), "Revenant Viscera");
        assert_eq!((all.sky.drop.count, all.sky.drop.find), (1, 212));
        all.hear("PET DROP! Baby Yeti");
        assert_eq!((all.sky.drop.count, all.sky.drop.rare), (2, 1));
        all.hear("  NICE! SLAYER BOSS SLAIN!");
        all.hear("I got a DROP! yes");
        assert_eq!((all.sky.slain, all.sky.drop.count), (1, 2));
    }

    #[test]
    fn nothing_that_the_hud_hides_gets_lost() {
        let mut all = Reader::default();
        all.see(&json!({"title": "SKYBLOCK", "over":
            "934/1086❤     159❈ Defense     3/7 Secrets     548/562✎ Mana"}));
        let row = |t: &str| json!({"runs": [{"text": t, "color": "#ffffff"}]});
        let rows: Vec<_> = [
            "12/29/26 m12A",
            " Late Winter 26th",
            " 9:50pm",
            " ⏣ Village",
            " ",
            "Purse: 12",
            "Bits: 3",
            "Objective",
            "Talk to Jerry",
            "Slayer Quest",
            "Revenant Horror IV",
            "Slay the boss!",
            "Time Elapsed: 05m",
            "www.hypixel.net",
        ]
        .map(row)
        .into();
        let said = |dungeon, slayer| {
            let game = json!({"board": {"rows": rows}});
            let sky = all.leave(&game, dungeon, slayer).unwrap();
            assert_eq!(sky["rest"], "3/7 Secrets");
            let lines = sky["lines"].as_array().unwrap().clone();
            let text = |l: &Json| l["runs"][0]["text"].as_str().unwrap().to_string();
            lines.iter().map(text).collect::<Vec<_>>()
        };
        assert_eq!(said(true, true), ["Objective", "Talk to Jerry"]);
        assert_eq!(said(false, false).len(), 6);
        // Elsewhere there is no such layout.
        assert_eq!(Reader::default().leave(&json!({}), true, true), None);
    }
}
