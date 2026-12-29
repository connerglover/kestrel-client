//! Everything that ends, comes back or is waiting to be done again.
use super::pre::*;

#[derive(Default)]
pub struct Timers {
    /// What was said about a timer that ran out, so that it is said once.
    over: BTreeSet<String>,
}
const DAY: f64 = 86400.;
/// The person or thing, what is said once it is done, and how to get there.
const DAILY: &[(&str, &str)] = &[
    (
        "Fetchur",
        "[NPC] Fetchur: thanks thats probably what i needed*",
    ),
    (
        "Puzzler",
        "[NPC] Puzzler: Nice! Here, have some Mithril Powder!",
    ),
    ("Experiments", "You claimed the * rewards!"),
];
/// Things that change while the player carries them, where they keep their seconds, and how many
/// it takes.
const GROWS: &[(&str, &str, f64)] = &[
    (
        "NEW_BOTTLE_OF_JYRRE",
        "bottle_of_jyrre_seconds",
        300. * 3600.,
    ),
    ("DARK_CACAO_TRUFFLE", "seconds_held", 300. * 3600.),
    ("DISCRITE", "rift_discrite_seconds", 300. * 3600.),
];
/// The day in New York, by which Hypixel starts its days.
fn today(clock: f64) -> i64 {
    ((clock - 5. * 3600.) / DAY).floor() as i64
}
impl Timers {
    /// Something ends in so many seconds. It goes on while the game is closed.
    fn set(c: &mut Ctx, group: &str, name: &str, seconds: f64) {
        let ends = c.seen.clock + seconds;
        c.room("ends").insert(name.into(), json!([group, ends]));
    }
}
impl Feature for Timers {
    fn id(&self) -> &'static str {
        "sky_timers"
    }
    fn tick(&mut self, c: &mut Ctx) {
        let clock = c.seen.clock;
        let ends = c.room("ends").clone();
        for (name, one) in &ends {
            let left = one[1].as_f64().unwrap_or(0.) - clock;
            if left > 0. {
                self.over.remove(name);
                continue;
            }
            let group = one[0].as_str().unwrap_or("");
            if left < -600. || !["own", "cakes", "jerry", "ubik", "isle"].contains(&group) {
                c.room("ends").remove(name);
            }
            if left > -5. && self.over.insert(name.clone()) && (group == "own" || c.on(group)) {
                c.alert(name.clone(), WARN);
            }
        }
        // The last lines of the player list name what the player drank.
        if c.on("potions") && c.once("potions", 2.) {
            for line in &c.seen.below {
                let line = line.trim();
                let Some((name, time)) = line.rsplit_once(' ') else {
                    continue;
                };
                let long = time.contains(':') || time.ends_with(['s', 'm', 'h']);
                if long
                    && name.len() < 40
                    && !name.contains(['!', '(', '.'])
                    && !name.starts_with("God Potion")
                    && let Some(left) = text::seconds(time).filter(|s| *s > 0)
                {
                    Self::set(c, "potions", name, f64::from(left));
                }
            }
        }
    }
    fn chat(&mut self, c: &mut Ctx, text: &str) {
        let day = today(c.seen.clock);
        for (name, form) in DAILY {
            if is(text, form) {
                c.room("done").insert(name.to_string(), day.into());
            }
        }
        for form in [
            "Big Yum! You refresh +* for * hours!",
            "Yum! You gain +* for * hours!",
        ] {
            if let Some(l) = like(text, form) {
                let hours = l[1].parse().unwrap_or(48.);
                Self::set(c, "cakes", &format!("Cake: {}", l[0]), hours * 3600.);
            }
        }
        if is(text, "☺ * a * Jerry!*") || is(text, "☺ You discovered a * Jerry!*") {
            Self::set(c, "jerry", "Next Jerry", 360.);
        }
        if let Some(l) = like(text, "* DOWN!")
            && c.seen.island() == "Crimson Isle"
        {
            Self::set(c, "isle", &text::title(&l[0].trim().to_lowercase()), 120.);
        }
        if let Some(l) = like(text, "SPLIT! You need to wait * before you can play again.")
            && let Some(left) = text::seconds(l[0])
        {
            Self::set(c, "ubik", "Ubik's Cube", f64::from(left));
        }
        if text.starts_with("SPLIT!") || text.starts_with("STEAL!") || text.starts_with("YOINK!") {
            Self::set(c, "ubik", "Ubik's Cube", 7200.);
        }
    }
    fn menu(&mut self, c: &mut Ctx, menu: &Menu) {
        for (_, thing) in menu.all() {
            if menu.title == "Stonks Auction"
                && let Some(left) = thing.line("Auction ends in ").and_then(text::seconds)
            {
                Self::set(c, "stonks", "Stonks Auction", f64::from(left));
            }
            if menu.title.contains("Beacon")
                && let Some(left) = thing.line("Power Remaining: ").and_then(text::seconds)
            {
                Self::set(c, "beacon", "Beacon", f64::from(left));
            }
        }
    }
    fn rows(&mut self, c: &mut Ctx, out: &mut Vec<Row>) {
        let seen = c.seen;
        if c.on("placed") {
            for b in &seen.beings {
                let known = [
                    "Umberella",
                    "Black Hole",
                    "Lantern",
                    "flux",
                    "Mana Flux",
                    "Radiant",
                    "Will-o'-wisp",
                    "Flare",
                ];
                if let Some(l) = like(&b.name, "* *s")
                    && known.iter().any(|k| b.name.contains(k))
                    && far(b.at, seen.me.at) < 40.
                {
                    let (name, left) = b.name.rsplit_once(' ').unwrap_or((l[0], l[1]));
                    row(out, name, left);
                }
            }
        }
        if c.on("auction") {
            // Every third midnight of SkyBlock, which is each hour at five to.
            let left = (55. * 60. - seen.clock.rem_euclid(3600.)).rem_euclid(3600.);
            let soon = left < 300.;
            tinted(
                out,
                if soon { WARN_ROW } else { None },
                "Dark Auction",
                span(left),
            );
        }
        let mut all: Vec<_> = { c.room("ends").iter() }
            .map(|(name, one)| {
                let ends = one[1].as_f64().unwrap_or(0.);
                (
                    ends - seen.clock,
                    name.clone(),
                    one[0].as_str().unwrap_or("").to_string(),
                )
            })
            .collect();
        all.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (left, name, group) in all {
            if group != "own" && !c.on(&group) {
                continue;
            }
            if left > 0. {
                tinted(
                    out,
                    if left < 60. { WARN_ROW } else { None },
                    &name,
                    span(left),
                );
            } else {
                tinted(out, GOOD_ROW, &name, "Now");
            }
        }
        if c.on("grow") {
            for t in seen.bag.iter().flatten() {
                let Some((_, field, all)) = GROWS.iter().find(|g| g.0 == t.plain_id()) else {
                    continue;
                };
                let part = t.number(field) / all;
                if part < 1. {
                    row(out, &t.name, format!("{:.1}%", part * 100.));
                }
            }
        }
        if c.on("daily") {
            let day = today(seen.clock);
            for (name, _) in DAILY {
                if c.room("done").get(*name).and_then(Value::as_i64) != Some(day) {
                    row(out, name, "To do");
                }
            }
        }
    }
    fn screen(&mut self, c: &mut Ctx, out: &mut Vec<Row>) {
        field(out, "What and when, such as Boss 20m", "Remind me");
        let clock = c.seen.clock;
        let all = c.room("ends").clone();
        let own = all.iter().filter(|e| e.1[0] == "own");
        let mut none = true;
        for (name, one) in own {
            none = false;
            row(
                out,
                name,
                span((one[1].as_f64().unwrap_or(0.) - clock).max(0.)),
            );
            button(out, &format!("Forget {name}"));
        }
        if none {
            nothing(out, "Write what to remind you of, and in how long.");
        }
    }
    fn press(&mut self, c: &mut Ctx, button: &str, typed: &str) {
        if let Some(name) = button.strip_prefix("Forget ") {
            c.room("ends").remove(name);
        } else if let Some((name, time)) = typed.trim().rsplit_once(' ') {
            match text::seconds(time).filter(|s| *s > 0) {
                Some(left) => Self::set(c, "own", name, f64::from(left)),
                None => c.alert("The time is missing, such as 20m", WARN),
            }
        }
    }
}
