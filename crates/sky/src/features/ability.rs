//! What the abilities of items do: when they can be used again, and where they reach.
use super::pre::*;

#[derive(Default)]
pub struct Ability {
    /// How many abilities there were, and what was used last.
    used: i32,
    last: Option<(String, f64)>,
    /// Items by their SkyBlock name, when they were used, and when they work again.
    waits: BTreeMap<String, (f64, f64)>,
    /// The same for what saves a life.
    saves: Vec<(&'static str, f64)>,
    souls: Vec<String>,
}
/// What saved the player, and how many seconds later it does so again.
const SAVES: &[(&str, &str, f64)] = &[
    ("Your * Bonzo's Mask saved your life!", "Bonzo's Mask", 180.),
    ("Your Bonzo's Mask saved your life!", "Bonzo's Mask", 180.),
    (
        "Second Wind Activated! Your Spirit Mask saved your life!",
        "Spirit Mask",
        30.,
    ),
    (
        "Your Phoenix Pet saved you from certain death!",
        "Phoenix",
        60.,
    ),
];
/// The seconds that an item's right click takes until it works again.
fn waits(thing: &Thing) -> Option<f64> {
    let from = thing.lore.iter().position(|l| l.contains("RIGHT CLICK"))?;
    let line = thing.lore[from..]
        .iter()
        .find_map(|l| l.trim().strip_prefix("Cooldown: "))?;
    text::num(line)
}
impl Ability {
    fn start(&mut self, c: &Ctx, thing: &Thing) {
        // shortcut: classes and pets that make this shorter aren't known here.
        if let Some(wait) = waits(thing).filter(|w| *w > 0.) {
            let id = thing.plain_id().to_string();
            if self.waits.get(&id).is_none_or(|w| w.1 <= c.now) {
                self.waits.insert(id, (c.now, c.now + wait));
            }
        }
    }
}
impl Feature for Ability {
    fn id(&self) -> &'static str {
        "sky_ability"
    }
    fn hear(&mut self, c: &mut Ctx, event: &Event) {
        if let Event::Use { .. } = event
            && let Some(t) = c.seen.held()
        {
            self.last = Some((t.plain_id().into(), c.now));
            // One that costs mana shows above the hotbar once it worked.
            if !t.has("Mana Cost") {
                self.start(c, t);
            }
        }
    }
    fn tick(&mut self, c: &mut Ctx) {
        let seen = c.seen;
        let me = &seen.me;
        if std::mem::replace(&mut self.used, seen.sky.abilities) < seen.sky.abilities
            && let Some((id, at)) = self.last.clone()
            && c.now - at < 2.
            && let Some(t) = seen.bag.iter().flatten().find(|t| t.plain_id() == id)
        {
            self.start(c, t);
        }
        let ready: Vec<_> = { self.waits.iter() }
            .filter(|w| w.1.1 <= c.now)
            .map(|w| (w.0.clone(), w.1.1 - w.1.0))
            .collect();
        for (id, took) in ready {
            self.waits.remove(&id);
            if c.on("ready") && took >= 10. {
                c.alert(format!("{} is ready", c.name(&id)), GOOD);
            }
        }
        if c.on("items") {
            for (i, t) in seen.bag.iter().enumerate() {
                let wait = t.as_ref().and_then(|t| self.waits.get(t.plain_id()));
                if let Some((_, until)) = wait {
                    let left = until - c.now;
                    let slot = c.slot(i);
                    slot.text = if left < 10. {
                        format!("{left:.1}")
                    } else {
                        format!("{left:.0}")
                    };
                    slot.color = WARN;
                }
            }
        }
        let Some(held) = seen.held() else {
            return;
        };
        let id = held.plain_id();
        if id == "GYROKINETIC_WAND"
            && c.on("gyro")
            && let Some(at) = ray(c.world, me.eye(), me.ahead(), 25.)
        {
            let [x, y, z] = middle(at);
            c.mark(Shape::Ring([x, y + 0.5, z], 10.), PURPLE, false);
        }
        let ether = held.number("ethermerge") > 0. || id == "ETHERWARP_CONDUIT";
        if ether && me.sneaks && c.on("ether") {
            let most = 57. + held.number("tuned_transmission");
            if let Some(at) = ray(c.world, me.eye(), me.ahead(), most) {
                let [x, y, z] = at;
                let fits =
                    c.world.block([x, y + 1, z]).free() && c.world.block([x, y + 2, z]).free();
                c.cube(at, if fits { GOOD } else { BAD }, false);
            }
        }
        if c.on("veil")
            && let Some((from, _)) = self.waits.get("FIRE_VEIL_WAND")
            && c.now - from < 5.
        {
            c.mark(Shape::Ring(me.at, 5.), WARN, false);
        }
    }
    fn chat(&mut self, c: &mut Ctx, text: &str) {
        for (form, name, wait) in SAVES {
            if is(text, form) {
                self.saves.retain(|s| s.0 != *name);
                self.saves.push((name, c.now + wait));
                if c.on("saves") {
                    c.alert(format!("{name} saved you"), BAD);
                }
                break;
            }
        }
        if let Some(l) = like(text, "You have spawned your * soul! (* Mana)") {
            self.souls.push(l[0].into());
        }
        if is(text, "You have despawned your monster*") || is(text, "The Seraph recalled your *") {
            self.souls.clear();
        }
    }
    fn arrived(&mut self, _: &mut Ctx) {
        self.souls.clear();
    }
    fn rows(&mut self, c: &mut Ctx, out: &mut Vec<Row>) {
        self.saves.retain(|s| s.1 > c.now);
        if c.on("saves") {
            for (name, until) in &self.saves {
                tinted(out, WARN_ROW, name, format!("{:.0} s", until - c.now));
            }
        }
        if c.on("souls") && !self.souls.is_empty() {
            row(out, "Souls", self.souls.len());
        }
    }
}
