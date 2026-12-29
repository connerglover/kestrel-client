//! The Rift: souls, effigies, the Mirrorverse and the creatures that hide there.
use super::pre::*;

#[derive(Default)]
pub struct Rift {
    /// How far the dance is.
    dance: usize,
    /// Buttons that were pressed.
    pressed: BTreeSet<Cell>,
    berberis: Option<(Place, f64)>,
    metal: Option<(Cell, f64)>,
    race: Option<f64>,
}
/// Ways that never change.
const WAYS: &[&str] = &[
    "sh/RiftLavaMazeParkour",
    "sh/RiftUpsideDownParkour",
    "sh/RiftTubulator",
];

fn list(all: &Value) -> Vec<Cell> {
    all.as_array()
        .into_iter()
        .flatten()
        .filter_map(|p| place(p.as_str()?))
        .collect()
}
fn souls(c: &Ctx) -> Vec<(String, Cell)> {
    let areas = c.facts.table("sh/EnigmaSouls")["areas"].as_object();
    let all = areas
        .into_iter()
        .flatten()
        .flat_map(|a| a.1.as_array().into_iter().flatten());
    all.filter_map(|s| {
        Some((
            s["name"].as_str()?.to_string(),
            place(s["position"].as_str()?)?,
        ))
    })
    .collect()
}
impl Feature for Rift {
    fn id(&self) -> &'static str {
        "sky_rift"
    }
    fn arrived(&mut self, _: &mut Ctx) {
        *self = Self::default();
    }
    fn tick(&mut self, c: &mut Ctx) {
        let seen = c.seen;
        if !seen.island().contains("Rift") {
            return;
        }
        let (me, area) = (seen.me.at, seen.area());
        if c.on("souls") {
            let had = c.room("souls").clone();
            for (name, at) in souls(c).into_iter().filter(|s| !had.contains_key(&s.0)) {
                if far(middle(at), me) < 120. {
                    c.place(at, &name, PURPLE);
                }
            }
        }
        if c.on("effigies") && !seen.line("Effigies:").is_empty() {
            for (i, at) in list(&c.facts.table("sh/RiftEffigies")["locations"])
                .into_iter()
                .enumerate()
            {
                // A broken one says when it comes back.
                let on = middle(at);
                let gone = seen
                    .beings
                    .iter()
                    .find_map(|b| like(&b.name, "Respawn *").filter(|_| far(b.at, on) < 6.));
                let name = gone.as_ref().map_or(format!("Effigy {}", i + 1), |l| {
                    l[0].replace(" (or click!)", "")
                });
                c.label(
                    [on[0], on[1] + 2., on[2]],
                    name,
                    if gone.is_some() { GRAY } else { WARN },
                );
            }
        }
        if area.contains("Mirrorverse") && c.on("mirror") {
            for file in WAYS {
                let way = list(&c.facts.table(file)["locations"]);
                if way.iter().any(|p| far(middle(*p), me) < 6.) {
                    c.route(&way, 4);
                }
            }
        }
        if self.race.is_some() && c.on("race") {
            c.route(&list(&c.facts.table("sh/rift/RiftRace")["locations"]), 6);
        }
        if c.on("buttons")
            && (area.contains("Dreadfarm")
                || area.contains("Village")
                || area.contains("Mirrorverse"))
        {
            let houses = c.facts.table("sh/rift/RiftWoodenButtons")["houses"].as_object();
            let all = houses
                .into_iter()
                .flatten()
                .flat_map(|h| h.1.as_array().into_iter().flatten())
                .flat_map(|h| list(&h["buttons"]));
            for at in all
                .filter(|a| !self.pressed.contains(a) && far(middle(*a), me) < 20.)
                .collect::<Vec<_>>()
            {
                c.cube(at, GOOD, true);
            }
        }
        if let Some((at, _)) = self
            .berberis
            .filter(|b| c.now - b.1 < 5. && c.on("berberis"))
        {
            c.cube(cell(at), PURPLE, false);
            c.label([at[0], at[1] + 1.5, at[2]], "Next", PURPLE);
        }
        if let Some((at, _)) = self.metal.filter(|m| c.now - m.1 < 10. && c.on("metal")) {
            c.cube(at, BLUE, false);
            c.label(middle(at), "Living metal", BLUE);
        }
        let vacuum = seen.held().is_some_and(|t| t.plain_id().contains("VACUUM"));
        for b in &seen.beings {
            match &*b.kind {
                "silverfish" | "spider" | "cave_spider" if vacuum && c.on("vermin") => {
                    c.around(b, GOOD)
                }
                "armor_stand" => {
                    let shy = ["I'm ugly! :(", "Eek!", "Don't look at me!", "Look away!"]
                        .contains(&b.name.trim());
                    if shy && c.on("shy") && far(b.at, me) < 12. {
                        c.alert_every(3., "Look away", BAD);
                    }
                    if b.name.contains("Blobbercyst") && c.on("bacte") {
                        c.label(b.middle(), "Blobbercyst", WARN);
                    }
                }
                _ => {}
            }
        }
        if c.on("time") && seen.sky.rift > 0 && seen.sky.rift < 60 {
            c.alert_every(120., "Less than a minute in the Rift", BAD);
        }
    }
    fn hear(&mut self, c: &mut Ctx, event: &Event) {
        if !c.seen.island().contains("Rift") {
            return;
        }
        match event {
            Event::Sound { name, pitch, .. }
                if c.seen.area().contains("Mirrorverse") && c.on("dance") =>
            {
                if name == "entity.player.burp"
                    || name == "entity.player.levelup" && (pitch - 1.84).abs() < 0.01
                {
                    self.dance = 0;
                } else if name == "block.note_block.bass" && (pitch - 0.698).abs() < 0.01 {
                    self.dance += 1;
                    let next = c.facts.table("sh/DanceRoomInstructions")["instructions"]
                        [self.dance]
                        .as_str();
                    if let Some(next) = next {
                        c.alert_with(text::title(next), GOOD, "");
                    }
                }
            }
            Event::Use {
                block: Some(at), ..
            } if c.world.block(*at).is("button") => _ = self.pressed.insert(*at),
            Event::Particle { kind, at, .. } if kind == "firework" || kind == "witch" => {
                let bush = c.world.block(cell(*at)).is("dead_bush")
                    || c.world
                        .block(cell([at[0], at[1] - 1., at[2]]))
                        .is("farmland");
                if bush && c.seen.area().contains("Dreadfarm") {
                    self.berberis = Some((*at, c.now));
                }
            }
            Event::Changed { at, to, .. }
                if to.is("lapis_ore")
                    && c.seen.area().contains("Living")
                    && far(middle(*at), c.seen.me.at) < 20. =>
            {
                self.metal = Some((*at, c.now));
            }
            _ => {}
        }
    }
    fn chat(&mut self, c: &mut Ctx, text: &str) {
        if text == "SOUL! You unlocked an Enigma Soul!"
            || text == "You have already found that Enigma Soul!"
        {
            let me = c.seen.me.at;
            let near = souls(c)
                .into_iter()
                .min_by(|a, b| far(middle(a.1), me).total_cmp(&far(middle(b.1), me)));
            if let Some((name, _)) = near {
                c.room("souls").insert(name, true.into());
            }
        } else if text.starts_with("RIFT RACING Race started!") {
            self.race = Some(c.now);
        } else if text.starts_with("RIFT RACING Race finished")
            || text.starts_with("RIFT RACING Race cancelled")
        {
            self.race = None;
        } else if text.contains("Get back in the arena or you will DIE") && c.on("bacte") {
            c.alert_every(3., "Back into the arena", BAD);
        }
        for name in ["Fly", "Silverfish", "Spider"] {
            if text.contains("You vacuumed a") && text.contains(name) {
                c.times(name);
            }
        }
        if let Some(l) = like(text, "SPLIT! You need to wait * before you can play again.")
            && let Some(n) = text::seconds(l[0])
        {
            let at = c.seen.clock + f64::from(n);
            c.kept_map().insert("ubik".into(), at.into());
        }
    }
    fn menu(&mut self, c: &mut Ctx, menu: &Menu) {
        // The guide in the game knows which souls are missing.
        if menu.title.ends_with("Enigma Souls") {
            for (i, t) in menu.all() {
                if let Some(name) = t.name.trim_start_matches("✔ ").strip_prefix("Enigma: ") {
                    if t.has("Not completed yet!") {
                        c.paint(MENU + i, BAD);
                        c.room("souls").remove(name);
                    } else {
                        c.room("souls").insert(name.into(), true.into());
                    }
                }
            }
        }
    }
    fn rows(&mut self, c: &mut Ctx, out: &mut Vec<Row>) {
        if !c.seen.island().contains("Rift") {
            return;
        }
        if c.on("vermin") && c.seen.area().contains("Village") {
            c.tally_rows(out);
        }
        if let Some(at) = self.race {
            row(out, "Race", format!("{:.1} s", c.now - at));
        }
    }
}
