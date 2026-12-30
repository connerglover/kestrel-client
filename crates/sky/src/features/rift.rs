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
    /// The pane that the time gun is held on, since when, and how long it takes.
    gun: Option<(Cell, f64, f64)>,
    /// When it was used last.
    shot: f64,
    /// Panes on the mountain that will vanish, and since when.
    panes: BTreeMap<Cell, f64>,
    /// Creatures of lapis from the head to the tail, and when each moved last.
    snakes: Vec<(Vec<Cell>, f64)>,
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
        if let Some((at, from, takes)) = self.gun {
            // The game says it again and again while the button is down.
            if c.now - self.shot > 0.4 {
                self.gun = None;
            } else if c.on("timite") && c.now - from < takes {
                c.label(middle(at), format!("{:.1}", takes - (c.now - from)), BLUE);
            }
        }
        let world = c.world;
        self.panes
            .retain(|at, _| world.block(*at).name == "blue_stained_glass_pane");
        for (at, from) in &self.panes {
            let left = 31. - (c.now - from);
            if left < 6. && c.on("timite") {
                c.label(middle(*at), format!("{:.0} s", left.max(0.)), BAD);
            }
        }
        self.snakes
            .retain(|s| world.block(s.0[0]).name == "lapis_block");
        let snakes = c.on("snakes");
        for (snake, moved) in self.snakes.iter().filter(|_| snakes) {
            let calm = c.now - moved > 0.2;
            let [head, .., tail] = snake[..] else {
                continue;
            };
            c.cube(head, if calm { GOOD } else { WARN }, false);
            if calm {
                c.cube(tail, BLUE, false);
                c.label(middle(tail), "Break here", BLUE);
            } else {
                c.label(middle(head), "Calm it here", WARN);
            }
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
            } => {
                let block = c.world.block(*at);
                if block.is("button") {
                    self.pressed.insert(*at);
                }
                let step = match &*block.name {
                    "blue_stained_glass_pane" => 1.8,
                    "light_blue_stained_glass_pane" => 2.,
                    _ => return,
                };
                if c.seen.held().is_some_and(|t| t.plain_id() == "TIME_GUN") {
                    if self.gun.is_none_or(|g| g.0 != *at || g.2 != step) {
                        self.gun = Some((*at, c.now, step));
                    }
                    self.shot = c.now;
                }
            }
            Event::Particle { kind, at, .. } if kind == "firework" || kind == "witch" => {
                let bush = c.world.block(cell(*at)).is("dead_bush")
                    || c.world
                        .block(cell([at[0], at[1] - 1., at[2]]))
                        .is("farmland");
                if bush && c.seen.area().contains("Dreadfarm") {
                    self.berberis = Some((*at, c.now));
                }
            }
            Event::Changed { at, to, .. } if to.name == "blue_stained_glass_pane" => {
                self.panes.insert(*at, c.now);
            }
            Event::Changed { at, to, .. }
                if to.name == "lapis_block" && c.seen.area().contains("Living") =>
            {
                // It grows at its head, and loses blocks at its tail.
                let near = |s: &&mut (Vec<Cell>, f64)| far(middle(s.0[0]), middle(*at)) < 1.74;
                match self.snakes.iter_mut().find(near) {
                    Some(snake) => {
                        if !snake.0.contains(at) {
                            snake.0.insert(0, *at);
                        }
                        snake.1 = c.now;
                    }
                    None => self.snakes.push((vec![*at], c.now)),
                }
            }
            Event::Changed { at, from, .. } if from.name == "lapis_block" => {
                for snake in &mut self.snakes {
                    snake.0.retain(|b| b != at);
                }
                self.snakes.retain(|s| !s.0.is_empty());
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{Try, block, thing};
    use std::sync::Arc;

    fn there(area: &str) -> Try {
        let mut t = Try::new(&["sky_rift"]);
        let sky = &mut t.sky.seen().sky;
        sky.island = kestrel_plugins::live::Text::new("The Rift");
        sky.area = kestrel_plugins::live::Text::new(area);
        t
    }
    fn became(t: &mut Try, at: Cell, from: &str, to: &str) {
        t.world.0.insert(at, block(to));
        t.hear(Event::Changed {
            at,
            from: block(from),
            to: block(to),
        });
    }
    #[test]
    fn a_snake_breaks_at_its_tail() {
        let mut t = there("Living Cave");
        for x in 0..3 {
            became(&mut t, [x, 64, 0], "stone", "lapis_block");
        }
        assert_eq!(t.tick().labels(), ["Calm it here"]);
        assert_eq!(t.wait(1.).labels(), ["Break here"]);
        let tail = Shape::Cube([[0., 64., 0.], [1., 65., 1.]], 0.25);
        assert!(t.sky.shown().marks.iter().any(|m| m.shape == tail));
        // Without its tail there are two blocks left, and then only the head.
        became(&mut t, [0, 64, 0], "lapis_block", "stone");
        became(&mut t, [1, 64, 0], "lapis_block", "stone");
        assert!(t.wait(1.).labels().is_empty());
    }
    #[test]
    fn panes_say_when_they_are_done() {
        let mut t = there("Mountaintop");
        let gun = thing("Time Gun", json!({"id": "TIME_GUN"}), &[]);
        t.sky.seen().bag[0] = Some(Arc::new(gun));
        let at = [3, 64, 0];
        t.world.0.insert(at, block("light_blue_stained_glass_pane"));
        for _ in 0..3 {
            t.hear(Event::Use {
                block: Some(at),
                being: None,
            });
            t.wait(0.2);
        }
        assert_eq!(t.labels(), ["1.2"]);
        became(
            &mut t,
            at,
            "light_blue_stained_glass_pane",
            "blue_stained_glass_pane",
        );
        assert!(t.wait(20.).labels().is_empty());
        assert_eq!(t.wait(7.).labels(), ["4 s"]);
    }
}
