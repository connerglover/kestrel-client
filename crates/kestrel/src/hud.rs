//! What the game's own HUD would show, in the words that Sparrow's themes read. The places of
//! icons are Minecraft's own, as `mod/src/kestrel/Parts.java` works them out for 1.8.9.
use crate::names::{Names, armor};
use chrono::{Datelike, Local, Timelike};
use kestrel_seam::{
    Hud, Now, Run, Stack, Words,
    live::{self, Game, Named, Text},
};
use serde_json::{Map, Value, json};

/// The game's sixteen colors, and how Sparrow's own look shows them.
const COLORS: [(u32, u32); 16] = [
    (0x000000, 0x5f6675),
    (0x0000aa, 0x6f8fff),
    (0x00aa00, 0x55c46a),
    (0x00aaaa, 0x45b8b8),
    (0xaa0000, 0xe05a5a),
    (0xaa00aa, 0xc070dd),
    (0xffaa00, 0xffb84d),
    (0xaaaaaa, 0xb9bfcc),
    (0x555555, 0x8d95a5),
    (0x5555ff, 0x8a9bff),
    (0x55ff55, 0x7be08a),
    (0x55ffff, 0x7fe3e3),
    (0xff5555, 0xff8585),
    (0xff55ff, 0xff9bf0),
    (0xffff55, 0xffee7d),
    (0xffffff, 0xffffff),
];

/// Text as pieces of one color each.
pub fn spans(runs: &[Run], usual: u32, classic: bool) -> Value {
    let one = |r: &Run| {
        let color = r.color.map_or(usual, |c| {
            let own = COLORS.iter().find(|o| o.0 == c && !classic);
            own.map_or(c, |o| o.1)
        });
        let mut one = json!({
            "text": r.text, "color": format!("#{color:06x}"), "bold": r.bold, "struck": r.struck,
        });
        if r.under {
            one["under"] = true.into();
        }
        if r.slanted {
            one["slanted"] = true.into();
        }
        one
    };
    let seen = runs.iter().filter(|r| !r.text.is_empty());
    seen.map(one).collect()
}
fn words(text: &Words, classic: bool) -> Value {
    json!({"runs": spans(&text.runs, 0xffffff, classic), "wide": text.wide})
}

/// Java's own chance, so that icons shake the way they do in Minecraft.
struct Chance(i64);
impl Chance {
    const TIMES: i64 = 0x5_deec_e66d;
    const ROOM: i64 = (1 << 48) - 1;
    fn new(seed: i64) -> Self {
        Self((seed ^ Self::TIMES) & Self::ROOM)
    }
    fn next(&mut self) -> i32 {
        self.0 = (self.0.wrapping_mul(Self::TIMES).wrapping_add(11)) & Self::ROOM;
        (self.0 >> 17) as i32
    }
    fn below(&mut self, most: i32) -> i32 {
        if most & -most == most {
            return ((i64::from(most) * i64::from(self.next())) >> 31) as i32;
        }
        loop {
            let bits = self.next();
            let value = bits % most;
            if bits.wrapping_sub(value).wrapping_add(most - 1) >= 0 {
                return value;
            }
        }
    }
}

/// An icon: where it is, which parts of the sheet lie on each other there, and how much of it
/// is filled: 0, 1 for a half and 2.
fn icon(x: i32, y: i32, has: i32, kind: &str, parts: &[i32]) -> Value {
    let parts: Vec<_> = parts.iter().filter(|p| **p >= 0).collect();
    json!({"x": x, "y": y, "parts": parts, "has": has.clamp(0, 2), "kind": kind})
}
/// Which of two pictures shows `value` at a place that stands for two points, or none.
fn fill(at: i32, value: i32, full: i32, half: i32) -> i32 {
    match (at * 2 + 1).cmp(&value) {
        std::cmp::Ordering::Less => full,
        std::cmp::Ordering::Equal => half,
        std::cmp::Ordering::Greater => -1,
    }
}

/// What the HUD remembers between the game's steps.
#[derive(Default)]
pub struct Bars {
    health: i32,
    before: i32,
    seen: i32,
    blinks: i32,
    level: Option<i32>,
    rose: i32,
    item: Option<Words>,
    turned: bool,
}
impl Bars {
    /// Another world.
    pub fn forget(&mut self) {
        *self = Self::default();
    }

    /// All of it for `Host::tell`. `classic` is for the look with the game's own colors.
    pub fn game(&mut self, now: &Now, hud: &Hud, game: &Game, classic: bool) -> Value {
        let mut all = Map::new();
        let p = &game.player;
        if !hud.spectator {
            all.insert("hotbar".into(), json!({"slot": game.items.chosen}));
        }
        if let Some((slot, left, text, on)) = &hud.watch {
            let mut words = words(text, classic);
            words["left"] = 1.into();
            all.insert(
                "watch".into(),
                json!({"slot": slot, "left": (left * 10.).round() / 10., "words": words, "on": on}),
            );
        }
        if hud.bars {
            self.bars(&mut all, now, hud, game);
        }
        if let Some(part) = hud.jump {
            let fill = (part * 183.) as i32;
            all.insert("jump".into(), json!({"part": part, "fill": fill}));
        } else if hud.bars {
            if self.level.is_some_and(|l| p.level > l) {
                self.rose = hud.tick + 18;
            }
            self.level = Some(p.level);
            all.insert(
                "experience".into(),
                json!({
                    "level": p.level, "part": p.progress, "fill": (p.progress * 183.) as i32,
                    "wide": hud.level_wide, "up": hud.tick < self.rose,
                }),
            );
        }
        if let Some((text, left)) = &hud.item_name {
            if self.item.as_ref() != Some(text) {
                self.turned = !self.turned;
                self.item = Some(text.clone());
            }
            let mut name = words(text, classic);
            name["left"] = json!(left);
            name["low"] = json!(!hud.bars);
            // The other way around with each new name, so a theme can let it come in anew.
            name["turn"] = json!(self.turned);
            if !hud.item_lines.is_empty() {
                name["lines"] = hud.item_lines.iter().map(|l| words(l, classic)).collect();
            }
            all.insert("item_name".into(), name);
        }
        if let Some((text, left)) = &hud.action {
            let mut action = words(text, classic);
            action["left"] = json!(left);
            all.insert("action".into(), action);
        }
        if let Some((title, below, left)) = hud.title.as_ref().filter(|t| t.2 > 0.) {
            let [title, below] = [title, below].map(|t| words(t, classic));
            all.insert(
                "title".into(),
                json!({"title": title, "below": below, "left": left}),
            );
        }
        // shortcut: only the first of several, since looks have one place for a boss.
        if let Some((name, part)) = hud.bosses.first() {
            let mut boss = words(name, classic);
            boss["part"] = json!(part);
            boss["fill"] = json!((part * 183.) as i32);
            all.insert("boss".into(), boss);
        }
        if let Some((title, rows)) = &hud.board {
            let mut board = words(title, classic);
            let [thin, full] = board_wide(title, rows);
            let row = |(name, points): &(Words, Words)| {
                let mut row = words(name, classic);
                let points: String = points.runs.iter().map(|r| &*r.text).collect();
                row["points"] = json!(points);
                row
            };
            board["rows"] = rows.iter().map(row).collect();
            board["thin"] = json!(thin);
            board["full"] = json!(full);
            all.insert("board".into(), board);
        }
        if !hud.pinned.is_empty() {
            let one = |[name, value]: &[String; 2]| json!({"name": name, "value": value});
            all.insert("pinned".into(), hud.pinned.iter().map(one).collect());
        }
        if hud.debug {
            let facts = facts(now, game);
            all.insert(
                "debug".into(),
                json!({"left": [], "right": [], "facts": facts}),
            );
            if !hud.frames.is_empty() {
                all["debug"]["frames"] = json!(hud.frames);
            }
        }
        if hud.sleep > 0. {
            all.insert("overlays".into(), json!({"sleep": hud.sleep}));
        }
        if let Some((server, seconds, again)) = &hud.weak {
            let weak = json!({"server": server, "seconds": seconds, "again": again});
            all.insert("weak".into(), weak);
        }
        json!({"game": all})
    }

    fn bars(&mut self, all: &mut Map<String, Value>, now: &Now, hud: &Hud, game: &Game) {
        let p = &game.player;
        let tick = hud.tick;
        let has = p.health.ceil() as i32;
        let blink = self.blinks > tick && (self.blinks - tick) / 3 % 2 == 1;
        if has != self.health && hud.hurt {
            self.seen = tick;
            self.blinks = tick + if has < self.health { 20 } else { 10 };
        }
        if tick - self.seen > 20 {
            self.before = has;
            self.seen = tick;
        }
        self.health = has;
        let mut chance = Chance::new(i64::from(tick.wrapping_mul(312_871)));
        let (most, extra) = (p.health_most, p.absorption);
        let count = ((most + extra) / 2.).ceil() as i32;
        let rows = ((most + extra) / 20.).ceil() as i32;
        let step = (10 - (rows - 2)).max(3);
        let above = -(rows - 1) * step - 10;

        let effect = |name: &str| now.stuff.effects.iter().any(|e| e.name == name);
        let (poison, wither) = (effect("poison"), effect("wither"));
        let state = match (poison, wither) {
            (true, _) => "poison",
            (_, true) => "wither",
            _ => "",
        };
        let base = 16 + [0, 36, 72][if poison { 1 } else { 2 * usize::from(wither) }];
        let healing = if effect("regeneration") {
            tick % (most + 5.).ceil() as i32
        } else {
            -1
        };
        let mut left = extra;
        let mut hearts = Vec::new();
        for i in (0..count).rev() {
            let mut y = -((i + 10) / 10 - 1) * step;
            if has <= 4 {
                y += chance.below(2);
            }
            if i == healing {
                y -= 2;
            }
            let before = if blink {
                fill(i, self.before, base + 54, base + 63)
            } else {
                -1
            };
            let under = if blink { 25 } else { 16 };
            if left > 0. {
                let half = left == extra && extra % 2. == 1.;
                let (has, part) = if half { (1, 153) } else { (2, 144) };
                left -= 2.;
                let parts = [under, before, base + part];
                hearts.push(icon(i % 10 * 8, y, has, "extra", &parts));
            } else {
                let parts = [under, before, fill(i, has, base + 36, base + 45)];
                hearts.push(icon(i % 10 * 8, y, has - i * 2, "", &parts));
            }
        }
        let down = if hud.hardcore { 45 } else { 0 };
        all.insert(
            "health".into(),
            json!({
                "value": has, "most": most, "extra": extra, "state": state, "blink": blink,
                "down": down, "icons": hearts,
            }),
        );

        if p.armor > 0 {
            let pieces = now.stuff.armor.iter().filter_map(|s| armor(&s.name));
            let made: Vec<_> = pieces.flat_map(|(n, made)| vec![made; n]).collect();
            let icons = (0..10).map(|i| {
                let part = fill(i, p.armor, 34, 25);
                let part = if part < 0 { 16 } else { part };
                let mut one = icon(i * 8, above, p.armor - i * 2, "", &[part]);
                let halves = made.iter().skip(i as usize * 2).take(2);
                one["made"] = halves.copied().collect();
                one
            });
            let icons: Vec<_> = icons.collect();
            all.insert("armor".into(), json!({"value": p.armor, "icons": icons}));
        }

        if let Some([health, most]) = hud.mount {
            let value = health.ceil() as i32;
            let count = (((most + 0.5) as i32) / 2).min(30);
            let icons = (0..count).map(|i| {
                let parts = [52, fill(i, value, 88, 97)];
                icon(173 - i % 10 * 8, -(i / 10) * 10, value - i * 2, "", &parts)
            });
            let icons: Vec<_> = icons.collect();
            all.insert(
                "mount".into(),
                json!({"value": value, "most": most, "icons": icons}),
            );
        } else {
            let hungry = effect("hunger");
            let shakes = p.saturation <= 0. && tick % (p.hunger * 3 + 1).max(1) == 0;
            let base = if hungry { 52 } else { 16 };
            let under = if hungry { 133 } else { 16 };
            let icons = (0..10).map(|i| {
                let y = if shakes { chance.below(3) - 1 } else { 0 };
                let parts = [under, fill(i, p.hunger, base + 36, base + 45)];
                icon(173 - i * 8, y, p.hunger - i * 2, "", &parts)
            });
            let icons: Vec<_> = icons.collect();
            let mut food = json!({
                "value": p.hunger, "hungry": hungry, "rich": p.saturation, "icons": icons,
            });
            if let Some((full, rich)) = hud.meal.filter(|_| p.hunger < 20) {
                let most = (p.hunger + full).min(20);
                // It gets lighter and darker every 1.2 seconds.
                let turn = f64::from(tick % 24) / 24. * std::f64::consts::TAU;
                food["most"] = most.into();
                food["richest"] = (p.saturation + rich).min(most as f32).into();
                food["glow"] = ((6. + 3. * turn.sin()).round() / 10.).into();
            }
            all.insert("food".into(), food);
        }

        if hud.under || p.air < 300 {
            let up = |n: i32| (f64::from(n) * 10. / 300.).ceil() as i32;
            let (full, count) = (up(p.air - 2), up(p.air));
            let icons = (0..count).map(|i| {
                let (has, part) = if i < full { (2, 16) } else { (1, 25) };
                icon(173 - i * 8, above, has, "", &[part])
            });
            let icons: Vec<_> = icons.collect();
            let value = p.air.max(0) as f32 / 300.;
            all.insert("air".into(), json!({"value": value, "icons": icons}));
        }
    }
}

/// How wide the scoreboard is without its points and with them.
pub fn board_wide(title: &Words, rows: &[(Words, Words)]) -> [f32; 2] {
    let most =
        |wide: &dyn Fn(&(Words, Words)) -> f32| rows.iter().map(wide).fold(title.wide, f32::max);
    // Two dots and a space are eight of the game's pixels wide.
    [most(&|r| r.0.wide), most(&|r| r.0.wide + 8. + r.1.wide)]
}

fn three<T: ToString>(all: [T; 3]) -> Value {
    all.iter().map(ToString::to_string).collect()
}
/// What F3 can say, by the names of `plugins/client/debug.rs`.
fn facts(now: &Now, g: &Game) -> Value {
    let p = &g.player;
    let whole = [p.x, p.y, p.z].map(|n| n.floor() as i32);
    let ways = [
        "South (towards positive Z)",
        "West (towards negative X)",
        "North (towards negative Z)",
        "East (towards positive X)",
    ];
    let yaw = (p.yaw + 180.).rem_euclid(360.) - 180.;
    let mut all = json!({
        "mc_version": "26.4.1",
        "mc_mode": now.mode,
        "fps_now": format!("{} FPS", g.always.fps),
        "pos_exact": three([p.x, p.y, p.z].map(|n| format!("{n:.3}"))),
        "pos_block": three(whole),
        "pos_chunk": three(whole.map(|n| n >> 4)),
        "pos_inside": three(whole.map(|n| n & 15)),
        "chk_drawn": g.world.chunks.to_string(),
        "loc_world": match p.dimension { -1 => "Nether", 1 => "The End", _ => "Overworld" },
        "loc_day": format!("{}, {} ticks", g.world.age / 24_000, g.world.time),
        "loc_facing": ways[((p.yaw / 90.).round() as i32).rem_euclid(4) as usize],
        "loc_turn": format!("{yaw:.1} across, {:.1} down", p.pitch),
        "loc_light": g.world.light.to_string(),
        "loc_biome": g.world.biome.str(),
        "ent_drawn": g.world.entities.to_string(),
        "srv_players": g.server.players.to_string(),
        "sys_screen": format!("{} x {}", now.size[0], now.size[1]),
    });
    if g.server.on != 0 {
        all["srv_name"] = g.server.address.str().into();
        all["srv_ping"] = format!("{} ms", g.server.ping).into();
    } else {
        all["srv_name"] = "Your own world".into();
    }
    if !now.stuff.block.name.is_empty() {
        all["aim_name"] = json!(now.stuff.block.name);
        all["aim_block"] = three([g.block.x, g.block.y, g.block.z]);
    }
    all
}

/// Fill in what plugins know by numbers. `wishes` are the items that Sparrow's counter counts.
pub fn number(now: &mut Now, names: &mut Names, wishes: &str) -> Vec<Named> {
    let Now { live, stuff, .. } = now;
    let Some(g) = live else {
        return Vec::new();
    };
    let time = Local::now();
    g.always.year = time.year();
    g.always.month = time.month() as i32;
    g.always.day = time.day() as i32;
    g.always.weekday = time.weekday().num_days_from_sunday() as i32;
    g.always.hour = time.hour() as i32;
    g.always.minute = time.minute() as i32;
    g.always.second = time.second() as i32;

    let mut item = |s: &Stack| {
        let (id, kind) = names.item(&s.name);
        live::Item {
            id,
            kind,
            count: s.count,
            left: s.whole - s.damage,
            whole: s.whole,
            name: Text::new(&s.title),
        }
    };
    g.items.hand = item(&stuff.hand);
    g.items.armor = std::array::from_fn(|i| item(&stuff.armor[i]));
    let block = item(&stuff.block);
    g.block.id = block.id;
    g.block.item = block.id;
    g.block.kind = block.kind;
    g.block.name = block.name;
    let mut named: Vec<Named> = Vec::new();
    for (to, from) in g.items.slots.iter_mut().zip(&stuff.slots) {
        let (id, kind) = names.item(&from.name);
        *to = live::Slot {
            id,
            kind,
            count: from.count,
        };
        if id != 0 && !named.iter().any(|n| (n.id, n.kind) == (id, kind)) {
            named.push(Named {
                id,
                kind,
                color: from.color as i32,
                name: Text::new(&from.title),
            });
        }
    }
    for (to, from) in g.items.effects.iter_mut().zip(&stuff.effects) {
        *to = live::Effect {
            id: names.effect(&from.name),
            level: from.level,
            seconds: if from.ticks < 0 { i32::MAX } else { from.ticks / 20 },
            name: Text::new(&from.title),
        };
    }
    let mut carried = |name: &str, one: bool| {
        let all = stuff.slots.iter().chain([&stuff.other]);
        let count: i32 = all.filter(|s| s.name == name).map(|s| s.count).sum();
        let (id, kind) = names.item(name);
        let id = if one && count == 0 { 0 } else { id };
        live::Slot { id, kind, count }
    };
    g.duel.totems = carried("minecraft:totem_of_undying", false);
    g.duel.rockets = carried("minecraft:firework_rocket", false);
    let shields = [&stuff.hand, &stuff.other].map(|s| s.name == "minecraft:shield");
    if shields.contains(&true) {
        g.duel.shield = carried("minecraft:shield", true);
    }
    for (to, (name, [left, whole])) in g.duel.waits.iter_mut().zip(&stuff.waits) {
        let (id, kind) = names.item(name);
        (to.id, to.kind, to.left, to.whole) = (id, kind, *left, *whole);
    }
    let wishes = wishes.split(',').map(|w| w.trim().to_lowercase());
    let wishes = wishes.filter(|w| !w.is_empty());
    for (to, wish) in g.extra.counted.iter_mut().zip(wishes) {
        let id = format!("minecraft:{}", wish.replace(' ', "_"));
        let mut same = { stuff.slots.iter().chain([&stuff.other]) }
            .filter(|s| s.name == id || s.title.to_lowercase() == wish)
            .peekable();
        let (id, kind) = names.item(same.peek().map_or(&id, |s| &s.name));
        let count = same.map(|s| s.count).sum();
        *to = live::Slot { id, kind, count };
    }
    // Armor alone, the way 1.8.9 counts it, without what enchantments add.
    g.extra.guard = (g.player.armor * 4).min(80);
    named
}

#[cfg(test)]
mod tests {
    use super::*;

    fn step(bars: &mut Bars, health: f32, extra: f32, tick: i32) -> Value {
        let mut game = Game::default();
        game.player.health = health;
        game.player.health_most = 20.;
        game.player.absorption = extra;
        game.player.hunger = 7;
        game.player.saturation = 1.;
        game.player.air = 300;
        game.player.armor = 3;
        let hud = Hud {
            tick,
            bars: true,
            hurt: true,
            ..Hud::default()
        };
        let mut now = Now::default();
        now.stuff.armor[3].name = "minecraft:diamond_boots".into();
        bars.game(&now, &hud, &game, true)["game"].take()
    }

    #[test]
    fn hearts_armor_and_food_lie_where_minecraft_puts_them() {
        let mut bars = Bars::default();
        step(&mut bars, 20., 0., 100);
        let game = step(&mut bars, 13., 4., 200);
        let hearts = game["health"]["icons"].as_array().unwrap();
        assert_eq!(hearts.len(), 12);
        // From the last one: two gold ones in a second row, then the seventh is half full.
        assert_eq!(hearts[0]["y"], -10);
        assert_eq!(hearts[0]["kind"], "extra");
        assert_eq!(hearts[5]["parts"], json!([16, 61]));
        assert_eq!(hearts[5]["has"], 1);
        assert_eq!(hearts[11]["parts"], json!([16, 52]));
        let armor = game["armor"]["icons"].as_array().unwrap();
        assert_eq!(armor[0]["y"], -20);
        assert_eq!(armor[1]["parts"], json!([25]));
        assert_eq!(armor[1]["made"], json!(["diamond"]));
        let food = game["food"]["icons"].as_array().unwrap();
        assert_eq!(food[3]["parts"], json!([16, 61]));
        assert_eq!(food[0]["x"], 173);
        assert!(game["air"].is_null());
        // The loss blinks for a second.
        assert_eq!(step(&mut bars, 13., 0., 203)["health"]["blink"], true);
        assert_eq!(step(&mut bars, 13., 0., 230)["health"]["blink"], false);
    }

    #[test]
    fn chance_is_the_same_as_in_java() {
        // new Random(42): nextInt(10) gives 0, 3, 8 and nextInt(2) from a new one 1.
        let mut chance = Chance::new(42);
        assert_eq!([(); 3].map(|()| chance.below(10)), [0, 3, 8]);
        assert_eq!(Chance::new(42).below(2), 1);
    }
}
