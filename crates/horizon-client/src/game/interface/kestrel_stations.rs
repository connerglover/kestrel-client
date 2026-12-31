//! What Sparrow's look shows of stations and mounts, and what its buttons do there, as in
//! `Boxes.java`. The words and shapes are those of 1.8.9. Blocks that came later share one look.
use super::{
    Game,
    beacon::EFFECTS,
    kestrel_views::{clock, view},
    mount_menu,
    stations::{INPUT, Kind, RESULT},
    trading::{merchant_display_name, merchant_title},
};
use horizon_client::{
    brewing, containers::BlockEntity, items::ItemStack, mobs::nautilus, text::Text,
};
use horizon_items::banner_layer::BannerLayer;
use kestrel_seam::{self as seam, News};
use serde_json::{Value, json};

/// Pictures that the look asks for by number.
#[derive(Default)]
struct Icons(Vec<ItemStack>);
impl Icons {
    fn add(&mut self, stack: ItemStack) -> usize {
        self.0.push(stack);
        self.0.len() - 1
    }
}
fn levels(n: i32) -> String {
    format!("{n} level{}", if n == 1 { "" } else { "s" })
}

impl Game<'_> {
    pub(super) fn kestrel_station_kind(&self) -> Option<&'static str> {
        if self.mount_active() {
            return Some("horse");
        }
        let Some(station) = &self.station else {
            return match self.container_kind()? {
                BlockEntity::Brewing(_) => Some("brewing"),
                BlockEntity::Crafter(_) => Some("crafter"),
                _ => None,
            };
        };
        Some(match station.kind {
            Kind::Enchanting => "enchanting",
            Kind::Anvil => "anvil",
            Kind::Beacon => "beacon",
            Kind::Merchant => "trading",
            Kind::Grindstone
            | Kind::Smithing
            | Kind::Stonecutter
            | Kind::Cartography
            | Kind::Loom => "bench",
        })
    }
    /// Fill in what this kind of screen shows. The list of things is made anew each time.
    pub(super) fn kestrel_station(&mut self, kind: &str, now: &mut Value) {
        let mut icons = Icons::default();
        match kind {
            "horse" => self.kestrel_mount(now),
            "brewing" => self.kestrel_brewing(now, &mut icons),
            "crafter" => self.kestrel_crafter(now),
            _ => {
                let Some(station) = &self.station else { return };
                let title = station.kind.title_key();
                if self.remote_menu_title().is_none() {
                    now["title"] = self.translate_with_fallback(title, "").into();
                }
                let inputs = INPUT..INPUT + station.inputs.len();
                now["slots"] = inputs.map(|i| self.kestrel_full(i)).collect();
                now["result"] = self.kestrel_full(RESULT);
                now["full"] = self.slot_view(INPUT).is_some().into();
                match station.kind {
                    Kind::Enchanting => self.kestrel_enchanting(now, &mut icons),
                    Kind::Anvil => self.kestrel_anvil(now),
                    Kind::Beacon => self.kestrel_beacon(now),
                    Kind::Merchant => self.kestrel_trading(now, &mut icons),
                    _ => self.kestrel_bench(now, &mut icons),
                }
            }
        }
        view(|v| v.icons = icons.0);
    }
    fn kestrel_full(&self, slot: usize) -> Value {
        json!({"id": slot, "full": self.slot_view(slot).is_some()})
    }

    fn kestrel_enchanting(&self, now: &mut Value, icons: &mut Icons) {
        let Some(s) = &self.station else { return };
        now["item"] = self.kestrel_full(INPUT);
        now["lapis"] = self.kestrel_full(INPUT + 1);
        let lapis = s.inputs[1].as_ref().map_or(0, |l| l.count);
        let known = self.active_enchantment_definitions();
        let mut offers = Vec::new();
        for i in 0..3 {
            let (level, cost) = (s.offers.costs[i], i as u32 + 1);
            if level <= 0 {
                continue;
            }
            let why = if self.creative {
                String::new()
            } else if self.experience.level < level {
                format!("You need level {level}")
            } else if lapis < cost {
                format!("You need {cost} lapis lazuli")
            } else {
                String::new()
            };
            let name = s.offers.clues[i].as_ref();
            let name = name.map_or("Unknown enchantment".into(), |(id, l)| known.full_name(id, *l).0);
            offers.push(json!({
                "id": i, "name": name, "open": why.is_empty(), "cost": cost, "level": level,
                "note": if why.is_empty() { "Possibly more" } else { &why },
                "icon": icons.add(ItemStack::new("minecraft:lapis_lazuli", cost)),
            }));
        }
        now["note"] = match s.inputs[0] {
            None => "Put in an item and lapis lazuli.",
            Some(_) if offers.is_empty() => "This can't be enchanted, or already is.",
            Some(_) => "",
        }
        .into();
        now["offers"] = offers.into();
    }
    fn kestrel_anvil(&self, now: &mut Value) {
        let Some(s) = &self.station else { return };
        let cost = s.anvil.cost;
        let costly = cost >= 40 && !self.creative;
        let short = cost > self.experience.level && !self.creative;
        let nothing = s.inputs[0].is_some() && cost == 0;
        let apart = nothing && s.inputs[1].is_some();
        now["note"] = match &s.inputs[0] {
            None => String::new(),
            Some(_) if costly => "Too expensive. An anvil takes 39 levels at most.".into(),
            Some(_) if apart => "These two don't go together.".into(),
            Some(_) if nothing => {
                "Type a new name, or add the same item, its material or an enchanted book.".into()
            }
            Some(_) => format!("Costs {}", levels(cost)),
        }
        .into();
        now["warn"] = (costly || apart || short).into();
        now["cost"] = cost.into();
        // The game changes the name when another item comes.
        if view(|v| v.said != s.name) {
            view(|v| v.said.clone_from(&s.name));
            let news = json!({ "set": { "named": s.name } });
            seam::with(|k| k.news(News::View(news.to_string())));
        }
    }
    fn kestrel_beacon(&self, now: &mut Value) {
        let Some(s) = &self.station else { return };
        let (tall, [first, second]) = (self.beacon_levels(), s.beacon);
        let name = |e: usize| {
            let key = format!("effect.minecraft.{}", EFFECTS[e].0);
            Text::translate(&key, &[]).plain()
        };
        now["levels"] = tall.into();
        let power = |e: usize| {
            json!({
                "id": EFFECTS[e].0, "pick": e + 1, "name": name(e), "on": first == Some(e),
                "open": EFFECTS[e].1 <= tall, "tier": EFFECTS[e].1,
            })
        };
        now["powers"] = (0..5).map(power).collect();
        let more = |(e, again): (usize, &str)| {
            json!({
                "id": EFFECTS[e].0, "pick": e + 1, "name": name(e) + again,
                "on": tall >= 4 && second == Some(e), "open": tall >= 4 && first.is_some(),
            })
        };
        let all = [Some((5, "")), first.map(|e| (e, " II"))];
        now["more"] = all.into_iter().flatten().map(more).collect();
        now["note"] = match first {
            _ if tall < 1 => "Build a pyramid below the beacon to give it power.".into(),
            None => "Choose a power.".into(),
            Some(e) => {
                let more = match second.filter(|_| tall >= 4) {
                    Some(s) if s == e => " II".into(),
                    Some(s) => format!(" and {}", name(s)),
                    None => String::new(),
                };
                format!("{}{more} within {} blocks", name(e), tall * 10 + 10)
            }
        }
        .into();
        now["netherite"] = true.into();
        now["open"] = (s.inputs[0].is_some() && first.is_some()).into();
    }
    fn kestrel_trading(&self, now: &mut Value, icons: &mut Icons) {
        let Some(s) = &self.station else { return };
        let Some(m) = &s.merchant else { return };
        let (all, grows) = (&m.session, m.progress());
        let who = all.profession.trim_start_matches("minecraft:");
        let name = merchant_display_name(grows, who, m.name.clone());
        now["title"] = merchant_title(grows, all.level, name).resolve_legacy().plain().into();
        if grows && horizon_client::merchant::can_level_up(all.level) {
            use horizon_client::merchant::{max_xp, min_xp};
            let [from, to] = [min_xp(all.level), max_xp(all.level)];
            let part = (all.xp - from) as f32 / (to - from).max(1) as f32;
            now["grows"] = json!({ "at": part.clamp(0., 1.) });
        }
        let on = m.focused.map(|row| row + m.scroll);
        let put: Vec<_> = s.inputs.iter().flatten().collect();
        let own: Vec<_> = self.inventory.iter().flatten().collect();
        let mut offers = Vec::new();
        for (i, o) in all.offers.iter().enumerate() {
            let left = (o.max_uses - o.uses).max(0) as u32;
            let first = o.cost_a(self.items());
            let costs = [
                Some((&o.base_cost_a, first.count)),
                o.cost_b.as_ref().map(|c| (c, c.stack.count)),
            ];
            let (mut enough, mut within) = (left, left);
            let mut note = "Sold out".to_string();
            for (cost, needs) in costs.into_iter().flatten().rev() {
                let count = |of: &[&ItemStack]| -> u32 {
                    of.iter().filter(|s| cost.test(s)).map(|s| s.count).sum()
                };
                let inside = count(&put);
                let has = inside + count(&own);
                enough = enough.min(has / needs.max(1));
                within = within.min(inside / needs.max(1));
                if has < needs && left > 0 {
                    note = format!("You have {has} of {needs}");
                }
            }
            if enough > 0 {
                note = format!("Enough for {enough}");
            }
            let mut thing = |stack: ItemStack| {
                let name = self.stack_hover_name(&stack);
                json!({"count": stack.count, "name": name, "icon": icons.add(stack)})
            };
            let gives = o.result.data().and_then(|d| d.stored_enchantments.first());
            let known = self.active_enchantment_definitions();
            let gives = gives.map(|(id, l)| known.full_name(id, *l).0);
            offers.push(json!({
                "id": i, "on": on == Some(i), "open": !o.out_of_stock(), "enough": enough > 0,
                "note": note, "first": thing(first), "second": o.cost_b().map(&mut thing),
                "result": thing(o.result.clone()),
                "name": gives.unwrap_or_else(|| self.stack_hover_name(&o.result)),
            }));
            if on == Some(i) {
                now["note"] = match () {
                    () if left == 0 => "Sold out. Other trades can open it again.".into(),
                    () if within > 0 => format!("Take it. {left} more until it is sold out."),
                    () if enough > 0 => "Put in what it costs, or choose it again.".into(),
                    () => "You don't have enough for this.".into(),
                }
                .into();
            }
        }
        now["offers"] = offers.into();
    }
    /// The blocks that 1.8.9 doesn't have: things go in, and maybe there is a choice.
    fn kestrel_bench(&self, now: &mut Value, icons: &mut Icons) {
        let Some(s) = &self.station else { return };
        let (first, more) = (s.inputs[0].is_some(), s.inputs[1..].iter().any(Option::is_some));
        let done = s.result.is_some();
        let (names, note): (&[&str], _) = match s.kind {
            Kind::Smithing => (
                &["Template", "Item", "Material"],
                match () {
                    () if s.smithing_error => "These don't go together.",
                    () if done => "",
                    () if !first => "Put in a template first.",
                    () => "Add the item and its material.",
                },
            ),
            Kind::Grindstone => (
                &["Item", "Second one"],
                match () {
                    () if done => "It loses its enchantments. Curses stay.",
                    () if first || more => "Nothing can be taken off this.",
                    () => "Put in something enchanted, or two of a kind to repair.",
                },
            ),
            Kind::Cartography => (
                &["Map", "What to do"],
                match () {
                    () if done => "",
                    () if first && more => "That doesn't work with this map.",
                    () if first => "Paper makes it larger, a map copies it, a glass pane locks it.",
                    () => "Put in a map.",
                },
            ),
            Kind::Loom => (
                &["Banner", "Dye", "Pattern"],
                match () {
                    () if s.loom.has_max => "This banner is full.",
                    () if done => "",
                    () if s.loom.display => "Choose a pattern.",
                    () => "Put in a banner and a dye.",
                },
            ),
            _ => (
                &["Block"],
                match () {
                    () if done => "",
                    () if !s.stone.recipes.is_empty() => "Choose what to cut.",
                    () if first => "This can't be cut.",
                    () => "Put in a block of stone.",
                },
            ),
        };
        now["names"] = json!(names);
        now["note"] = note.into();
        now["warn"] = (s.smithing_error || s.loom.has_max).into();
        now["picks"] = matches!(s.kind, Kind::Loom | Kind::Stonecutter).into();
        now["choices"] = match s.kind {
            Kind::Stonecutter if first => {
                let one = |(i, r): (usize, &horizon_client::stations::Stonecutting)| {
                    let name = self.stack_hover_name(&r.result);
                    json!({
                        "id": i, "name": name, "note": format!("{} from one", r.result.count),
                        "on": s.selected == Some(i), "icon": icons.add(r.result.clone()),
                    })
                };
                s.stone.recipes.iter().enumerate().map(one).collect()
            }
            Kind::Loom if s.loom.display => {
                let dye = s.inputs[1].as_ref().map_or("white", |d| {
                    let name = d.item.trim_start_matches("minecraft:");
                    name.strip_suffix("_dye").unwrap_or("white")
                });
                let banner = s.inputs[0].as_ref().map_or("minecraft:white_banner", |b| &b.item);
                let one = |(i, p): (usize, &std::sync::Arc<str>)| {
                    let mut shown = ItemStack::new(banner, 1);
                    shown.data_mut().banner_patterns = vec![BannerLayer::new(p, dye)];
                    let key = p.trim_start_matches("minecraft:");
                    let key = format!("block.minecraft.banner.{key}.{dye}");
                    json!({
                        "id": i, "name": self.translate_with_fallback(&key, key.as_str()),
                        "note": "", "on": s.loom.selected == Some(i), "icon": icons.add(shown),
                    })
                };
                s.loom.patterns.iter().enumerate().map(one).collect()
            }
            _ => json!([]),
        };
    }
    fn kestrel_brewing(&self, now: &mut Value, icons: &mut Icons) {
        let Some(BlockEntity::Brewing(b)) = self.container_kind() else {
            return;
        };
        now["slots"] = (300..305).map(|i| self.kestrel_full(i)).collect();
        let (left, whole) = (b.brew_time, b.total_brew_time.max(1));
        let at = if left > 0 { 1. - left as f32 / whole as f32 } else { 0. };
        now["at"] = at.clamp(0., 1.).into();
        now["burn"] = (b.fuel as f32 / b.total_fuel.max(1) as f32).clamp(0., 1.).into();
        let known = &self.stations().brewing;
        let bottles = (300..303).filter_map(|i| self.slot_view(i));
        let first = { bottles }.next();
        let [with, fuel] = [303, 304].map(|i| self.slot_view(i));
        let from = { first.clone() }.unwrap_or_else(|| Self::kestrel_water());
        now["with"] = self.stack_hover_name(&from).into();
        let mut list = |from: &ItemStack| {
            let mut all = Vec::new();
            for (i, r) in known.recipes.iter().enumerate() {
                // What only changes the bottle or does nothing comes last or not at all.
                let does = self.kestrel_potion(&r.output);
                let base = r.output.potion().is_some_and(|p| p.ends_with("awkward"));
                if !r.input.test(from) || does.is_empty() && !base {
                    continue;
                }
                let Some(item) = r.reagent.items.iter().min() else {
                    continue;
                };
                let puts = ItemStack::new(item, 1);
                let own = self.inventory.iter().flatten();
                let have: u32 = own.filter(|s| r.reagent.test(s)).map(|s| s.count).sum();
                let have = match have {
                    0 => "you have none".into(),
                    n => format!("you have {n}"),
                };
                let made = ItemStack {
                    item: from.item.clone(),
                    ..r.output.clone()
                };
                let made = if r.output.item == from.item { r.output.clone() } else { made };
                all.push((
                    !base,
                    json!({
                        "id": i, "name": self.stack_hover_name(&made), "effect": does,
                        "needs": format!("{}, {have}", self.stack_hover_name(&puts)),
                        "open": have != "you have none", "first": icons.add(puts),
                        "icon": icons.add(made),
                    }),
                ));
            }
            all.sort_by_key(|a| a.0);
            all.into_iter().map(|a| a.1).collect::<Value>()
        };
        now["recipes"] = list(&from);
        if from.potion().is_some_and(|p| p.ends_with("water")) {
            let awkward = known.recipes.iter().map(|r| &r.output);
            let awkward = { awkward }.find(|o| o.potion().is_some_and(|p| p.ends_with("awkward")));
            if let Some(awkward) = awkward {
                now["later"] = list(awkward);
            }
        }
        let makes = { first.as_ref().zip(with.as_ref()) }.and_then(|(f, w)| known.find(f, w));
        let (note, warn) = match (&first, &with, makes) {
            (None, ..) => ("Put in bottles of water.".into(), false),
            (_, None, _) => ("Add an ingredient.".into(), false),
            (.., None) => ("This does nothing with these bottles.".into(), true),
            _ if b.fuel <= 0 && fuel.is_none() => ("It needs blaze powder.".into(), true),
            (.., Some(r)) => {
                let does = self.kestrel_potion(&r.output);
                let name = self.stack_hover_name(&r.output);
                let does = if does.is_empty() { does } else { format!(" ({does})") };
                let left = clock(if left > 0 { left } else { whole.max(400) });
                (format!("Makes {name}{does} in {left}"), false)
            }
        };
        now["note"] = note.into();
        now["warn"] = warn.into();
    }
    fn kestrel_water() -> ItemStack {
        ItemStack::new("minecraft:potion", 1).with_potion("minecraft:water")
    }
    /// The first thing that a potion does, and how long.
    fn kestrel_potion(&self, potion: &ItemStack) -> String {
        let all = brewing::contents_effects(potion);
        let Some((id, ticks, level)) = all.first() else {
            return String::new();
        };
        let key = format!("effect.minecraft.{}", id.trim_start_matches("minecraft:"));
        let name = Text::translate(&key, &[]).plain();
        let level = match level {
            1..=9 => {
                let level = format!("enchantment.level.{}", level + 1);
                format!(" {}", Text::translate(&level, &[]).plain())
            }
            _ => String::new(),
        };
        let time = if *ticks > 1 {
            format!(", {}:{:02}", ticks / 1200, ticks / 20 % 60)
        } else {
            String::new()
        };
        format!("{name}{level}{time}")
    }
    fn kestrel_crafter(&self, now: &mut Value) {
        let Some(BlockEntity::Crafter(c)) = self.container_kind() else {
            return;
        };
        let one = |i: usize| {
            let mut one = self.kestrel_full(300 + i);
            one["off"] = c.disabled[i].into();
            one
        };
        now["craft"] = (0..9).map(one).collect();
        now["result"] = self.kestrel_full(309);
        now["note"] = "Click an empty place to keep it empty. Redstone makes one.".into();
    }
    fn kestrel_mount(&self, now: &mut Value) {
        let Some((columns, saddle, armor)) = self.mount_layout_inputs() else {
            return;
        };
        let id = self.mount_menu.opened_mob();
        let Some(m) = self.mobs.iter().find(|m| Some(m.id) == id) else {
            return;
        };
        let name = m.custom_name.clone().unwrap_or_else(|| {
            let kind = m.kind.id.trim_start_matches("minecraft:");
            self.translate_with_fallback(&format!("entity.minecraft.{kind}"), kind)
        });
        now["title"] = name.into();
        if saddle {
            now["saddle"] = self.kestrel_full(mount_menu::SADDLE);
        }
        if armor {
            now["armor"] = self.kestrel_full(mount_menu::ARMOR);
        }
        let chest = mount_menu::CHEST..mount_menu::CHEST + columns * 3;
        now["slots"] = chest.map(|i| self.kestrel_full(i)).collect();
        now["columns"] = columns.into();
        let (speed, jump) = (m.attrs.speed, m.attrs.jump_strength);
        // Bred horses reach at most 30 health, 0.3375 speed and 1 jump strength.
        let mut facts = vec![
            json!({
                "name": "Health", "at": (m.health / 30.).clamp(0., 1.),
                "value": format!("{} of {}", m.health.round(), m.attrs.max_health.round()),
            }),
            json!({
                "name": "Speed", "at": (speed / 0.3375).clamp(0., 1.),
                "value": format!("{:.1} blocks a second", speed * 43.17),
            }),
        ];
        if !nautilus::is_nautilus(m.species()) && jump > 0. {
            let high = -0.181_758_495_2 * jump.powi(3) + 3.689_713_992 * jump.powi(2)
                + 2.128_599_134 * jump
                - 0.343_930_367;
            facts.push(json!({
                "name": "Jump", "at": jump.clamp(0., 1.),
                "value": format!("{:.1} blocks", high.max(0.)),
            }));
        }
        now["facts"] = facts.into();
    }

    /// A button of a station's look, or its field for a name.
    pub(super) fn kestrel_station_ask(&mut self, what: &str, which: usize, words: &str) {
        let Some(kind) = self.station.as_ref().map(|s| s.kind) else {
            if what == "steep" {
                self.kestrel_steep(which);
            }
            return;
        };
        match (kind, what) {
            (Kind::Enchanting, "offer") if which < 3 => self.click_enchant(which),
            (Kind::Anvil, "named") => {
                if let Some(s) = &mut self.station {
                    s.rename.set_value(words);
                    s.name.clone_from(&s.rename.value);
                    view(|v| v.said.clone_from(&s.name));
                }
                self.station_changed();
                self.remote_anvil_rename();
            }
            (Kind::Beacon, "start") => {
                let sel = self.station.as_ref().map(|s| (s.beacon, s.inputs[0].is_some()));
                if let Some((sel @ [Some(_), _], true)) = sel {
                    self.confirm_beacon(sel);
                    self.close_beacon_screen();
                }
            }
            (Kind::Beacon, "power" | "more") => {
                let tall = self.beacon_levels();
                let Some(e) = which.checked_sub(1).filter(|e| *e < EFFECTS.len()) else {
                    return;
                };
                let Some(s) = &mut self.station else { return };
                if what == "power" && e < 5 && EFFECTS[e].1 <= tall {
                    s.beacon[0] = Some(e);
                    s.beacon[1] = s.beacon[1].filter(|second| *second == 5);
                } else if what == "more" && tall >= 4 && (e == 5 || s.beacon[0] == Some(e)) {
                    s.beacon[1] = Some(e);
                }
            }
            (Kind::Merchant, "offer") => {
                let Some(m) = self.station.as_mut().and_then(|s| s.merchant.as_mut()) else {
                    return;
                };
                if which < m.session.offers.len() {
                    (m.scroll, m.focused) = (0, Some(which));
                    self.try_move_items(which);
                }
            }
            (Kind::Loom, "choose") => {
                self.loom_button(which);
            }
            (Kind::Stonecutter, "choose") => {
                self.stonecutter_choose(which);
            }
            _ => {}
        }
    }
    /// Put one of an ingredient into the brewing stand.
    fn kestrel_steep(&mut self, which: usize) {
        if self.carried.is_some() {
            return;
        }
        let recipe = self.stations().brewing.recipes.get(which);
        let Some(needs) = recipe.map(|r| r.reagent.clone()) else {
            return;
        };
        if self.slot_view(303).is_some_and(|s| !needs.test(&s)) {
            self.kestrel_click(303, 0, horizon_client::menu::Input::QuickMove);
        }
        let from = (0..36).find(|i| self.slot_view(*i).is_some_and(|s| needs.test(&s)));
        if let Some(from) = from {
            self.kestrel_one(from, &[303]);
        }
    }
}
