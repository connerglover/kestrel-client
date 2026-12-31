//! What Sparrow's plugins for Hypixel SkyBlock see of the game, and how the game shows what they
//! answer. The plugins themselves are in Sparrow's `crates/sky`.
use super::{Game, Screen, kestrel_things::Flag};
use horizon_client::{
    clipboard::Clipboard as _,
    gizmos::{Gizmos, Line as Edge},
    hud::{HudAtlas, HudBatch, rgba},
    item_tooltip::lore_texts,
    items::ItemStack,
    menu::Input,
    text::Text,
};
use horizon_core::nbt::{Compound, Tag};
use horizon_items::equipment::{ARMOR, Equipment, MAINHAND, OFFHAND};
use horizon_world::registry::BlockStateId;
use kestrel_seam::{
    self as seam,
    sky::{
        self, Being, Block, Chart, Event, How, Look, Menu, Message, Paint, Press, Shape, Sky, Thing,
    },
};
use serde_json::Value;
use std::{
    cell::{Cell, RefCell},
    collections::{BTreeMap, BTreeSet, HashMap, HashSet},
    sync::Arc,
    time::{Instant, SystemTime},
};

/// A thing by where its name and its data are, and how many there are.
type Same = (usize, usize, u32);
#[derive(Default)]
struct State {
    ticked: Option<Instant>,
    began: Option<Instant>,
    /// Things of the game with what the plugins see of them. Holding on to the first keeps its
    /// place in memory from being used for another one.
    things: HashMap<Same, (ItemStack, Arc<Thing>)>,
    slots: HashMap<usize, sky::Slot>,
    marks: Vec<sky::Mark>,
    hidden: HashSet<u32>,
    quiet: BTreeSet<String>,
    tint: u32,
    /// What is said in the middle, and when it began.
    alert: Option<(sky::Alert, Instant)>,
    paints: BTreeMap<&'static str, Vec<Paint>>,
    looks: BTreeMap<String, Look>,
    /// The player's things as they look. The first keeps its place in memory here too.
    looked: HashMap<Same, (ItemStack, Option<ItemStack>)>,
}
thread_local! {
    static STATE: RefCell<State> = RefCell::default();
    /// Whether the player is on SkyBlock, so that everything else costs nothing.
    static ON: Cell<bool> = const { Cell::new(false) };
    static LOCKED: Cell<bool> = const { Cell::new(false) };
    static STILL: Cell<bool> = const { Cell::new(false) };
    /// Whether anything looks different, so that everything else costs nothing.
    static LOOKS: Cell<bool> = const { Cell::new(false) };
    /// How many item models the resource packs have, if some are for SkyBlock's own items.
    static PACKS: Cell<usize> = const { Cell::new(0) };
    /// Whether the open menu is a wardrobe that shows its sets on the player.
    static DRESS: Cell<bool> = const { Cell::new(false) };
    /// How large tooltips are, and whether the wheel rolls them.
    static TIPS: Cell<(f32, bool)> = const { Cell::new((1., false)) };
    /// What the player wears in the picture that is drawn now.
    static WORN: RefCell<Option<[Option<ItemStack>; 4]>> = const { RefCell::new(None) };
    /// What comes into the chat now is from the plugins themselves.
    static OWN: Cell<bool> = const { Cell::new(false) };
}
fn state<T>(work: impl FnOnce(&mut State) -> T) -> T {
    STATE.with_borrow_mut(work)
}
fn with<T>(work: impl FnOnce(&mut Sky) -> T) -> Option<T> {
    seam::with(|k| k.sky().map(work)).flatten()
}
/// Works out what is written on a sign that asks for a number.
pub(super) fn sign(lines: &mut [String; 4]) {
    if let Some(answer) = with(|k| k.sign(&lines[..])).flatten() {
        lines[0] = answer;
    }
}
/// Whether the player is on SkyBlock.
pub(super) fn here() -> bool {
    ON.get()
}
/// The pointer stays where it is from one menu to the next.
pub(super) fn still() -> bool {
    STILL.get()
}
pub(super) fn dresses() -> bool {
    ON.get() && DRESS.get()
}
pub(super) fn tips() -> (f32, bool) {
    if ON.get() { TIPS.get() } else { (1., false) }
}
/// Until this is called with None, the player wears this.
pub(super) fn dress(set: Option<[Option<ItemStack>; 4]>) {
    WORN.set(set);
}
/// Namespaces in which resource packs have models for SkyBlock's own names: those for Catharsis,
/// and those for Firmament.
const PACKED: [&str; 2] = ["skyblock", "firmskyblock"];
/// The mouse doesn't turn the player now.
pub(in crate::game) fn locked() -> bool {
    LOCKED.get()
}
pub(super) fn hidden() -> Option<HashSet<u32>> {
    let all = ON.get().then(|| state(|s| s.hidden.clone()));
    all.filter(|h| !h.is_empty())
}
fn same(stack: &ItemStack) -> Same {
    let extra = stack.extra.as_ref().map_or(0, |e| Arc::as_ptr(e) as usize);
    (stack.item.as_ptr() as usize, extra, stack.count)
}
fn look(stack: &ItemStack) -> Option<Look> {
    let Some(Tag::String(id)) = stack.custom_data()?.get(&"uuid".into()) else {
        return None;
    };
    state(|s| s.looks.get(&*id.to_string_lossy()).cloned())
}
fn argb(color: u32) -> u32 {
    0xff00_0000 | color & 0xff_ffff
}
/// Red, green and blue with the strength in the highest byte, as the game's HUD wants it.
fn hud(color: u32, strength: u32) -> u32 {
    let [_, r, g, b] = color.to_be_bytes();
    rgba(r, g, b, strength as u8)
}
fn plain(text: &Text) -> String {
    text.resolve_legacy().plain()
}

fn json(tag: &Tag) -> Value {
    match tag {
        Tag::End => Value::Null,
        Tag::Byte(n) => (*n).into(),
        Tag::Short(n) => (*n).into(),
        Tag::Int(n) => (*n).into(),
        Tag::Long(n) => (*n).into(),
        Tag::Float(n) => f32::from_bits(*n).into(),
        Tag::Double(n) => f64::from_bits(*n).into(),
        Tag::String(s) => s.to_string_lossy().into(),
        Tag::List(all) => all.iter().map(json).collect(),
        Tag::Compound(all) => fields(all),
        // Whole backpacks are in here.
        Tag::ByteArray(_) => Value::Null,
        Tag::IntArray(all) => all.iter().copied().map(Value::from).collect(),
        Tag::LongArray(all) => all.iter().copied().map(Value::from).collect(),
    }
}
fn fields(all: &Compound) -> Value {
    all.iter().map(|(name, tag)| (name.to_string_lossy(), json(tag))).collect::<serde_json::Map<_, _>>().into()
}
/// The picture of a head, as it stands in its profile.
fn picture(stack: &ItemStack) -> Option<String> {
    let Tag::List(all) = stack.data()?.other("minecraft:profile")?.get("properties")? else {
        return None;
    };
    let word = |t: &Tag, name| match t.get(name) {
        Some(Tag::String(s)) => Some(s.to_string_lossy()),
        _ => None,
    };
    let mut all = all.iter();
    all.find(|p| word(p, "name").as_deref() == Some("textures"))
        .and_then(|p| word(p, "value"))
}

/// The blocks around the player.
pub(super) struct Blocks<'a> {
    world: &'a horizon_client::world::World,
    registry: &'static horizon_world::registry::BlockRegistry,
}
impl Blocks<'_> {
    fn of(&self, state: BlockStateId) -> Block {
        let Some(state) = self.registry.state(state) else {
            return Block::default();
        };
        let pairs = state.properties.iter().map(|(k, v)| format!("{k}={v}"));
        Block {
            name: state.name.trim_start_matches("minecraft:").into(),
            state: pairs.collect::<Vec<_>>().join(","),
        }
    }
}
impl sky::World for Blocks<'_> {
    fn block(&self, [x, y, z]: sky::Cell) -> Block {
        if !self.world.loaded(x, z) {
            return Block::default();
        }
        self.of(self.world.block(x, y, z))
    }
}

impl Game<'_> {
    fn sky_blocks(&self) -> Blocks<'_> {
        Blocks {
            world: &self.world,
            registry: self.pack.assets.registry,
        }
    }
    fn sky_thing(&self, stack: &ItemStack) -> Arc<Thing> {
        let same = same(stack);
        if let Some(known) = state(|s| s.things.get(&same).map(|t| t.1.clone())) {
            return known;
        }
        let glint = stack.data().and_then(|d| d.other("minecraft:enchantment_glint_override"));
        let thing = Arc::new(Thing {
            kind: stack.item.trim_start_matches("minecraft:").into(),
            name: plain(&self.real_stack_name(stack)),
            lore: lore_texts(stack).iter().map(plain).collect(),
            count: stack.count as i32,
            data: stack.custom_data().map_or(Value::Null, fields),
            skin: picture(stack).unwrap_or_default(),
            shines: matches!(glint, Some(Tag::Byte(1)))
                || glint.is_none() && stack.data().is_some_and(|d| !d.enchantments.is_empty()),
        });
        state(|s| {
            if s.things.len() > 4096 {
                s.things.clear();
            }
            s.things.insert(same, (stack.clone(), thing.clone()));
        });
        thing
    }
    fn sky_gear(&self, all: &Equipment) -> Vec<Arc<Thing>> {
        let slots = ARMOR.into_iter().chain([MAINHAND, OFFHAND]);
        slots.filter_map(|s| Some(self.sky_thing(all.get(s)?))).collect()
    }
    fn sky_beings(&self) -> Vec<Being> {
        let mut sizes = HashMap::new();
        self.for_each_debug_hitbox(1., |id, _, _, shape| {
            let [min, max] = shape.bounds;
            sizes.entry(id).or_insert([max[0] - min[0], max[1] - min[1]].map(|n| n as f32));
        });
        let being = |id: u32, kind: &str, at: [f64; 3]| {
            let [wide, high] = sizes.get(&id).copied().unwrap_or([0.6, 1.8]);
            Being {
                id,
                kind: kind.trim_start_matches("minecraft:").into(),
                at,
                wide,
                high,
                ..Being::default()
            }
        };
        let names: HashMap<u32, String> =
            self.remote_player_names().into_iter().map(|(id, name)| (id, name.to_owned())).collect();
        let mut all = Vec::new();
        for m in self.mobs.iter().filter(|m| !m.removed) {
            let p = m.position;
            let own = m.custom_name_text.as_ref().map(plain).or_else(|| m.custom_name.clone());
            all.push(Being {
                name: names.get(&m.id).cloned().or(own).unwrap_or_default(),
                health: m.health,
                gear: self.sky_gear(&m.equipment_stacks()),
                unseen: m.is_invisible(),
                turn: m.body_yaw,
                ..being(m.id, &m.kind.id, [p.x, p.y, p.z])
            });
        }
        for a in self.armor_stands.iter() {
            let p = a.position;
            all.push(Being {
                name: a.custom_name.as_ref().map(plain).unwrap_or_default(),
                health: a.health,
                gear: self.sky_gear(&a.equipment),
                unseen: a.invisible,
                ..being(a.id, "armor_stand", [p.x, p.y, p.z])
            });
        }
        for f in self.item_frames.iter() {
            let map = f.item.as_ref().and_then(|s| s.data()?.map_id);
            // The middle of the map is enough to tell what is on it.
            let ink = map.and_then(|id| self.with_map(id, |m| m.colors.get(64 * 128 + 64).copied()));
            all.push(Being {
                gear: f.item.iter().map(|s| self.sky_thing(s)).collect(),
                turn: f32::from(f.rotation.rem_euclid(8)),
                ink: ink.flatten().unwrap_or(0),
                ..being(f.id, "item_frame", f.pos.map(|n| f64::from(n) + 0.5))
            });
        }
        for i in self.dropped.iter() {
            let p = i.position;
            let thing = self.sky_thing(&i.stack);
            all.push(Being {
                name: thing.name.clone(),
                gear: vec![thing],
                ..being(i.id, "item", [p.x, p.y, p.z])
            });
        }
        for (id, d) in &self.text_displays {
            let name = d.custom_name.as_ref().map(plain).unwrap_or_default();
            let text = plain(&d.data.text);
            all.push(Being {
                name: if text.is_empty() { name } else { text },
                ..being(*id as u32, "text_display", d.kestrel_at())
            });
        }
        for p in self.creatures.projectiles.iter() {
            let at = [p.position.x, p.position.y, p.position.z];
            all.push(being(p.id, "projectile", at));
        }
        let own = self.options.player_name();
        if let Some(h) = self.hook.as_ref() {
            all.push(Being {
                name: own.clone(),
                ..being(h.id, "fishing_bobber", [h.position.x, h.position.y, h.position.z])
            });
        }
        for h in &self.remote_hooks {
            all.push(Being {
                name: if self.own(h.owner) { own.clone() } else { names.get(&h.owner).cloned().unwrap_or_default() },
                ..being(h.id, "fishing_bobber", [h.position.x, h.position.y, h.position.z])
            });
        }
        all
    }
    fn sky_menu(&self) -> Option<Menu> {
        if self.screen != Screen::Inventory || self.container.is_none() {
            return None;
        }
        let size: usize = self.container_parts().iter().map(|p| p.1).sum();
        let title = self.remote_menu_title().map(|t| plain(&t));
        Some(Menu {
            title: title.unwrap_or_else(|| self.container_title(String::new())),
            slots: (0..size)
                .map(|i| self.container_slot(i).as_ref().map(|s| self.sky_thing(s)))
                .collect(),
        })
    }

    /// The page that Sparrow has for the open menu, if it is one of Hypixel's.
    pub(super) fn kestrel_hypixel(&self) -> Option<Value> {
        if with(|s| s.hypixel.on()) != Some(true) {
            return None;
        }
        let menu = self.sky_menu()?;
        with(|s| s.hypixel.page(&menu)).flatten()
    }

    /// The map in the hotbar. In dungeons that is the one of the dungeon.
    fn sky_chart(&self) -> Option<Chart> {
        let bar = self.inventory.iter().take(9).rev().flatten();
        let id = bar.filter(|s| &*s.item == "minecraft:filled_map").find_map(|s| s.data()?.map_id)?;
        self.with_map(id, |m| Chart {
            colors: m.colors.clone(),
            people: { m.decorations.iter() }
                .filter_map(|d| {
                    // Its arrows point up at half a turn, as people do who look north.
                    let own = d.sprite.ends_with("/player") || d.sprite.ends_with("/frame");
                    let other = d.sprite.ends_with("/blue_marker");
                    let at = [d.x, d.y].map(|n| (f32::from(n) + 128.) / 2.);
                    (own || other).then_some((own, at, f32::from(d.rot) * 22.5))
                })
                .collect(),
        })
    }

    /// With every frame while someone plays.
    pub(super) fn kestrel_skyblock(&mut self, plays: bool) {
        let on = plays && with(|s| s.seen().on()) == Some(true);
        if !on && !ON.get() {
            return;
        }
        let late = |s: &mut State| s.ticked.is_none_or(|t| t.elapsed().as_millis() >= 50);
        if on && !state(late) {
            return;
        }
        ON.set(on);
        state(|s| s.ticked = Some(Instant::now()));
        if on {
            self.sky_see();
        }
        let models = &self.pack.item_renderer.models.definitions;
        let packed = PACKED.iter().any(|p| {
            let from = format!("{p}:");
            { models.range(from.clone()..).next() }.is_some_and(|m| m.0.starts_with(&from))
        });
        let count = if packed { models.len() } else { 0 };
        if PACKS.replace(count) != count {
            state(|s| s.looked.clear());
        }
        let blocks = self.sky_blocks();
        let Some((alerts, notes, commands, copy, opens)) = with(|s| {
            // One last time after leaving, so that it forgets what it showed.
            if !on {
                s.seen().sky = Default::default();
            }
            s.tick(&blocks);
            let shown = s.shown();
            LOCKED.set(shown.locked);
            STILL.set(shown.still);
            DRESS.set(shown.dress);
            TIPS.set(shown.tips.unwrap_or((1., false)));
            LOOKS.set(!shown.looks.is_empty());
            state(|s| {
                s.slots = shown.slots.drain(..).map(|s| (s.at, s)).collect();
                std::mem::swap(&mut s.marks, &mut shown.marks);
                s.hidden = shown.hidden.iter().copied().collect();
                s.quiet.clone_from(&shown.quiet);
                s.tint = shown.tint;
                s.paints.clone_from(&shown.paints);
                if s.looks != shown.looks {
                    s.looks.clone_from(&shown.looks);
                    s.looked.clear();
                }
            });
            (
                std::mem::take(&mut shown.alerts),
                std::mem::take(&mut shown.notes),
                std::mem::take(&mut shown.commands),
                shown.copy.take(),
                shown.open.is_some(),
            )
        }) else {
            return;
        };
        for a in alerts {
            if !a.sound.is_empty() {
                let sound = a.sound.trim_start_matches("minecraft:");
                self.audio.play_ui(&format!("minecraft:{sound}"), 1., 1.);
            }
            if a.text.is_empty() {
                continue;
            }
            if self.kestrel_covers() {
                super::kestrel::say(a.text.clone());
            }
            state(|s| s.alert = Some((a, Instant::now())));
        }
        for note in notes {
            OWN.set(true);
            self.add_chat_line(Text::literal(note), horizon_client::chat::ChatSource::Server);
            OWN.set(false);
        }
        // Only what the player just asked for with a key or button.
        for command in commands {
            self.handle_chat_input(&command);
        }
        if let Some(copy) = copy {
            self.clipboard.set(&copy);
        }
        // Sparrow opens the plugin's screen as soon as nothing else is open.
        if opens && self.screen == Screen::Inventory {
            self.close_screen();
        }
    }
    fn sky_see(&mut self) {
        let beings = self.sky_beings();
        let thing = |s: &Option<ItemStack>| s.as_ref().map(|s| self.sky_thing(s));
        let bag = self.inventory.iter().take(36).chain(&self.armor).map(thing).collect();
        let menu = self.sky_menu();
        let chart = self.sky_chart();
        let open = self.screen == Screen::Inventory;
        let over = open.then(|| self.inventory_target().0).flatten();
        let bosses = self.boss_overlay.bars(self.visual_millis() as u128);
        let bosses = bosses.iter().map(|b| (plain(&b.name), b.progress)).collect();
        let looks = self.pick().map(|hit| hit.pos);
        let me = self.player.as_ref().map(|p| sky::Me {
            name: self.options.player_name(),
            at: [p.position.x, p.position.y, p.position.z],
            yaw: self.yaw,
            pitch: self.pitch,
            high: p.dimensions.eye_height,
            sneaks: p.local_crouching,
            ground: p.ground.on_ground,
            held: self.selected,
            health: p.health.health(),
            most: p.attribute("minecraft:max_health").unwrap_or(20.) as f32,
            looks,
        });
        let ping = self.own_latency().unwrap_or(0).max(0);
        // The HUD's plugins hear of keys only while no menu is open.
        let keys = open.then(|| {
            let all = with(|s| s.watched().to_vec()).unwrap_or_default();
            all.into_iter().filter(|k| self.kestrel_down(*k)).collect()
        });
        let now = state(|s| s.began.get_or_insert_with(Instant::now).elapsed().as_secs_f64());
        let clock = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH);
        with(|s| {
            let seen = s.seen();
            (seen.now, seen.ping) = (now, f64::from(ping));
            seen.clock = clock.map_or(0., |c| c.as_secs_f64());
            (seen.beings, seen.bag, seen.menu, seen.over) = (beings, bag, menu, over);
            seen.bosses = bosses;
            seen.chart = chart;
            seen.me = me.unwrap_or_default();
            if let Some(keys) = keys {
                seen.keys = keys;
            }
        });
    }

    fn sky_hear(&self, event: impl FnOnce() -> Event) {
        if ON.get() {
            let (event, blocks) = (event(), self.sky_blocks());
            with(|s| s.hear(&event, &blocks));
        }
    }
    pub(in crate::game) fn kestrel_sound(&self, name: &str, at: [f64; 3], loud: f32, pitch: f32) {
        self.sky_hear(|| Event::Sound {
            name: name.trim_start_matches("minecraft:").into(),
            at,
            loud,
            pitch,
        });
    }
    /// True if a plugin leaves out this kind.
    pub(in crate::game) fn kestrel_particle(
        &self,
        kind: &str,
        p: &horizon_protocol::packets::play::LevelParticles,
    ) -> bool {
        self.sky_hear(|| Event::Particle {
            kind: kind.trim_start_matches("minecraft:").into(),
            at: p.pos,
            count: p.count,
            speed: p.max_speed[0],
            spread: p.dist,
        });
        ON.get() && state(|s| s.quiet.contains(kind.trim_start_matches("minecraft:")))
    }
    pub(in crate::game) fn kestrel_changed(&self, at: [i32; 3], from: BlockStateId, to: BlockStateId) {
        self.sky_hear(|| {
            let blocks = self.sky_blocks();
            Event::Changed { at, from: blocks.of(from), to: blocks.of(to) }
        });
    }
    pub(in crate::game) fn kestrel_gone(&self, ids: &[i32]) {
        for id in ids {
            self.sky_hear(|| Event::Gone(*id as u32));
        }
    }
    pub(in crate::game) fn kestrel_title(&self, text: &Text) {
        self.sky_hear(|| Event::Title(plain(text)));
    }
    /// What the player does, by what the server is told of it.
    pub(in crate::game) fn kestrel_does(&self, packet: &horizon_protocol::packets::play::Serverbound) {
        use horizon_protocol::packets::play::Serverbound as S;
        if !ON.get() {
            return;
        }
        let (mut block, mut being) = (None, None);
        let uses = match packet {
            S::UseItemOn(p) => {
                block = Some(p.pos);
                true
            }
            S::UseItem(_) => true,
            S::Interact(p) => {
                being = Some(p.id as u32);
                true
            }
            S::Attack(p) => {
                being = Some(p.id as u32);
                false
            }
            S::PlayerAction(p) if p.action == 0 => {
                block = Some(p.pos);
                false
            }
            S::Chat(p) => return self.sky_hear(|| Event::Sent(p.message.clone())),
            S::ChatCommand(p) => return self.sky_hear(|| Event::Sent(format!("/{}", p.command))),
            _ => return,
        };
        self.sky_hear(|| if uses { Event::Use { block, being } } else { Event::Attack { block, being } });
    }
    /// A message before it shows. True if a plugin hides it. It may get another color.
    pub(super) fn kestrel_sky_said(&self, text: &mut Text, by: &str) -> bool {
        if !ON.get() || OWN.get() {
            return false;
        }
        let mut hover = Vec::new();
        for span in &text.spans {
            if let Some(one) = span.style.hover.as_ref().map(|h| plain(h)).filter(|h| hover.last() != Some(h)) {
                hover.push(one);
            }
        }
        let message = Message { text: text.plain(), by: by.into(), hover: hover.join("\n") };
        let blocks = self.sky_blocks();
        let said = with(|s| s.chat(&message, &blocks)).unwrap_or_default();
        if let Some(color) = said.color {
            let mut spans = text.spans.clone();
            for span in &mut spans {
                span.style.color = Some(color & 0xff_ffff);
            }
            *text = Text::from_spans(spans);
        }
        said.hidden
    }
    /// Lines below what an item says.
    pub(in crate::game) fn kestrel_lore(&self, stack: &ItemStack, lines: &mut Vec<(Text, u32)>) {
        if !ON.get() {
            return;
        }
        let (thing, blocks) = (self.sky_thing(stack), self.sky_blocks());
        let (more, cut) =
            with(|s| (s.tip(&thing, &blocks), std::mem::take(&mut s.shown().cut))).unwrap_or_default();
        if !cut.is_empty() {
            // Its own words are somewhere in the tooltip, one below the other.
            let said: Vec<_> = lines.iter().map(|l| plain(&l.0)).collect();
            if let Some(first) = said.windows(thing.lore.len()).position(|w| *w == *thing.lore) {
                let mut at = 0..;
                lines.retain(|_| at.next().is_none_or(|i| i < first || !cut.contains(&(i - first))));
            }
        }
        for line in more {
            let gray = hud(0xaaaaaa, 255);
            let mut text = Text::colored(line.label, 0xaaaaaa);
            if !line.value.is_empty() {
                text.push(Text::colored(format!(": {}", line.value), line.color));
            }
            lines.push((text, gray));
        }
    }

    /// A click into a menu. True if it was stopped, or done in another way.
    pub(in crate::game) fn kestrel_clicked(&mut self, ops: &[(Option<usize>, i32, Input)]) -> bool {
        let [(slot, button, input)] = ops else {
            return false;
        };
        if !ON.get() {
            return false;
        }
        let how = match input {
            Input::Pickup if slot.is_none() => How::Outside,
            Input::Pickup if *button == 1 => How::Right,
            Input::Pickup => How::Left,
            Input::QuickMove => How::Shift,
            Input::Clone => How::Middle,
            Input::Throw => How::Drop,
            Input::Swap => How::Number(*button as usize),
            _ => return false,
        };
        let stack = match slot {
            Some(slot) => self.slot_view(*slot),
            None => self.carried.clone(),
        };
        let thing = stack.map(|s| (*self.sky_thing(&s)).clone());
        let press = Press { slot: *slot, how, thing };
        let blocks = self.sky_blocks();
        let done = with(|s| s.click(&press, &blocks).then(|| s.shown().swap.take()));
        let Some(Some(swap)) = done else {
            // In the server's own menus some buttons take a moment longer with the left button.
            let theirs = slot.is_some_and(|s| s < self.container_parts().iter().map(|p| p.1).sum());
            let middle = matches!(how, How::Left) && theirs && self.carried.is_none();
            if middle && self.container.is_some() && with(|s| s.shown().clone) == Some(true) {
                return self.remote_menu_ops_body(&[(*slot, 2, Input::Clone)]);
            }
            return false;
        };
        if let Some((slot, bar)) = swap {
            self.remote_menu_ops_body(&[(Some(slot), bar as i32, Input::Swap)]);
        }
        true
    }
    /// Whether the thing in the hand must stay there when the player presses the key for that.
    pub(in crate::game) fn kestrel_keeps(&self) -> bool {
        if !ON.get() {
            return false;
        }
        let stack = self.inventory.get(self.selected).and_then(|s| s.as_ref());
        let Some(stack) = stack else {
            return false;
        };
        let press = Press {
            slot: Some(self.selected),
            how: How::Drop,
            thing: Some((*self.sky_thing(stack)).clone()),
        };
        let blocks = self.sky_blocks();
        with(|s| s.click(&press, &blocks)) == Some(true)
    }

    /// Boxes, lines and rings, with those that show through walls on top of everything.
    pub(super) fn kestrel_lines(&self, alpha: f32, camera: [f64; 3], g: &mut Gizmos) {
        if !ON.get() || self.ui.hide_gui {
            return;
        }
        let marks = state(|s| s.marks.clone());
        let around = |m: &sky::Mark| match m.shape {
            Shape::Around(id, _) => Some(id),
            _ => None,
        };
        let who: HashSet<u32> = marks.iter().filter_map(around).collect();
        let mut boxes = HashMap::new();
        if !who.is_empty() {
            self.for_each_debug_hitbox(alpha, |id, _, _, shape| {
                if who.contains(&id) {
                    boxes.entry(id).or_insert(shape.bounds);
                }
            });
            // The game has no box for what can't be seen.
            for m in self.mobs.iter().filter(|m| who.contains(&m.id)) {
                let p = m.position;
                boxes.entry(m.id).or_insert([[p.x - 0.3, p.y, p.z - 0.3], [p.x + 0.3, p.y + 1.8, p.z + 0.3]]);
            }
        }
        for m in &marks {
            let color = argb(m.color);
            let mut line = |start: [f64; 3], end: [f64; 3]| {
                let to = if m.through { &mut g.on_top } else { &mut g.lines };
                to.push(Edge { start, end, color, width: 2.5 });
            };
            let mut cube = |[min, max]: [[f64; 3]; 2]| {
                let corner = |i: usize| [0, 1, 2].map(|a| if i >> a & 1 == 0 { min[a] } else { max[a] });
                for i in 0..8 {
                    for a in 0..3 {
                        if i >> a & 1 == 0 {
                            line(corner(i), corner(i | 1 << a));
                        }
                    }
                }
            };
            match &m.shape {
                Shape::Cube(bounds, _) => cube(*bounds),
                Shape::Around(id, _) => {
                    if let Some(bounds) = boxes.get(id) {
                        cube(*bounds);
                    }
                }
                Shape::Path(all) => all.windows(2).for_each(|w| line(w[0], w[1])),
                Shape::Ring([x, y, z], far) => {
                    const PARTS: i32 = 48;
                    let at = |i: i32| {
                        let turn = f64::from(i) / f64::from(PARTS) * std::f64::consts::TAU;
                        let far = f64::from(*far);
                        [x + far * turn.cos(), y + 0.05, z + far * turn.sin()]
                    };
                    (0..PARTS).for_each(|i| line(at(i), at(i + 1)));
                }
                Shape::Pointer(to) => {
                    let ahead = horizon_client::gizmos::view_vector(self.pitch, self.yaw);
                    line(std::array::from_fn(|i| camera[i] + ahead[i]), *to);
                }
                Shape::Label(..) | Shape::Beam(..) => {}
            }
        }
    }
    /// The sides of boxes, by their corners, with their color and strength.
    // shortcut: they always show through walls. Hide them behind blocks if someone misses it.
    pub(super) fn kestrel_sides(&self) -> Vec<([[f64; 3]; 4], u32)> {
        if !ON.get() || self.ui.hide_gui {
            return Vec::new();
        }
        let mut all = Vec::new();
        state(|s| {
            for m in &s.marks {
                if let Shape::Cube([min, max], full) = &m.shape
                    && *full > 0.
                {
                    let color = hud(m.color, (full.min(1.) * 255.) as u32);
                    let sides = horizon_client::gizmos::cuboid_fill_quads(*min, *max);
                    all.extend(sides.map(|s| (s, color)));
                }
            }
        });
        all
    }
    pub(super) fn kestrel_flags(&self, to: &mut Vec<Flag>) {
        if !ON.get() || self.ui.hide_gui {
            return;
        }
        state(|s| {
            for m in &s.marks {
                let (at, name, beam) = match &m.shape {
                    Shape::Label(at, name) => (*at, name.clone(), false),
                    Shape::Beam(at) => (*at, String::new(), true),
                    _ => continue,
                };
                to.push(Flag { at, name, color: m.color, beam, own: false });
            }
        });
    }
    /// What a plugin has to say right now, above the middle.
    pub(super) fn kestrel_alert(&self, batch: &mut HudBatch) {
        const STAYS: f32 = 2.;
        const FADES: f32 = 0.4;
        if !ON.get() {
            return;
        }
        let Some((text, color, since)) =
            state(|s| s.alert.as_ref().map(|(a, at)| (a.text.clone(), a.color, at.elapsed().as_secs_f32())))
        else {
            return;
        };
        let left = ((STAYS + FADES - since) / FADES).min(1.);
        if left <= 0. {
            return state(|s| s.alert = None);
        }
        let atlas = &self.gui.atlas;
        let wide = atlas.font.width(&text).max(1.);
        let size = 2f32.min(batch.width * 0.8 / wide);
        // Above what lies in the middle of the window, menus too.
        let at = [(batch.width - wide * size) / 2., batch.height * 0.14];
        let strength = (left * 255.) as u32;
        batch.fill(atlas, at[0] - 5., at[1] - 4., wide * size + 10., 8. * size + 7., hud(0x0d121f, strength * 3 / 5));
        batch.draw_transformed([0.; 2], size, at, |batch| {
            batch.text(atlas, &text, 0., 0., hud(color, strength), true);
        });
    }
    /// A plugin's own picture, in a square.
    pub(super) fn kestrel_paint(&self, batch: &mut HudBatch, which: usize, [x, y]: [f32; 2], wide: f32) {
        let atlas = &self.gui.atlas;
        let all = sky::DRAWN.get(which).and_then(|id| state(|s| s.paints.get(id).cloned()));
        for one in all.unwrap_or_default() {
            match one {
                Paint::Fill([left, top, w, h], color) => {
                    batch.fill(atlas, x + left * wide, y + top * wide, w * wide, h * wide, hud(color, color >> 24));
                }
                Paint::Text([left, top], high, text, color) => {
                    let size = high * wide / 8.;
                    let half = atlas.font.width(&text) * size / 2.;
                    let at = [x + left * wide - half, y + top * wide - 4. * size];
                    batch.draw_transformed([0.; 2], size, at, |batch| {
                        batch.text(atlas, &text, 0., 0., hud(color, color >> 24), true);
                    });
                }
                Paint::Face(name, [left, top], size, turn) => {
                    let own = name == self.options.player_name();
                    let all = self.remote.as_ref().map(|r| r.kestrel_names()).unwrap_or_default();
                    let known = all.iter().find(|n| n.1 == name).map(|n| n.0);
                    let id = known.or_else(|| self.remote.as_ref().filter(|_| own).map(|r| r.kestrel_own()));
                    let skin = self.player_face_skin(id.unwrap_or(0));
                    let mut draws = Vec::new();
                    horizon_client::tab_list::face(&mut draws, &skin, 0, 0, 8, true, false, u32::MAX);
                    let (size, middle) = (size * wide, [x + left * wide, y + top * wide]);
                    let first = batch.vertices.len();
                    batch.draw_transformed([0.; 2], size / 8., middle.map(|n| n - size / 2.), |batch| {
                        horizon_client::hud_layout::paint(batch, atlas, &draws);
                    });
                    // Someone who looks north has the top of the face up.
                    let (sin, cos) = (turn + 180.).to_radians().sin_cos();
                    for v in &mut batch.vertices[first..] {
                        let [a, b] = [v.pos[0] - middle[0], v.pos[1] - middle[1]];
                        v.pos = [middle[0] + a * cos - b * sin, middle[1] + a * sin + b * cos];
                    }
                }
            }
        }
    }

    /// How the player wants this thing of theirs to look. The thing itself stays as it is, since
    /// the server compares it with its own.
    pub(in crate::game) fn kestrel_other(&self, stack: &ItemStack) -> Option<ItemStack> {
        if !LOOKS.get() && PACKS.get() == 0 || !ON.get() || stack.extra.is_none() {
            return None;
        }
        let same = same(stack);
        if let Some(known) = state(|s| s.looked.get(&same).map(|l| l.1.clone())) {
            return known;
        }
        let look = look(stack);
        let model = self.kestrel_packed(stack);
        let other = (look.is_some() || model.is_some()).then(|| {
            let look = look.unwrap_or_default();
            let mut other = stack.clone();
            let kind = format!("minecraft:{}", look.kind);
            let known = !look.kind.is_empty() && self.items().get(&kind).is_some();
            if known {
                other.item = kind.into();
            }
            let data = other.data_mut();
            if known {
                data.set_other("minecraft:item_model", None);
            } else if let Some(model) = model {
                data.set_other("minecraft:item_model", Some(Tag::String(model.as_str().into())));
            }
            if known && !look.skin.is_empty() {
                let word = |w: &str| Tag::String(w.into());
                let one = [("name".into(), word("textures")), ("value".into(), word(&look.skin))];
                let all = Tag::List(vec![Tag::Compound(one.into())]);
                let profile = Tag::Compound([("properties".into(), all)].into());
                data.set_other("minecraft:profile", Some(profile));
            }
            if let Some(color) = look.color {
                data.set_other("minecraft:dyed_color", Some(Tag::Int(color as i32)));
            }
            if let Some((pattern, material)) = look.trim {
                let id = |name| format!("minecraft:{name}");
                data.trim = Some((id(material).as_str().into(), id(pattern).as_str().into()));
            }
            if let Some(shines) = look.shines {
                data.set_other("minecraft:enchantment_glint_override", Some(Tag::Byte(shines.into())));
            }
            other
        });
        state(|s| {
            if s.looked.len() > 1024 {
                s.looked.clear();
            }
            s.looked.insert(same, (stack.clone(), other.clone()));
        });
        other
    }
    /// The model that a resource pack has for this item of SkyBlock's.
    fn kestrel_packed(&self, stack: &ItemStack) -> Option<String> {
        if PACKS.get() == 0 {
            return None;
        }
        let Some(Tag::String(id)) = stack.custom_data()?.get(&"id".into()) else {
            return None;
        };
        let id = id.to_string_lossy().to_lowercase().replace(':', "-");
        let models = &self.pack.item_renderer.models.definitions;
        let mut all = PACKED.iter().map(|p| format!("{p}:{id}"));
        all.find(|m| models.contains_key(m))
    }
    /// Its other name, in the color of the real one.
    pub(in crate::game) fn kestrel_renamed(&self, stack: &ItemStack, name: &Text) -> Option<Text> {
        let look = (LOOKS.get() && ON.get()).then(|| look(stack))??;
        let color = name.resolve_legacy().spans.iter().find_map(|s| s.style.color);
        (!look.name.is_empty()).then(|| Text::colored(look.name, color.unwrap_or(0xff_ffff)))
    }
    /// What the player wears, as they want it to look.
    pub(in crate::game) fn kestrel_worn(&self) -> [Option<ItemStack>; 4] {
        if let Some(set) = WORN.with_borrow(Clone::clone) {
            return set.map(|s| s.map(|s| self.kestrel_other(&s).unwrap_or(s)));
        }
        self.armor.each_ref().map(|s| s.as_ref().map(|s| self.kestrel_other(s).unwrap_or_else(|| s.clone())))
    }
    pub(super) fn kestrel_tint(&self, batch: &mut HudBatch) {
        let tint = if ON.get() { state(|s| s.tint) } else { 0 };
        if tint >> 24 != 0 {
            let (w, h) = (batch.width, batch.height);
            batch.fill(&self.gui.atlas, 0., 0., w, h, hud(tint, tint >> 24));
        }
    }
}

/// What a plugin has on this slot behind the thing. True if the thing itself doesn't show.
pub(super) fn below(batch: &mut HudBatch, atlas: &HudAtlas, slot: usize, x: f32, y: f32) -> bool {
    ON.get()
        && state(|s| {
            let Some(s) = s.slots.get(&slot) else {
                return false;
            };
            if s.back >> 24 != 0 {
                batch.fill(atlas, x, y, 16., 16., hud(s.back, s.back >> 24));
            }
            s.hidden
        })
}
/// And what it has in front of it.
pub(super) fn above(batch: &mut HudBatch, atlas: &HudAtlas, slot: usize, x: f32, y: f32) {
    if !ON.get() {
        return;
    }
    state(|s| {
        let Some(s) = s.slots.get(&slot) else {
            return;
        };
        for (text, color, down) in [(&s.text, s.color, 0.), (&s.low, 0xffffff, 10.)] {
            if text.is_empty() {
                continue;
            }
            // Long ones get smaller until they fit.
            let size = (15. / atlas.font.width(text).max(1.)).min(0.7);
            batch.draw_transformed([0.; 2], size, [x + 0.5, y + 0.5 + down], |batch| {
                batch.text(atlas, text, 0., 0., hud(color, 255), true);
            });
        }
    });
}
