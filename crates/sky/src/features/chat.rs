//! A quieter chat: whole kinds of messages go, others get a color, and places become marks.
use super::pre::*;

#[derive(Default)]
pub struct Chat {
    last: (String, f64),
    /// Places that players wrote, with the name and when they go.
    places: Vec<(Cell, String, f64)>,
    /// The answer that waits for the key, and until when.
    answer: (String, f64),
}
/// The setting and the forms it takes away.
const KINDS: &[(&str, &[&str])] = &[
    (
        "abilities",
        &[
            "Used *!",
            "Your * hit * enem* for * damage.",
            "There are blocks in the way!",
            "This ability is on cooldown for *",
            "You do not have enough mana to do this!",
            "Not enough mana! *",
            "* is now available!",
            "Your * Ability is ready*",
            "Creeper Veil *activated!",
            "Your * dealt * damage*",
            "No target found!",
            "You aligned *",
        ],
    ),
    (
        "bosses",
        &[
            "[BOSS] *",
            "[CROWD] *",
            "[SKULL] *",
            "[STATUE] Oruo the Omniscient: I *",
        ],
    ),
    (
        "sacks",
        &[
            "[Sacks] *",
            "*was sent to your Sacks!",
            "Your sacks are full*",
        ],
    ),
    (
        "warps",
        &[
            "Warping...",
            "Warping you to your SkyBlock island...",
            "Sending to server *",
            "Request join for *",
            "Queuing... *",
            "Warped to *!",
            "Welcome to Hypixel SkyBlock!",
            "You are playing on profile: *",
            "Profile ID: *",
            "Latest update: *",
            "Starting in *",
            "Couldn't warp you! Try again later*",
            "* is a non-PvP area!",
        ],
    ),
    (
        "combat",
        &[
            "* Kill Combo*",
            "Your Kill Combo has expired! *",
            "Your * Combo *",
            "You were hit by *",
            "* hit you for * damage*",
            "* struck you for * damage*",
            "You have * unclaimed *",
        ],
    ),
    (
        "bank",
        &[
            "Depositing coins...",
            "Withdrawing coins...",
            "Putting coins in escrow...",
            "Putting item in escrow...",
            "Setting up the auction...",
            "Processing purchase...",
            "Processing bid...",
            "Claiming BIN auction...",
            "[Bazaar] Putting *",
            "[Bazaar] Executing *",
            "[Bazaar] Submitting *",
            "[Bazaar] Claiming *",
            "[Bazaar] Cancelling *",
            "Visit the Auction House to collect your item!",
        ],
    ),
    (
        "events",
        &[
            "*FIRE SALE*",
            "HOPPITY'S HUNT A * has appeared!",
            "Hoppity's Hunt has begun! *",
            "You haven't claimed your * Rewards yet!",
            "*[SKYBLOCK]*",
            "♨ *",
            "*Jerry Island*",
        ],
    ),
    (
        "trees",
        &[
            "You cannot damage a tree while it is regenerating!",
            "The toughness of this tree is way too high!",
            "You cannot mine this close to an entrance!",
        ],
    ),
    (
        "tips",
        &[
            "Tip: *",
            "Watch your step! *",
            "It is not allowed to *",
            "Slow down! *",
            "Whow! Slow down there!",
            "Please wait a few seconds *",
        ],
    ),
    (
        "lobby",
        &[
            "*joined the lobby!*",
            "* found a * Mystery Box!",
            "*Mystery Dust!",
            "[WATCHDOG *",
            "Watchdog has banned *",
            "Staff have banned *",
            "Blacklisted modifications *",
        ],
    ),
    ("puzzler", &["[NPC] *"]),
];
/// Words such as `sell; buy *` that the player wrote into a setting.
fn rules(all: &str) -> impl Iterator<Item = String> {
    all.split(';')
        .map(|r| r.trim().to_lowercase())
        .filter(|r| !r.is_empty())
}
fn fits(text: &str, rule: &str) -> bool {
    if rule.contains('*') {
        is(text, rule)
    } else {
        text.contains(rule)
    }
}
/// x: 12, y: 70, z: -30 and 12 70 -30 as a place.
pub fn found(text: &str) -> Option<Cell> {
    let mut all = Vec::new();
    for word in text.split(|c: char| !(c.is_ascii_digit() || c == '-' || c == '.')) {
        match word.trim_end_matches('.').parse::<f64>() {
            Ok(n) if n.abs() < 5000. => all.push(n.floor() as i32),
            _ => {}
        }
    }
    let named = text.contains("x:") || text.contains("x=");
    let [x, y, z] = all.get(..3)?.try_into().ok()?;
    let bare = all.len() == 3 && !text.chars().any(|c| c.is_ascii_alphabetic());
    ((named || bare) && (0..256).contains(&y)).then_some([x, y, z])
}
impl Chat {
    fn ad(c: &Ctx, text: &str) -> bool {
        let text = text.to_lowercase();
        let words: Vec<&str> = text.split(|c: char| !c.is_alphanumeric()).collect();
        let all = c.facts.table("sh/PlayerChatFilter")["filters"].as_array();
        let list = |f: &Value, name: &str| -> Vec<String> {
            let all = f[name].as_array().into_iter().flatten();
            all.filter_map(|w| Some(w.as_str()?.to_lowercase()))
                .collect()
        };
        let known = [
            "lowball", "buying", "selling", "my ah", "/visit", "visit me",
        ];
        known.iter().any(|k| text.contains(k))
            || all.into_iter().flatten().any(|f| {
                list(f, "contains").iter().any(|w| text.contains(w))
                    || list(f, "containsWord")
                        .iter()
                        .any(|w| words.contains(&&**w))
            })
    }
}
impl Feature for Chat {
    fn id(&self) -> &'static str {
        "sky_chat"
    }
    fn hides(&mut self, c: &mut Ctx, message: &Message) -> bool {
        let text = message.text.trim();
        let low = text.to_lowercase();
        let speaker = text::speaker(text);
        let mine = message.by == c.seen.me.name && !c.seen.me.name.is_empty();
        if rules(c.word("ring")).any(|r| fits(&low, &r)) && !mine {
            c.alert(text.chars().take(60).collect::<String>(), WARN);
        }
        if let Some(s) = speaker.filter(|_| !mine) {
            if c.on("places")
                && let Some(at) = found(s.said)
            {
                let until = c.now + c.num("stay") * 60.;
                self.places.retain(|p| p.1 != s.name);
                self.places.push((at, s.name.into(), until));
            }
            if s.place == "Party" && c.on("ask") {
                let [x, y, z] = c.seen.me.at.map(|n| n.floor() as i32);
                let answer = match &*s.said.to_lowercase() {
                    "!ping" => format!("Ping: {:.0} ms", c.seen.ping),
                    "!coords" | "!cords" => format!("x: {x}, y: {y}, z: {z}"),
                    "!area" | "!where" => c.seen.area().to_string(),
                    _ => String::new(),
                };
                if !answer.is_empty() {
                    let name = kestrel_plugins::panel::key_name(c.num("send") as i32);
                    c.say(format!("Press {name} to answer {}: {answer}", s.name));
                    self.answer = (answer, c.now + 15.);
                }
            }
        }
        if rules(c.word("hide")).any(|r| fits(&low, &r)) {
            return true;
        }
        if let Some(s) = speaker {
            return !mine && s.place.is_empty() && c.on("ads") && Self::ad(c, s.said);
        }
        for (setting, forms) in KINDS {
            if c.on(setting) && forms.iter().any(|f| is(text, f)) {
                return true;
            }
        }
        if text.is_empty() {
            return false;
        }
        // The same again right after it, as long as nobody wrote it.
        let same = self.last.0 == text && c.now - self.last.1 < c.num("again");
        self.last = (text.into(), if same { self.last.1 } else { c.now });
        same
    }
    fn tints(&mut self, c: &mut Ctx, message: &Message) -> Option<u32> {
        let speaker = text::speaker(message.text.trim())?;
        if !c.on("colors") {
            return None;
        }
        let setting = match speaker.place {
            "Party" => "party",
            "Guild" | "Officer" => "guild",
            "Co-op" => "coop",
            "From" | "To" => "private",
            _ if speaker.signs.contains('♲') && c.on("ironman") => return Some(GRAY),
            _ => return None,
        };
        Some(c.color(setting))
    }
    fn tick(&mut self, c: &mut Ctx) {
        if c.hit("send") && !self.answer.0.is_empty() && c.now < self.answer.1 {
            let text = std::mem::take(&mut self.answer.0);
            c.run(format!("/pc {text}"));
        }
        let at = c.seen.me.at;
        // Whoever gets there doesn't need it any more.
        self.places
            .retain(|p| c.now < p.2 && far(at, middle(p.0)) > 5.);
        for (place, name, _) in &self.places {
            let away = far(at, middle(*place));
            c.place(*place, &format!("{name}, {away:.0} m"), BLUE);
        }
    }
    fn arrived(&mut self, _: &mut Ctx) {
        self.places.clear();
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn places_are_found_in_what_players_write() {
        assert_eq!(
            found("x: 12, y: 70, z: -30 | Magma Boss"),
            Some([12, 70, -30])
        );
        assert_eq!(found("-40 65 101"), Some([-40, 65, 101]));
        for none in ["wtb 3 4 5 of these", "1 2", "12 900 1", "gg"] {
            assert_eq!(found(none), None, "{none}");
        }
        assert!(fits("i sell a cake", "sell") && fits("you got 3", "you got *"));
        assert!(!fits("i got 3", "you got *"));
    }
}
