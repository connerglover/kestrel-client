//! Sparrow's look for screens that the game opens while someone plays: things and chat. The
//! game's own screen stays open and keeps its rules. A click on one of Sparrow's slots counts as
//! one on the same slot there, as in `Boxes.java` and `Views.java`.
use super::{
    Game, HOTBAR_DIGITS, Screen,
    chat::{ChatExit, chat_commands},
    kestrel::{kestrel_lines, kestrel_run},
};
use horizon_client::{
    chat::ChatScreen,
    bundle::number_of_items_to_show,
    containers::BlockEntity,
    hud::HudBatch,
    items::ItemStack,
    menu::Input,
    recipe_book::BookType,
    screen_draw::Measure,
    text::{Style, Text},
};
use kestrel_seam::{self as seam, Menu, News, Run, What};
use serde_json::{Value, json};
use std::{
    cell::RefCell,
    collections::VecDeque,
    hash::{DefaultHasher, Hash, Hasher},
    time::{Duration, Instant},
};
use winit::{event::MouseButton, keyboard::KeyCode};

/// What the slot that destroys things is called. No screen has this many.
const BIN: usize = 9_999;
/// How many completions show at once.
const IDEAS: usize = 7;
/// Messages that can still be clicked.
const SAID: usize = 1000;

#[derive(Default)]
pub(super) struct View {
    kind: &'static str,
    /// What Sparrow heard last.
    told: String,
    tip: Vec<Vec<Run>>,
    /// What there is to choose from in creative mode, and then the other pictures.
    pub(super) icons: Vec<ItemStack>,
    goods: usize,
    /// Counts the lists of goods and recipes.
    lists: u32,
    tab: usize,
    find: String,
    /// A click took something from the list, until the button is let go.
    took: bool,
    /// How tooltips are set: their size, whether the wheel rolls them, and how far it did.
    tips: Option<(f32, bool, i32)>,
    pub(super) said: String,
    /// A word about the last click, and until when it shows.
    note: Option<(&'static str, Instant)>,
    /// What can be made, and what the player had when that was found out.
    ways: Vec<(usize, ItemStack, String)>,
    had: u64,
    /// The page of a book that shows, and how its words act.
    pub(super) page: usize,
    pub(super) styles: Vec<Style>,
    /// When a way somewhere began.
    pub(super) since: Option<Instant>,
}
#[derive(Default)]
struct Talk {
    /// How each run of a message acts, unless none does anything. The last has the number `last`.
    all: VecDeque<Vec<Style>>,
    last: u32,
}
thread_local! {
    static VIEW: RefCell<View> = RefCell::default();
    static TALK: RefCell<Talk> = RefCell::default();
}
pub(super) fn view<T>(work: impl FnOnce(&mut View) -> T) -> T {
    VIEW.with_borrow_mut(work)
}

/// Something that the pointer is over, unless its list hides it.
fn over([x, y]: [f32; 2], fits: impl Fn(&What) -> bool) -> Option<What> {
    let holds = |[l, t, w, h]: [f32; 4]| x >= l && y >= t && x < l + w && y < t + h;
    seam::answer(|a| {
        let mut all = a.on_menu.iter();
        let one = all.find(|d| fits(&d.what) && holds(d.at) && holds(d.clip))?;
        Some(one.what.clone())
    })
}
/// Where the slots and goods of the open screen are, for a controller.
pub(super) fn slots() -> Vec<[f32; 4]> {
    let goods = view(|v| v.goods);
    let slot = |w: &What| match w {
        What::Slot(_) | What::Press(_) => true,
        What::Icon(at) => *at < goods,
        _ => false,
    };
    seam::answer(|a| {
        let shows = |d: &&seam::Drawn| {
            let ([_, t, _, h], [_, top, _, high]) = (d.at, d.clip);
            slot(&d.what) && t + h / 2. >= top && t + h / 2. < top + high
        };
        a.on_menu.iter().filter(shows).map(|d| d.at).collect()
    })
}
/// How many pixels one of an item's is wide in a slot. Only whole steps look right.
fn step(wide: f32) -> f32 {
    let most = ((wide - 2.) / 16.).floor();
    (wide * 0.85 / 16.).round().min(most).max(1.)
}
pub(super) fn clock(ticks: i32) -> String {
    let seconds = (ticks + 19) / 20;
    match (seconds / 60, seconds % 60) {
        (0, s) => format!("{s} s"),
        (m, 0) => format!("{m} min"),
        (m, s) => format!("{m} min {s} s"),
    }
}
/// Remember what a click on this message does. Sparrow's side counts them the same way.
pub(super) fn said(text: &Text) {
    if text.plain().trim().is_empty() {
        return;
    }
    let runs = text.spans.iter().filter(|s| !s.text.is_empty());
    let styles: Vec<_> = runs.map(|s| s.style.clone()).collect();
    let acts = |s: &Style| s.click.is_some() || s.hover.is_some() || s.insertion.is_some();
    let styles = if styles.iter().any(acts) {
        styles
    } else {
        Vec::new()
    };
    TALK.with_borrow_mut(|t| {
        t.last += 1;
        t.all.push_back(styles);
        if t.all.len() > SAID {
            t.all.pop_front();
        }
    });
}
/// The part of a message below the pointer.
fn pointed() -> Option<Style> {
    let line = |a: &mut seam::Answer| {
        a.on_menu.iter().find_map(|d| match d.what {
            What::Line(id, run) => Some((id, run)),
            _ => None,
        })
    };
    let (id, run) = seam::answer(line)?;
    TALK.with_borrow(|t| {
        let back = t.last.checked_sub(id)? as usize;
        let at = t.all.len().checked_sub(back + 1)?;
        t.all.get(at)?.get(run).cloned()
    })
}

/// Leave out what of the vertices since `start` is beyond the part of the menu that shows.
pub(super) fn cut(batch: &mut HudBatch, start: usize, one: &seam::Drawn) {
    let ([x, y, w, h], [l, t, wide, high]) = (one.at, one.clip);
    if x < l || y < t || x + w > l + wide || y + h > t + high {
        let [l, t, wide, high] = one.clip.map(|n| n / batch.scale);
        batch.clip_since(start, l, t, l + wide, t + high);
    }
}

impl Game<'_> {
    /// Which of Sparrow's looks fits the open screen. All others look like Minecraft.
    pub(super) fn kestrel_view_kind(&self) -> Option<&'static str> {
        if !seam::answer(|a| a.views) {
            return None;
        }
        if let Some(kind) = self.kestrel_paper_kind() {
            return Some(kind);
        }
        if self.player.is_none()
            || self.book.is_some()
            || self.link_prompt.is_some()
        {
            return None;
        }
        match self.screen {
            Screen::Chat => self.ui.chat_screen.is_some().then_some("chat"),
            Screen::Creative => self.creative_screen.available().then_some("creative"),
            Screen::Inventory => match self.active_book() {
                Some(BookType::Crafting) if self.craft_size == 3 => Some("crafting"),
                Some(BookType::Crafting) => Some("inventory"),
                Some(_) => Some("furnace"),
                None => {
                    let chest = matches!(self.container_kind(), Some(BlockEntity::Chest(_)));
                    let own = self.native_screen_height().is_some();
                    if own {
                        return None;
                    }
                    if let Some(kind) = self.kestrel_station_kind() {
                        return Some(kind);
                    }
                    if !chest {
                        return None;
                    }
                    match self.open_container_size() {
                        5 => Some("hopper"),
                        9 if self.chest_rows().is_none() => Some("dispenser"),
                        n if n > 0 && n % 9 == 0 => Some("chest"),
                        _ => None,
                    }
                }
            },
            _ => None,
        }
    }
    pub(in crate::game) fn kestrel_viewed(&self) -> Option<&'static str> {
        (seam::on() && self.kestrel_menu() == Menu::View).then(|| view(|v| v.kind))
    }
    /// The slot below the pointer if Sparrow says where slots are.
    pub(super) fn kestrel_slot(&self) -> Option<Option<usize>> {
        self.kestrel_viewed()?;
        let slot = over(self.kestrel_pointer(), |w| matches!(w, What::Slot(_) | What::Press(_)));
        Some(match slot {
            Some(What::Slot(slot) | What::Press(slot)) if slot != BIN => Some(slot),
            _ => None,
        })
    }
    /// Whether a click here would drop what the player holds.
    pub(super) fn kestrel_outside(&self) -> Option<bool> {
        self.kestrel_viewed()?;
        Some(over(self.kestrel_pointer(), |_| true).is_none())
    }
    /// Whether something lies in the slot at the pointer, if it is over one.
    pub(super) fn kestrel_over(&self) -> Option<bool> {
        let slot = |w: &What| matches!(w, What::Slot(n) | What::Press(n) if *n != BIN);
        match over(self.kestrel_pointer(), slot) {
            Some(What::Slot(n) | What::Press(n)) => Some(self.slot_view(n).is_some()),
            _ => self.kestrel_good().map(|_| true),
        }
    }
    /// Whether the pointer is over the slot that destroys things.
    pub(super) fn kestrel_bin(&self) -> Option<bool> {
        self.kestrel_viewed()?;
        Some(over(self.kestrel_pointer(), |w| *w == What::Slot(BIN)).is_some())
    }
    fn kestrel_good(&self) -> Option<ItemStack> {
        if self.kestrel_viewed() != Some("creative") {
            return None;
        }
        let icon = over(self.kestrel_pointer(), |w| matches!(w, What::Icon(_)));
        let Some(What::Icon(at)) = icon else {
            return None;
        };
        view(|v| v.icons[..v.goods].get(at).cloned())
    }

    /// Before a frame: what the open screen shows, if that is new.
    pub(super) fn kestrel_views(&mut self, menu: Menu) {
        self.kestrel_progress();
        // The player can keep the game's inventory and its look.
        horizon_client::ui::kestrel::set(seam::answer(|a| a.views));
        let kind = { self.kestrel_view_kind() }.filter(|_| menu == Menu::View);
        let kind = kind.unwrap_or_default();
        let fresh = view(|v| v.kind != kind);
        if fresh {
            tell_tip(Vec::new());
            view(|v| {
                *v = View {
                    kind,
                    ..View::default()
                };
            });
        }
        if kind.is_empty() {
            return;
        }
        let paper = self.kestrel_paper_kind().is_some();
        let mut now = match kind {
            "chat" => self.kestrel_chat(),
            _ if paper => self.kestrel_paper_view(kind, fresh),
            _ => self.kestrel_things(kind, fresh),
        };
        now["kind"] = kind.into();
        if !paper {
            now["home"] = false.into();
        }
        let lists = view(|v| v.lists);
        let key = format!("{lists} {now}");
        let new = view(|v| {
            let new = v.told != key;
            v.told = key;
            new
        });
        if new {
            if kind == "creative" {
                now["goods"] = (0..view(|v| v.goods))
                    .map(|id| json!({ "id": id }))
                    .collect();
            }
            let mut news = json!({ "view": now });
            if fresh && kind == "chat" {
                let said = { self.ui.chat_screen.as_ref() }.map_or("", |s| s.value());
                view(|v| v.said = said.into());
                news["set"] = json!({ "said": said });
            } else if fresh && !paper {
                news["set"] =
                    json!({ "find": "", "finding": false, "seeking_recipe": "", "named": "" });
            }
            seam::with(|k| k.news(News::View(news.to_string())));
        }
        let tip = self.kestrel_tip(kind);
        let was = view(|v| v.tips);
        tell_tip(tip);
        let (size, rolls) = super::kestrel_skyblock::tips();
        let tips = view(|v| {
            let tips = (size, rolls, v.tips.map_or(0, |t| t.2));
            v.tips = Some(tips);
            tips
        });
        if was != Some(tips) {
            let set = json!({ "tip_size": size, "tip_rolls": rolls, "tip_from": tips.2 });
            seam::with(|k| k.news(News::View(json!({ "set": set }).to_string())));
        }
    }

    fn kestrel_things(&mut self, kind: &'static str, fresh: bool) -> Value {
        if kind == "creative" {
            self.kestrel_goods(fresh);
        } else if kind == "crafting" {
            self.kestrel_ways();
        }
        let slot = |i: usize| json!({"id": i, "full": self.slot_view(i).is_some()});
        let slots = |all: std::ops::Range<usize>| all.map(slot).collect::<Value>();
        let title = match (kind, self.remote_menu_title()) {
            (_, Some(title)) => title.plain(),
            ("crafting", None) => self.translate_with_fallback("container.crafting", "Crafting"),
            _ => self.container_title(String::new()),
        };
        let note = view(|v| v.note.filter(|n| n.1 > Instant::now()));
        let note = note.map_or("", |n| n.0);
        let mut now = json!({
            "title": title, "levels": self.experience.level, "own": true, "said": note,
            "bag": slots(9..36), "hot": slots(0..9),
            "sorts": matches!(kind, "chest" | "hopper" | "dispenser") && self.kestrel_sorts(),
        });
        now["dress"] = (kind == "chest" && super::kestrel_skyblock::dresses()).into();
        if kind == "chest"
            && let Some(page) = self.kestrel_hypixel()
        {
            now["page"] = page;
        }
        let armor = self.player.as_ref().map(|p| p.attribute("minecraft:armor"));
        let armor = armor.and_then(Result::ok);
        match kind {
            "inventory" | "creative" => {
                now["guard"] = (armor.unwrap_or(0.) as i32).into();
                now["wear"] = slots(560..564);
                now["effects"] = self.kestrel_effects();
                now["shield"] = slot(564);
                if kind == "inventory" {
                    now["craft"] = slots(100..104);
                    now["result"] = slot(200);
                } else {
                    now["bin"] = json!({ "id": BIN, "full": false });
                    now["tabs"] = self.kestrel_tabs();
                    let shown = self.creative_screen.tabs.get(view(|v| v.tab));
                    now["searching"] = shown.is_some_and(|t| t.search).into();
                }
            }
            "crafting" => {
                now["craft"] = slots(100..109);
                now["result"] = slot(200);
                let one = |(i, (_, makes, needs)): (usize, &(usize, ItemStack, String))| json!({"id": i, "icon": i, "name": self.stack_hover_name(makes), "needs": needs});
                now["recipes"] = view(|v| v.ways.iter().enumerate().map(one).collect());
            }
            "furnace" => {
                now["slots"] = slots(300..303);
                self.kestrel_furnace(&mut now);
            }
            "chest" | "hopper" | "dispenser" => {
                now["slots"] = slots(300..300 + self.open_container_size());
            }
            _ => self.kestrel_station(kind, &mut now),
        }
        now
    }
    fn kestrel_furnace(&self, now: &mut Value) {
        let Some(BlockEntity::Furnace(f)) = self.container_kind() else {
            return;
        };
        let [lit, whole] = [f.lit_remaining, f.lit_total].map(|n| n as i32);
        let [done, needs] = [f.cooking_timer, f.cooking_total].map(|n| n as i32);
        now["burn"] = (lit as f32 / whole.max(1) as f32).min(1.).into();
        now["at"] = (done as f32 / needs.max(1) as f32).min(1.).into();
        let [puts, fuel] = [300, 301].map(|i| self.slot_view(i));
        let left = puts.as_ref().map_or(0, |s| s.count as i32) * needs - done;
        now["left"] = json!(if done > 0 { clock(left) } else { String::new() });
        let (note, warn) = match puts {
            None => ("Put in something to smelt or cook.".into(), false),
            Some(_) if done > 0 && lit > 0 => (format!("Done in {}", clock(left)), false),
            Some(_) if fuel.is_none() && lit == 0 => ("It needs fuel.".into(), true),
            Some(_) => (String::new(), false),
        };
        now["note"] = note.into();
        now["warn"] = warn.into();
    }
    fn kestrel_effects(&self) -> Value {
        let one = |e: &horizon_client::effects::EffectInstance| {
            let name = Text::translate(&format!("effect.minecraft.{}", e.id), &[]).plain();
            let level = format!("enchantment.level.{}", e.amplifier + 1);
            let name = match e.amplifier {
                1..=9 => format!("{name} {}", Text::translate(&level, &[]).plain()),
                _ => name,
            };
            let seconds = (e.duration + 19) / 20;
            let left = if e.duration < 0 {
                "No end".into()
            } else {
                format!("{}:{:02}", seconds / 60, seconds % 60)
            };
            json!({"id": e.id, "name": name, "left": left})
        };
        let all = self.potions.effects.list.iter();
        all.filter(|e| e.show_icon).map(one).collect()
    }

    /// What the grid can make, when the player's things changed.
    fn kestrel_ways(&mut self) {
        let mut had = DefaultHasher::new();
        for i in (0..36).chain(100..109) {
            let stack = self.slot_view(i);
            { stack.map(|s| (s.item.to_string(), s.count, s.damage)) }.hash(&mut had);
        }
        let had = had.finish();
        if view(|v| v.had == had) {
            return;
        }
        let ways = self.kestrel_recipes();
        view(|v| {
            v.icons = ways.iter().map(|w| w.1.clone()).collect();
            (v.ways, v.had) = (ways, had);
            v.lists += 1;
        });
    }

    /// The game's screen stays on its page with the player's own things, where every slot works
    /// as always. What there is to choose from is a list beside it.
    fn kestrel_goods(&mut self, fresh: bool) {
        if fresh {
            let first = self.creative_screen.tabs.iter().position(|t| !t.search);
            view(|v| v.tab = first.unwrap_or(0));
            self.kestrel_choose();
        } else if !self.creative_inventory_open() {
            // One of the game's keys went to its search.
            view(|v| v.tab = self.creative_screen.selected);
            let news = json!({ "set": { "finding": true } });
            seam::with(|k| k.news(News::View(news.to_string())));
            self.kestrel_choose();
        }
    }
    /// Let the game fill its list, and go back to the player's own things.
    fn kestrel_choose(&mut self) {
        let inventory = self.creative_screen.tabs.iter().position(|t| t.inventory);
        let Some(inventory) = inventory else { return };
        let (tab, find) = view(|v| (v.tab, v.find.clone()));
        self.creative_screen.select(tab);
        self.refresh_saved_hotbars();
        if self.creative_screen.tab().search {
            { &mut self.creative_screen.search }.set_value(&find);
        }
        let goods = self.creative_screen.items(&self.pack.names);
        self.creative_screen.select(inventory);
        let tabs = self.creative_screen.tabs.iter().map(|t| t.icon.clone());
        view(|v| {
            v.goods = goods.len();
            v.icons = goods.iter().cloned().chain(tabs).collect();
            v.lists += 1;
        });
    }
    fn kestrel_tabs(&self) -> Value {
        let (goods, shown) = view(|v| (v.goods, v.tab));
        let tabs = self.creative_screen.tabs.iter().enumerate();
        let one = |(i, t)| {
            let t: &horizon_client::creative::Tab = t;
            json!({
                "id": i, "name": self.creative_tab_title(t), "icon": goods + i, "on": i == shown,
                "search": t.search,
            })
        };
        tabs.filter(|(_, t)| !t.inventory).map(one).collect()
    }

    fn kestrel_chat(&self) -> Value {
        let mut now = kestrel_ideas(self.ui.chat_screen.as_ref());
        now["title"] = "".into();
        now["sleeping"] = (self.ui.in_bed_chat && self.sleeping.is_some()).into();
        now["limit"] = 256.into();
        now
    }

    /// What is below the pointer, line by line.
    fn kestrel_tip(&self, kind: &str) -> Vec<Vec<Run>> {
        if kind == "chat" {
            let hover = pointed().and_then(|s| s.hover);
            return hover.map_or_else(Vec::new, |h| kestrel_lines(&h.resolve_legacy()));
        }
        if self.carried.is_some() {
            return Vec::new();
        }
        let thing = |w: &What| matches!(w, What::Slot(_) | What::Press(_) | What::Icon(_));
        let stack = match over(self.kestrel_pointer(), thing) {
            Some(What::Slot(BIN)) => {
                let bin = self.translate_with_fallback("inventory.binSlot", "Destroy Item");
                return kestrel_lines(&Text::literal(bin));
            }
            Some(What::Slot(slot) | What::Press(slot)) => self.slot_view(slot),
            Some(What::Icon(at)) => {
                let goods = view(|v| v.goods);
                let tab = { self.creative_screen.tabs.iter() }.nth(at.wrapping_sub(goods));
                if let Some(tab) = tab.filter(|_| kind == "creative") {
                    return kestrel_lines(&Text::literal(self.creative_tab_title(tab)));
                }
                view(|v| v.icons.get(at).cloned())
            }
            _ => None,
        };
        let Some(stack) = stack else {
            return Vec::new();
        };
        let line = |(text, color): (Text, u32)| {
            let [r, g, b, _] = color.to_le_bytes();
            let usual = u32::from_be_bytes([0, r, g, b]);
            let text = text.resolve_legacy();
            let run = |s| Run {
                color: kestrel_run(s).color.or(Some(usual)),
                ..kestrel_run(s)
            };
            text.spans.iter().map(run).collect()
        };
        let mut lines: Vec<Vec<Run>> = self.stack_tooltip(&stack).into_iter().map(line).collect();
        // The game shows pictures of what is in a bundle, and the wheel chooses one.
        if let Some(data) = stack.data() {
            let shown = number_of_items_to_show(self.items(), &stack);
            for (i, one) in data.bundle_contents.iter().take(shown).enumerate() {
                let color = match data.bundle_selected.0 == i as i32 {
                    true => 0xffffff,
                    false => horizon_client::text::GRAY,
                };
                let name = format!("{} {}", one.count, self.stack_hover_name(one));
                lines.extend(kestrel_lines(&Text::literal(name).with_color(color)));
            }
        }
        lines
    }

    /// Draw into a place that Sparrow's look left. False if it isn't about one of these screens.
    pub(super) fn kestrel_view_picture(&mut self, batch: &mut HudBatch, one: &seam::Drawn) -> bool {
        let scale = batch.scale;
        let [x, y, w, h] = one.at;
        let start = batch.vertices.len();
        let middle = |by: f32| {
            let at = |from: f32, wide: f32| (from + ((wide - 16. * by) / 2.).round()) / scale;
            [at(x, w), at(y, h)]
        };
        match one.what {
            What::Slot(BIN) | What::Press(_) | What::Window | What::Line(..) => {}
            What::Slot(slot) => {
                let by = step(w);
                let stack = self.slot_view(slot);
                let drag = self.drag_view();
                batch.draw_transformed([0.; 2], by / scale, middle(by), |batch| {
                    self.draw_slot_item(batch, drag.as_ref(), slot, &stack, 0., 0.);
                });
            }
            What::Icon(at) => {
                let (stack, good) = view(|v| (v.icons.get(at).cloned(), at < v.goods));
                let by = if good { step(w) } else { w / 16. };
                if let Some(stack) = stack {
                    batch.draw_transformed([0.; 2], by / scale, middle(by), |batch| {
                        self.draw_item_icon(batch, &stack, 0., 0., -1, false);
                        self.draw_item_decorations(batch, &stack, 0., 0., None);
                    });
                }
            }
            What::Figure(which) => {
                let [x, y, w, h] = one.at.map(|n| n / scale);
                if which == 1 && self.mount_active() {
                    self.kestrel_animal(batch, [x, y, w, h]);
                    return true;
                }
                // From 1000 on it says how far the player is turned.
                super::kestrel_looks::turn(which.checked_sub(1000).map(|n| n as f32));
                // In the wardrobe each column has a set from the helmet down.
                if let Some(column) = which.checked_sub(10).filter(|n| *n < 990) {
                    let set = [0, 9, 18, 27].map(|row| {
                        let stack = self.slot_view(300 + row + column);
                        // An empty place has a pane of glass that says so.
                        stack.filter(|s| !s.item.ends_with("_stained_glass_pane"))
                    });
                    if set.iter().all(Option::is_none) {
                        return true;
                    }
                    super::kestrel_skyblock::dress(Some(set));
                }
                // Wings and hats need more room.
                let room = if which >= 1000 { 1.4 } else { 1. };
                let size = (h / 2.23).min(w / 0.9) / room;
                self.draw_player_preview(batch, x, y, x + w, y + h, size, 0.0625);
                super::kestrel_skyblock::dress(None);
                super::kestrel_looks::turn(None);
            }
            _ => return false,
        }
        cut(batch, start, one);
        true
    }
    /// What the player holds, above everything else in the screen.
    pub(super) fn kestrel_held(&mut self, batch: &mut HudBatch) {
        if self.kestrel_viewed().is_none_or(|kind| kind == "chat") {
            return;
        }
        let Some(mut stack) = self.carried.clone() else {
            return;
        };
        if let Some(drag) = self.drag_view() {
            if drag.left == 0 {
                return;
            }
            stack.count = drag.left;
        }
        let wide = seam::answer(|a| {
            let slot = |d: &&seam::Drawn| matches!(d.what, What::Slot(_));
            a.on_menu.iter().find(slot).map_or(46., |d| d.at[2])
        });
        let by = step(wide);
        let at = { self.kestrel_pointer() }.map(|n| (n - 8. * by) / batch.scale);
        batch.draw_transformed([0.; 2], by / batch.scale, at, |batch| {
            self.draw_item_icon(batch, &stack, 0., 0., -1, true);
            self.draw_item_decorations(batch, &stack, 0., 0., None);
        });
    }

    /// The wheel over a long tooltip. True if it rolled it.
    pub(super) fn kestrel_roll(&mut self, by: f32) -> bool {
        let tall = self.window.as_ref().map_or(900., |w| {
            w.inner_size().height as f32 / w.scale_factor() as f32 / 1.15
        });
        view(|v| {
            // As the theme counts the lines that fit when menus are large. In normal ones the wheel
            // turns a little past the end.
            let fit = |size: f32| ((tall - 40.) / 19. / size).max(4.) as i32;
            let long = v.tip.len() as i32;
            let Some(tips) = v.tips.as_mut().filter(|t| t.1 && by != 0. && long > fit(t.0)) else {
                return false;
            };
            tips.2 = (tips.2 - by.signum() as i32 * 2).clamp(0, long - fit(tips.0));
            let set = json!({ "tip_from": tips.2 });
            seam::with(|k| k.news(News::View(json!({ "set": set }).to_string())));
            true
        })
    }
    /// The mouse in one of these screens, after Sparrow heard of it. True if the game's own
    /// screen shouldn't hear of it.
    pub(super) fn kestrel_view_button(&mut self, button: MouseButton, down: bool) -> bool {
        if self.kestrel_paper_kind().is_some() {
            return true;
        }
        if view(|v| v.kind) == "chat" {
            if down
                && button == MouseButton::Left
                && let Some(style) = pointed()
            {
                self.chat_follow(style);
                self.kestrel_typed();
            }
            return true;
        }
        if !down {
            return view(|v| std::mem::take(&mut v.took));
        }
        let Some(good) = self.kestrel_good() else {
            return false;
        };
        let input = match button {
            MouseButton::Left | MouseButton::Right if self.has_shift_down() => Input::QuickMove,
            MouseButton::Left | MouseButton::Right => Input::Pickup,
            _ => Input::Clone,
        };
        view(|v| v.took = true);
        self.creative_take(Some(good), (button == MouseButton::Right).into(), input);
        true
    }
    /// A key in one of these screens. True if Sparrow or the list of goods took it.
    pub(super) fn kestrel_view_key(
        &mut self,
        key: KeyCode,
        repeat: bool,
        letter: Option<char>,
    ) -> bool {
        if let Some(kind) = self.kestrel_paper_kind() {
            return self.kestrel_paper_key(kind, key, repeat, letter);
        }
        if view(|v| v.kind) == "chat" {
            if matches!(
                key,
                KeyCode::Tab | KeyCode::ArrowUp | KeyCode::ArrowDown | KeyCode::Escape
            ) {
                self.chat_key_code(key, None);
                self.kestrel_typed();
            } else {
                self.kestrel_key(key, repeat, letter);
            }
            return true;
        }
        if key == KeyCode::Escape {
            return false;
        }
        if seam::answer(|a| a.typing) {
            self.kestrel_key(key, repeat, letter);
            return true;
        }
        let Some(good) = self.kestrel_good().filter(|_| self.carried.is_none()) else {
            return false;
        };
        let to = match self.settings.keys.container_hotbar_key(key) {
            Some(KeyCode::KeyF) => Some(40),
            Some(to) => HOTBAR_DIGITS.iter().position(|d| *d == to),
            None => None,
        };
        if let Some(to) = to {
            self.creative_take(Some(good), to as i32, Input::Swap);
        }
        to.is_some()
    }
    /// The game changed the message, such as with a completion.
    fn kestrel_typed(&self) {
        let Some(screen) = &self.ui.chat_screen else {
            return;
        };
        let now = screen.value();
        if view(|v| v.said != now) {
            view(|v| v.said = now.into());
            let news = json!({ "set": { "said": now } });
            seam::with(|k| k.news(News::View(news.to_string())));
        }
    }

    /// What the look of an open screen asks for.
    pub(super) fn kestrel_view_ask(
        &mut self,
        event_loop: &dyn super::EventLoopCtl,
        [name, what, words]: [String; 3],
    ) -> super::Result<()> {
        if name.starts_with("replay") {
            self.kestrel_replay_ask([name, what, words]);
            return Ok(());
        }
        let Some(kind) = self.kestrel_viewed() else {
            return Ok(());
        };
        if self.kestrel_paper_kind() == Some(kind) {
            return self.kestrel_paper_ask(event_loop, kind, [name, what, words]);
        }
        let press = what.split_once(' ').unwrap_or((&what, ""));
        let which = press.1.parse::<usize>().unwrap_or(0);
        match (&*name, kind, press.0) {
            ("view_close", "chat", _) => self.close_chat(ChatExit::Intentional),
            ("view_close", ..) => {
                self.close_container();
                self.set_screen(Screen::Playing);
                self.capture(true);
            }
            ("view_send", "chat", _) => {
                if let Some(screen) = self.ui.chat_screen.take() {
                    let message = horizon_client::chat::normalize_chat_message(&what);
                    self.submit_chat_line(screen, &message);
                }
                self.kestrel_typed();
            }
            ("view_text", "chat", "said") | ("view_press", "chat", "idea") => {
                let m = Measure(&self.gui.atlas.font);
                let c = chat_commands(&self.remote, &self.ui.registries);
                if let Some(screen) = self.ui.chat_screen.as_mut() {
                    if name == "view_text" {
                        screen.suggest_command(&m, &c, &words);
                        view(|v| v.said = words);
                    } else {
                        screen.take_idea(&m, &c, which);
                    }
                }
                self.kestrel_typed();
            }
            ("view_text", "creative", "find") => {
                let search = self.creative_screen.search_tab();
                view(|v| {
                    v.find = words;
                    v.tab = search.unwrap_or(v.tab);
                });
                self.kestrel_choose();
            }
            ("view_press", "creative", "tab") if which < self.creative_screen.tabs.len() => {
                view(|v| {
                    v.tab = which;
                    v.find.clear();
                });
                let news = json!({ "set": { "find": "" } });
                seam::with(|k| k.news(News::View(news.to_string())));
                self.kestrel_choose();
            }
            ("view_press", "chest" | "hopper" | "dispenser", what @ ("sort" | "all"))
                if self.kestrel_sorts() =>
            {
                match what {
                    "sort" => self.kestrel_sort(),
                    _ => self.kestrel_take_all(),
                }
            }
            (
                "view_press" | "view_text",
                "enchanting" | "anvil" | "beacon" | "trading" | "bench" | "brewing",
                what,
            ) => self.kestrel_station_ask(what, which, &words),
            ("view_press", "crafting", "lay") => {
                if let Some(entry) = view(|v| v.ways.get(which).map(|w| w.0)) {
                    self.recipe_place_once(entry);
                }
            }
            _ => {}
        }
        Ok(())
    }
}
/// What a command can go on with.
pub(super) fn kestrel_ideas(screen: Option<&ChatScreen>) -> Value {
    let ideas = screen.and_then(|s| s.ideas());
    let (all, on) = ideas.map_or((&[][..], 0), |(all, on, _)| (all, on));
    // The list keeps the chosen one in sight.
    let from = on.saturating_sub(3).min(all.len().saturating_sub(IDEAS));
    let shown = all.iter().enumerate().skip(from).take(IDEAS);
    let one = |(i, s): (usize, &horizon_client_core::suggestion::Suggestion)| {
        let note = s.tooltip.as_deref().unwrap_or("");
        json!({"id": i, "text": s.text, "note": note, "on": i == on})
    };
    // How the command goes on, or what is wrong with it.
    let usage = screen.filter(|_| all.is_empty());
    let usage = usage.map_or(&[][..], |s| s.usage()).iter().take(IDEAS);
    let line = |t: &Text| {
        let red = |s: &horizon_client::text::Span| s.style.color == Some(horizon_client::text::RED);
        json!({"text": t.plain(), "wrong": t.spans.iter().any(red)})
    };
    json!({
        "usage": usage.map(line).collect::<Value>(),
        "ideas": shown.map(one).collect::<Value>(), "more": all.len().saturating_sub(IDEAS),
    })
}
/// Change what the look remembers.
pub(super) fn tell_set(set: Value) {
    let news = json!({ "set": set }).to_string();
    seam::with(|k| k.news(News::View(news)));
}
/// Say something in the open window for three seconds.
pub(super) fn tell_note(text: &'static str) {
    view(|v| v.note = Some((text, Instant::now() + Duration::from_secs(3))));
}
fn tell_tip(tip: Vec<Vec<Run>>) {
    if view(|v| v.tip != tip) {
        view(|v| {
            // What changes in the same tooltip, such as a clock, doesn't roll it back.
            if v.tip.first() != tip.first()
                && let Some(tips) = &mut v.tips
            {
                tips.2 = 0;
            }
            v.tip.clone_from(&tip);
        });
        seam::with(|k| k.news(News::Tip(tip)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn items_fill_their_slot_in_whole_steps() {
        for (wide, by) in [(18., 1.), (42., 2.), (54., 3.), (10., 1.), (108., 6.)] {
            assert_eq!(step(wide), by, "{wide}");
        }
        assert_eq!(clock(19), "1 s");
        assert_eq!(clock(1200), "1 min");
        assert_eq!(clock(1300), "1 min 5 s");
    }
}
