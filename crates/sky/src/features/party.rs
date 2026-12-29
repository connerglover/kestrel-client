//! Who is in the party, the menu to find one, and typical scams.
use super::pre::*;

#[derive(Default)]
pub struct Party {
    /// Everyone in it, and what is known about their class. The first one leads.
    people: Vec<(String, String)>,
    ended: f64,
}
/// The name in something like `[MVP+] Wren`.
fn name(text: &str) -> String {
    text.split_whitespace()
        .rfind(|w| !w.starts_with('[') && *w != "●")
        .unwrap_or("")
        .into()
}
impl Party {
    fn join(&mut self, who: &str, class: &str) {
        let who = name(who);
        if who.is_empty() {
            return;
        }
        match self.people.iter_mut().find(|p| p.0 == who) {
            Some(p) if !class.is_empty() => p.1 = class.into(),
            Some(_) => {}
            None => self.people.push((who, class.into())),
        }
    }
    fn leads(&mut self, who: &str) {
        self.join(who, "");
        let who = name(who);
        self.people.sort_by_key(|p| p.0 != who);
    }
}
impl Feature for Party {
    fn id(&self) -> &'static str {
        "sky_party"
    }
    fn tick(&mut self, c: &mut Ctx) {
        // One press of the player's key, and only while the run is over.
        if self.ended > 0. && c.now - self.ended < 120. && c.hit("again") {
            self.ended = 0.;
            c.run("/instancerequeue");
        }
    }
    fn chat(&mut self, c: &mut Ctx, text: &str) {
        let me = c.seen.me.name.clone();
        if let Some(l) = like(
            text,
            "Party Finder > * joined the dungeon group! (* Level *)",
        ) {
            self.join(l[0], &format!("{} {}", l[1], l[2]));
            if c.on("joins") {
                c.alert(format!("{}, {} {}", name(l[0]), l[1], l[2]), GOOD);
            }
            let twice = self.people.iter().filter(|p| p.1.starts_with(l[1])).count();
            if twice > 1 && c.on("joins") {
                c.say(format!("{twice} players are {}.", l[1]));
            }
        } else if let Some(l) = like(text, "Party Finder > * joined the group! (*Combat Level *)") {
            self.join(l[0], &format!("Combat {}", l[2]));
            if c.on("joins") {
                c.alert(format!("{}, combat {}", name(l[0]), l[2]), GOOD);
            }
        } else if let Some(l) = like(text, "* joined the party.") {
            self.join(&me, "");
            self.join(l[0], "");
        } else if let Some(l) = like(text, "You have joined *'* party!") {
            self.people.clear();
            self.leads(l[0]);
            self.join(&me, "");
        } else if let Some(l) = like(text, "You'll be partying with: *") {
            l[0].split(", ").for_each(|p| self.join(p, ""));
        } else if let Some(l) = like(text, "Party Leader: *")
            .or(like(text, "Party Moderators: *"))
            .or(like(text, "Party Members: *"))
        {
            if text.starts_with("Party Leader") {
                self.people.clear();
            }
            l[0].split(" ● ")
                .for_each(|p| self.join(p.trim_end_matches(" ●"), ""));
        } else if let Some(l) = like(text, "The party was transferred to * because * left") {
            self.leads(l[0]);
            let gone = name(l[1]);
            self.people.retain(|p| p.0 != gone);
        } else if let Some(l) = like(text, "The party was transferred to * by *") {
            self.leads(l[0]);
        }
        for form in [
            "* has left the party.",
            "* has been removed from the party.",
            "* was removed from your party because they disconnected.",
            "Kicked * because they were offline.",
        ] {
            if let Some(l) = like(text, form) {
                let gone = name(l[0]);
                self.people.retain(|p| p.0 != gone);
            }
        }
        let over = [
            "You left the party.",
            "The party was disbanded because all invites expired and the party was empty.",
            "You are not currently in a party.",
        ];
        if over.contains(&text)
            || is(text, "* has disbanded the party!")
            || is(text, "You have been kicked from the party by *")
        {
            self.people.clear();
        }
        if text.contains("> EXTRA STATS <") || text.contains("KUUDRA DOWN!") {
            self.ended = c.now;
        }
    }
    fn menu(&mut self, c: &mut Ctx, menu: &Menu) {
        if menu.title != "Party Finder" || !c.on("finder") {
            return;
        }
        let class = c.word("class").to_string();
        for (i, t) in menu.all().filter(|(_, t)| t.name.ends_with("'s Party")) {
            let members = t.lore.iter().filter_map(|l| like(l.trim(), "*: * (*)"));
            let taken = members.filter(|l| l[1] == class).count();
            let cannot =
                t.has("Requires a") || t.has("You are in this party") || t.has("Requires:");
            let color = if cannot {
                BAD
            } else if taken == 0 && class != "Any" {
                GOOD
            } else {
                WARN
            };
            c.paint(MENU + i, color);
            let free = t.lore.iter().filter(|l| l.trim() == "Empty").count();
            c.slot(MENU + i).text = free.to_string();
        }
    }
    fn rows(&mut self, c: &mut Ctx, out: &mut Vec<Row>) {
        if c.on("list") && self.people.len() > 1 {
            for (i, (who, class)) in self.people.iter().enumerate() {
                let value = if class.is_empty() && i == 0 {
                    "Leader"
                } else {
                    class
                };
                row(out, who, value);
            }
        }
    }
    fn screen(&mut self, c: &mut Ctx, out: &mut Vec<Row>) {
        if self.people.len() < 2 {
            nothing(
                out,
                "You are in no party, or it began before you came here.",
            );
            button(out, "Look");
            return;
        }
        for (who, class) in &self.people {
            row(out, who, class);
        }
        button(out, "Look");
        button(out, "Run again");
        button(out, "Warp everyone");
        button(out, "Leave");
        if self.people[0].0 == c.seen.me.name {
            field(out, "Name", "Make them lead");
            field(out, "Name", "Remove them");
        }
    }
    fn press(&mut self, c: &mut Ctx, button: &str, typed: &str) {
        let who = typed.trim();
        let good = !who.is_empty() && who.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
        match button {
            "Look" => c.run("/party list"),
            "Run again" => c.run("/instancerequeue"),
            "Warp everyone" => c.run("/party warp"),
            "Leave" => c.run("/party leave"),
            "Make them lead" if good => c.run(format!("/party transfer {who}")),
            "Remove them" if good => c.run(format!("/party kick {who}")),
            _ => {}
        }
    }
}

/// Typical lies. Everything stays on the player's computer.
#[derive(Default)]
pub struct Scams;
/// Words that stand together in a scam, and what is behind it.
const SCAMS: &[(&[&str], &str)] = &[
    (
        &["coopadd"],
        "Someone in your co-op can take everything you have.",
    ),
    (
        &["coop", "add"],
        "Someone in your co-op can take everything you have.",
    ),
    (&["double", "coins"], "Nobody doubles your coins."),
    (
        &["dupe"],
        "Duping gets you banned, and it is usually a lie.",
    ),
    (&["duplicate", "item"], "Nobody can duplicate your items."),
    (&["give", "back"], "Don't lend what you can't lose."),
    (
        &["collateral"],
        "What someone gives you to be safe can be worth much less.",
    ),
    (
        &["verify", "discord"],
        "Nobody needs your sign-in to verify you. It steals your account.",
    ),
    (
        &["verify", "bot"],
        "Nobody needs your sign-in to verify you. It steals your account.",
    ),
    (
        &["code", "email"],
        "Never give a code from your email to anyone.",
    ),
    (
        &["craft", "for you"],
        "Don't give your items to someone to craft with.",
    ),
    (
        &["quitting", "giveaway"],
        "Giveaways like this are nearly always a lie.",
    ),
    (&["free", "rank"], "Nobody gives away ranks."),
    (&["vote", "for my"], "Links like this steal your account."),
];
/// Why a message is likely a scam.
fn scam(text: &str) -> Option<&'static str> {
    let text = text.to_lowercase();
    let known = SCAMS
        .iter()
        .find(|(words, _)| words.iter().all(|w| text.contains(w)));
    known.map(|k| k.1).or_else(|| {
        let link = [
            "discord.gg",
            "discord.com/invite",
            ".gift",
            "bit.ly",
            "tinyurl",
        ]
        .iter()
        .any(|l| text.contains(l));
        link.then_some("Links from strangers can steal your account.")
    })
}
impl Feature for Scams {
    fn id(&self) -> &'static str {
        "sky_scams"
    }
    fn hear(&mut self, c: &mut Ctx, event: &Event) {
        if let Event::Sent(text) = event
            && text.to_lowercase().starts_with("/coopadd")
        {
            c.alert("Your co-op can take everything", BAD);
            c.say("Whoever you add with /coopadd owns your island and your items too. Only do it with someone you know.");
        }
    }
    fn hides(&mut self, c: &mut Ctx, m: &Message) -> bool {
        // Friends and guilds joke too much for this.
        let who = text::speaker(&m.text).filter(|s| ["", "From", "Party"].contains(&s.place));
        if let Some(who) = who.filter(|w| w.name != c.seen.me.name)
            && (!who.place.is_empty() || c.on("public"))
            && let Some(why) = scam(who.said)
            && c.once(who.name, 60.)
        {
            c.say(format!("Careful with {}: {why}", who.name));
            if c.on("loud") {
                c.alert("This may be a scam", WARN);
            }
        }
        false
    }
    fn tints(&mut self, c: &mut Ctx, m: &Message) -> Option<u32> {
        let who = text::speaker(&m.text).filter(|s| ["", "From", "Party"].contains(&s.place))?;
        (who.name != c.seen.me.name && c.on("color") && scam(who.said).is_some()).then_some(BAD)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::*;

    #[test]
    fn a_party_is_kept_and_lies_are_told() {
        let mut t = Try::new(&["sky_party", "sky_scams"]);
        t.set("sky_party", "list", json!(true));
        t.chat("[MVP+] Kit joined the party.");
        t.chat("Party Finder > Ash joined the dungeon group! (Mage Level 34)");
        t.chat("The party was transferred to [VIP] Kit by Wren");
        assert_eq!(
            t.tick().rows("sky_party"),
            ["Kit: Leader", "Wren: ", "Ash: Mage 34"]
        );
        t.chat("[MVP+] Kit has left the party.");
        assert_eq!(t.tick().rows("sky_party").len(), 2);
        t.alerts();
        assert_eq!(
            t.chat("From [VIP] Bo: do /coopadd Bo for a free hyperion")
                .color,
            Some(BAD)
        );
        assert_eq!(t.sky.shown().notes.len(), 1);
        assert_eq!(t.chat("From [VIP] Bo: hi there").color, None);
    }
}
