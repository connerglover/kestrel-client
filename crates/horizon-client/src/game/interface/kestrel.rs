//! Sparrow's place in the client: once a frame it hears how the game is, it takes the input
//! while one of its menus is open, and the game carries out what it asks for.
use super::{EventLoopCtl, Game, Screen};
use serde_json::json;
use horizon_client::{
    actions::Action,
    hud::HudBatch,
    items::ItemStack,
    particles::TrackingTarget,
    text::{Text, WHITE},
    title,
};
use kestrel_seam::{
    self as seam, Answered, Ask, Counted, Effect, Here, Hud, Input, Key, Listed, Menu, News, Now,
    Place, Players, Run, Said, Server, Stack, Stuff, What, Words, World,
    live::{self, Wire as _},
};
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    path::PathBuf,
    sync::mpsc::{Receiver, Sender, channel},
    time::{Duration, Instant},
};
use winit::{
    event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent},
    keyboard::{KeyCode, PhysicalKey},
};

/// The game's own name for the menu that Right Shift opens.
const QUICK: Screen = Screen::Overlay("kestrel");

type Pinged = (String, Option<Answered>);

/// What Sparrow's side of the client remembers between frames.
#[derive(Default)]
struct State {
    menu: Menu,
    told: Option<(u64, bool, usize)>,
    attacks: i32,
    uses: i32,
    wheel: i32,
    hurts: i32,
    hits: i32,
    landed: i32,
    won: i32,
    reach: f32,
    hurting: bool,
    /// The server that the player joined, by name and address.
    server: [String; 2],
    loading: bool,
    opening: (String, bool),
    place: Option<Place>,
    players: Option<Players>,
    pings: HashMap<String, Option<Answered>>,
    answers: Option<(Sender<Pinged>, Receiver<Pinged>)>,
    pointer: [f32; 2],
    /// Whom the player hit last, and when.
    struck: Option<(i32, Instant)>,
    /// How often a totem saved the player, and others that they saw: who, and their name.
    saved: i32,
    others: Vec<(i32, String, i32)>,
    /// What SkyBlock wrote last, and when Sparrow looked.
    sky: Option<(Instant, seam::Sky)>,
    /// What the game uses and what the computer has, in megabytes, and when it was asked.
    memory: Option<(Instant, [i32; 2])>,
}
thread_local! {
    static STATE: RefCell<State> = RefCell::default();
}
fn state<T>(work: impl FnOnce(&mut State) -> T) -> T {
    STATE.with_borrow_mut(work)
}
/// Which place the player is in, as Sparrow's menu calls it.
pub(super) fn place_id() -> Option<String> {
    let place = state(|s| s.place.clone())?;
    Some(if place.address.is_empty() {
        format!("world:{}", place.world)
    } else {
        format!("server:{}", place.address)
    })
}
pub(super) fn last_menu() -> Menu {
    state(|s| s.menu)
}
thread_local! {
    /// When something came from the server last, and until when nothing did.
    static HEARD: Cell<Option<Instant>> = const { Cell::new(None) };
    static QUIET: Cell<Option<Instant>> = const { Cell::new(None) };
}
/// Something came from the server.
pub(super) fn heard() {
    HEARD.set(Some(Instant::now()));
}
/// What the world is called that opens or closes, and whether it is a new one.
pub(super) fn opening() -> (String, bool) {
    state(|s| s.opening.clone())
}
fn tell(news: News) {
    seam::with(|k| k.news(news));
}
/// A line in the open menu.
pub(super) fn say(text: String) {
    tell(News::Say(text));
}

/// The number that LWJGL, and so Sparrow, has for a key.
fn number(key: KeyCode) -> i32 {
    use KeyCode as K;
    match key {
        K::Escape => 1,
        K::Digit1 => 2,
        K::Digit2 => 3,
        K::Digit3 => 4,
        K::Digit4 => 5,
        K::Digit5 => 6,
        K::Digit6 => 7,
        K::Digit7 => 8,
        K::Digit8 => 9,
        K::Digit9 => 10,
        K::Digit0 => 11,
        K::Minus => 12,
        K::Equal => 13,
        K::Backspace => 14,
        K::Tab => 15,
        K::KeyQ => 16,
        K::KeyW => 17,
        K::KeyE => 18,
        K::KeyR => 19,
        K::KeyT => 20,
        K::KeyY => 21,
        K::KeyU => 22,
        K::KeyI => 23,
        K::KeyO => 24,
        K::KeyP => 25,
        K::BracketLeft => 26,
        K::BracketRight => 27,
        K::Enter => 28,
        K::ControlLeft => 29,
        K::KeyA => 30,
        K::KeyS => 31,
        K::KeyD => 32,
        K::KeyF => 33,
        K::KeyG => 34,
        K::KeyH => 35,
        K::KeyJ => 36,
        K::KeyK => 37,
        K::KeyL => 38,
        K::Semicolon => 39,
        K::Quote => 40,
        K::Backquote => 41,
        K::ShiftLeft => 42,
        K::Backslash => 43,
        K::KeyZ => 44,
        K::KeyX => 45,
        K::KeyC => 46,
        K::KeyV => 47,
        K::KeyB => 48,
        K::KeyN => 49,
        K::KeyM => 50,
        K::Comma => 51,
        K::Period => 52,
        K::Slash => 53,
        K::ShiftRight => 54,
        K::NumpadMultiply => 55,
        K::AltLeft => 56,
        K::Space => 57,
        K::CapsLock => 58,
        K::F1 => 59,
        K::F2 => 60,
        K::F3 => 61,
        K::F4 => 62,
        K::F5 => 63,
        K::F6 => 64,
        K::F7 => 65,
        K::F8 => 66,
        K::F9 => 67,
        K::F10 => 68,
        K::NumLock => 69,
        K::ScrollLock => 70,
        K::Numpad7 => 71,
        K::Numpad8 => 72,
        K::Numpad9 => 73,
        K::NumpadSubtract => 74,
        K::Numpad4 => 75,
        K::Numpad5 => 76,
        K::Numpad6 => 77,
        K::NumpadAdd => 78,
        K::Numpad1 => 79,
        K::Numpad2 => 80,
        K::Numpad3 => 81,
        K::Numpad0 => 82,
        K::NumpadDecimal => 83,
        K::F11 => 87,
        K::F12 => 88,
        K::NumpadEnter => 156,
        K::ControlRight => 157,
        K::NumpadDivide => 181,
        K::AltRight => 184,
        K::Home => 199,
        K::ArrowUp => 200,
        K::PageUp => 201,
        K::ArrowLeft => 203,
        K::ArrowRight => 205,
        K::End => 207,
        K::ArrowDown => 208,
        K::PageDown => 209,
        K::Insert => 210,
        K::Delete => 211,
        _ => 0,
    }
}
/// Mouse buttons count up from -100.
fn button(button: MouseButton) -> i32 {
    match button {
        MouseButton::Left => 0,
        MouseButton::Right => 1,
        MouseButton::Middle => 2,
        MouseButton::Back => 3,
        MouseButton::Forward => 4,
        MouseButton::Other(n) => i32::from(n),
    }
}

impl Game<'_> {
    /// The server that the player joined last, by name and address. One that they didn't choose
    /// in Sparrow's list, such as from the launcher, has no name.
    pub(super) fn kestrel_server_name(&self) -> [String; 2] {
        let [name, address] = state(|s| s.server.clone());
        match self.last_server.address() {
            Some(a) if address.is_empty() || !a.starts_with(&address) => [String::new(), a.into()],
            _ => [name, address],
        }
    }
    /// Which of Sparrow's menus stands in for the game's own screen.
    pub(super) fn kestrel_menu(&self) -> Menu {
        if !seam::on() || seam::answer(|a| a.broken) {
            return Menu::None;
        }
        if seam::answer(|a| a.views) && self.kestrel_paper_kind().is_some() {
            return Menu::View;
        }
        if self.dialog_open() {
            return Menu::None;
        }
        if super::kestrel_stage::staged()
            || self.integrated_starting.is_some()
            || self.pending_entry.is_some()
        {
            return Menu::Home;
        }
        if let Some(title) = &self.title {
            let main = matches!(title.mode, title::Mode::Main);
            return if main && self.screen == Screen::Playing {
                Menu::Home
            } else {
                Menu::None
            };
        }
        if self.server_packs.prompt.is_some() || self.remote_screen_up() {
            return Menu::None;
        }
        if self.kestrel_view_kind().is_some() {
            return Menu::View;
        }
        match self.screen {
            Screen::Paused if self.pause_menu => Menu::Paused,
            Screen::Dead => Menu::Dead,
            QUICK => Menu::Quick,
            _ => Menu::None,
        }
    }
    /// Sparrow draws instead of the screen that is open.
    pub(in crate::game) fn kestrel_covers(&self) -> bool {
        self.kestrel_menu() != Menu::None
    }
    /// Whether Sparrow draws this part of the HUD, or hides all of it.
    pub(in crate::game) fn kestrel_hides(&self, layer: &str) -> bool {
        if !seam::on() {
            return false;
        }
        if super::kestrel_stage::staged() {
            return true;
        }
        let covers = self.kestrel_covers();
        seam::answer(|a| match layer {
            _ if a.clear && covers => true,
            "minecraft:hotbar"
            | "minecraft:player_health"
            | "minecraft:contextual_info_bar"
            | "minecraft:selected_item_name"
            | "minecraft:vehicle_health"
            | "minecraft:boss_overlay"
            | "minecraft:overlay_message"
            | "minecraft:title"
            | "minecraft:scoreboard_sidebar"
            | "minecraft:spectator_tooltip"
            | "minecraft:effects" => a.all,
            "minecraft:sleep_overlay" => a.covers,
            // Sparrow's own shows the messages while the chat is closed.
            "minecraft:chat" => {
                let own = a.places.get(2).is_some_and(|p| p.0 == 2);
                own && self.screen != Screen::Chat
            }
            "debug" => a.all,
            _ => false,
        })
    }

    fn kestrel_words(&self, text: &Text) -> Words {
        let text = text.resolve_legacy();
        Words {
            wide: self.gui.atlas.font.width_text(&text),
            runs: text.spans.iter().map(kestrel_run).collect(),
        }
    }
    /// A message came. True if the player hides messages like it. Plugins may color it.
    pub(in crate::game) fn kestrel_said(&self, text: &mut Text) -> bool {
        use horizon_client::text::ClickEvent;
        if !seam::on() {
            return false;
        }
        let mut read = text.resolve_legacy();
        if self.kestrel_sky_said(&mut read, "") {
            return true;
        }
        if super::kestrel_skyblock::here() {
            text.clone_from(&read);
        }
        let text = read;
        super::kestrel_views::said(&text);
        let mut said = Said::default();
        for span in &text.spans {
            let mut run = kestrel_run(span);
            match &span.style.click {
                Some(ClickEvent::OpenUrl(_)) => run.under = true,
                Some(ClickEvent::RunCommand(c)) if said.commands.len() < 16 => {
                    said.commands
                        .push(format!("/{}", c.trim_start_matches('/')));
                }
                _ => {}
            }
            said.runs.push(run);
        }
        let own = self.options.player_name();
        let plain = text.plain();
        if let Some(names) = self.remote.as_ref().map(|r| r.kestrel_names()) {
            let by = kestrel_writer(&plain, names.iter().map(|n| &*n.1));
            if let Some((id, name)) = names.iter().find(|n| Some(&*n.1) == by) {
                (said.by, said.face) = (name.clone(), Some(*id));
            }
        } else if let Some(name) = kestrel_writer(&plain, [&*own].into_iter()) {
            said.by = name.into();
        }
        seam::with(|k| k.said(said)) == Some(true)
    }
    /// The list of players shows, or not any more. True if Sparrow draws it.
    pub(in crate::game) fn kestrel_players(
        &self,
        list: Option<(&[horizon_client::tab_list::TabPlayer], bool)>,
    ) -> bool {
        use horizon_client::{scoreboard as sb, tab_list};
        if !seam::on() {
            return false;
        }
        let lists = seam::answer(|a| a.lists);
        let shown = list.map(|(players, _)| tab_list::ordered_players(players, &self.score.board));
        super::kestrel_looks::listed(shown.iter().flatten().map(|p| p.uuid));
        let now = list.filter(|_| lists).map(|(players, heads)| {
            let board = &self.score.board;
            let objective = board.display_objective(sb::SLOT_LIST);
            let me = self.options.player_name();
            let one = |p: &tab_list::TabPlayer| {
                let away = p.game_mode == 3;
                let points = objective.filter(|_| !away).and_then(|o| {
                    let score = board.score(&p.name, &o.name)?;
                    Some(Text::literal(score.value.to_string()))
                });
                Listed {
                    id: p.uuid,
                    name: self.kestrel_words(&tab_list::name_for_display(p, board)),
                    ping: p.latency,
                    away,
                    own: p.name == me,
                    icon: super::kestrel_looks::icon(p.uuid, p.name == me),
                    score: points.map(|p| self.kestrel_words(&p)).unwrap_or_default(),
                }
            };
            let lines = |text: &Option<Text>| {
                let all = text.as_ref().map(|t| kestrel_lines(&t.resolve_legacy()));
                all.unwrap_or_default()
            };
            Players {
                all: tab_list::ordered_players(players, board)
                    .into_iter()
                    .map(one)
                    .collect(),
                hearts: objective.map(|o| o.render_type == sb::RenderType::Hearts),
                heads,
                above: lines(&self.tab_list.header),
                below: lines(&self.tab_list.footer),
            }
        });
        if state(|s| s.players != now) {
            state(|s| s.players.clone_from(&now));
            tell(News::Players(now));
        }
        lists
    }
    /// A totem saved someone.
    pub(in crate::game) fn kestrel_saved(&mut self, who: TrackingTarget) {
        let TrackingTarget::Entity(id) = who else {
            state(|s| s.saved += 1);
            return;
        };
        let mut names = self.remote_player_names().into_iter();
        let Some((_, name)) = names.find(|(one, _)| *one == id as u32) else {
            return;
        };
        let name = name.to_owned();
        state(|s| {
            // The last one comes first.
            let at = s.others.iter().position(|o| o.1 == name);
            let count = at.map_or(0, |at| s.others.remove(at).2);
            s.others.insert(0, (id, name, count + 1));
            s.others.truncate(4);
        });
    }
    /// Someone died. A plugin may have a sound for those the player just hit.
    pub(in crate::game) fn kestrel_died(&mut self, id: i32) {
        state(|s| s.others.retain(|o| o.0 != id));
        let own = |s: &mut State| {
            let own = s
                .struck
                .is_some_and(|(who, when)| who == id && when.elapsed().as_secs() < 5);
            own.then(|| s.struck = None)
        };
        let Some(which) =
            super::kestrel_changes::change("kill_sound").filter(|_| state(own).is_some())
        else {
            return;
        };
        let sound = match which.round() as i32 {
            0 => "minecraft:entity.experience_orb.pickup",
            1 => "minecraft:entity.player.levelup",
            2 => "minecraft:block.note_block.bell",
            3 => "minecraft:block.anvil.land",
            4 => "minecraft:entity.item.pickup",
            5 => "minecraft:entity.firework_rocket.blast",
            _ => "minecraft:entity.lightning_bolt.thunder",
        };
        self.audio.play_ui(sound, 1., 1.);
    }
    /// A server put the player into another world.
    pub(in crate::game) fn kestrel_arrived(&self) {
        super::kestrel_lost::kestrel_joined();
        self.kestrel_hops();
        tell(News::Arrived);
    }
    /// Where the player is now.
    fn kestrel_place(&self, plays: bool) {
        let now = plays.then(|| {
            if self.remote.as_ref().is_some_and(|r| r.external_server) {
                let [name, address] = state(|s| s.server.clone());
                let name = if name.is_empty() {
                    address.clone()
                } else {
                    name
                };
                return Place {
                    world: String::new(),
                    address,
                    name,
                };
            }
            // The inner server has the world. The window's own save is only a stand-in for it.
            let own = self.integrated.as_ref();
            Place {
                world: own.map(|i| i.save_folder.clone()).unwrap_or_default(),
                address: String::new(),
                name: own.map(|i| i.world_name.clone()).unwrap_or_default(),
            }
        });
        // Loading another world isn't leaving this one until its first frame.
        if state(|s| s.place != now) {
            state(|s| s.place.clone_from(&now));
            QUIET.set(None);
            tell(News::Place(now));
        }
    }
    fn kestrel_stack(&self, stack: Option<&ItemStack>) -> Stack {
        let Some(stack) = stack else {
            return Stack::default();
        };
        let usual = self.item_rarity(&stack.item);
        Stack {
            name: stack.item.to_string(),
            title: self.styled_stack_name(stack).plain(),
            color: match horizon_client::item_tooltip::rarity(stack, &usual) {
                "uncommon" => 0xff_ff55,
                "rare" => 0x55_ffff,
                "epic" => 0xff_55ff,
                _ => WHITE & 0xff_ffff,
            },
            count: stack.count as i32,
            damage: stack.damage as i32,
            whole: self.items().get(&stack.item).map_or(0, |i| i.max_damage) as i32,
        }
    }

    /// Before anything of a frame is drawn.
    pub(in crate::game) fn kestrel_now(&mut self) {
        if !seam::on() {
            return;
        }
        let Some(size) = self
            .renderer
            .as_ref()
            .map(|r| [r.config.width, r.config.height])
        else {
            return;
        };
        if self.title.is_some() || super::kestrel_stage::staged() {
            self.kestrel_tapes();
        }
        self.kestrel_blocks();
        self.kestrel_changes();
        let away = !self.focused;
        seam::answer(|a| a.away = away);
        self.kestrel_lists();
        let menu = self.kestrel_menu();
        let was = state(|s| std::mem::replace(&mut s.menu, menu));
        if menu != was && !matches!(menu, Menu::None | Menu::View) {
            self.kestrel_news();
        }
        if let Some(mut all) = SPEAKERS.lock().unwrap().take() {
            let wanted = &self.settings.sound_device;
            if !wanted.is_empty() && !all.contains(wanted) {
                all.push(wanted.clone());
            }
            all.dedup();
            all.insert(0, String::new());
            let one = |id: &String| {
                let name = if id.is_empty() { "The computer's choice" } else { id };
                json!({ "id": id, "name": name, "on": id == wanted })
            };
            let all: Vec<_> = all.iter().map(one).collect();
            tell(News::View(json!({ "speakers": all }).to_string()));
        }
        self.kestrel_views(menu);
        let plays = self.title.is_none()
            && self.player.is_some()
            && menu != Menu::Home
            && self.pending_save.is_none();
        let veil = self.kestrel_veil(menu, plays);
        let chat = |key: &str| self.settings.file.double(key) as f32;
        let mut now = Now {
            size,
            dpi: self.window.as_ref().map_or(1., |w| w.scale_factor()) as f32,
            gui: Self::gui_metrics(size, self.settings.gui_scale_inputs()).scale,
            seen: plays
                && !self.ui.hide_gui
                && !self.remote_screen_up()
                && !self.kestrel_watching(),
            menu,
            veil,
            player: self.options.player_name(),
            mode: self.mode.name().into(),
            chat: seam::Chat {
                width: chat("chatWidth"),
                closed: chat("chatHeightUnfocused"),
                open: chat("chatHeightFocused"),
                scale: chat("chatScale"),
                opacity: chat("chatOpacity"),
                hidden: self.settings.file.int("chatVisibility") == 2,
            },
            ..Now::default()
        };
        if plays {
            self.kestrel_plays(&mut now);
        } else {
            state(|s| s.told = None);
        }
        seam::with(|k| k.now(now));
        self.kestrel_place(plays);
        self.kestrel_stays(plays);
        self.kestrel_sky(plays);
        self.kestrel_skyblock(plays);
        self.kestrel_online(plays);
        // Files that Sparrow's look needs from the resource pack.
        for name in seam::answer(|a| std::mem::take(&mut a.art)) {
            let file = self
                .pack
                .source
                .read(&format!("assets/minecraft/{name}"))
                .ok();
            seam::with(|k| k.art(&name, file));
        }
    }

    /// What fights go by in this version.
    fn kestrel_duel(&mut self, now: &mut Now, duel: &mut live::Duel) {
        // What the mace adds, density included.
        duel.smash = self.smash_damage_bonus("minecraft:player", None);
        let partial = self.clock.fraction() as f32;
        let pace = self.main_hand_attack_speed();
        duel.charge = if self.legacy_rules() { 1. } else { self.hand_strength.scale(partial, pace) };
        duel.critical = self.critical_attack(duel.charge).into();
        duel.raised = self.player_is_blocking().into();
        if let Some(p) = &self.player {
            (duel.fell, duel.gliding) = (p.fall_distance as f32, p.fall_flying.into());
        }
        duel.wings = u8::from({ self.armor[1].as_ref() }.is_some_and(|s| s.item.ends_with("elytra")));
        state(|s| {
            duel.saved = s.saved;
            for (to, (_, name, count)) in duel.others.iter_mut().zip(&s.others) {
                (to.name, to.count) = (live::Text::new(name), *count);
            }
        });
        let all = || self.inventory.iter().take(36).chain([&self.offhand]).flatten();
        let waits = self.cooldowns.remaining().filter(|(_, left)| *left > 0);
        let mut waits: Vec<_> = waits
            .map(|(group, left)| {
                let left = left as f32 - partial;
                let part = self.cooldowns.percent(group, partial).max(0.001);
                // Most groups are named after their item. For the rest something carried says it.
                let of = |s: &&ItemStack| {
                    let usual = self.items().get(&s.item).and_then(|i| i.use_cooldown.as_ref());
                    horizon_client::cooldowns::group(s, usual) == *group
                };
                let name = all().find(of).map_or(group, |s| &s.item);
                (name.to_string(), [left.max(0.) / 20., left / part / 20.])
            })
            .collect();
        // In one order, whatever the map's own is.
        waits.sort_by(|a, b| a.0.cmp(&b.0));
        now.stuff.waits = waits;
    }
    fn kestrel_plays(&mut self, now: &mut Now) {
        let mut duel = live::Duel::default();
        self.kestrel_duel(now, &mut duel);
        let Some(p) = &self.player else { return };
        let free = self.screen == Screen::Playing;
        let held = |a: Action| u8::from(free && self.keys.held(a));
        let effects = &self.potions.effects;
        let most = p.attribute("minecraft:max_health").unwrap_or(20.) as f32;
        let armor = p.attribute("minecraft:armor").unwrap_or(0.) as i32;
        let [x, y, z] = [p.position.x, p.position.y, p.position.z];
        let at = [x, y, z].map(|n| n.floor() as i32);
        let away = self.remote.as_ref().filter(|r| r.external_server);
        let hurting = p.health.hurt.cooldown > 0;
        let creature = self.crosshair_living().is_some();

        let mut g = live::Game::EMPTY;
        g.duel = duel;
        state(|s| {
            if hurting && !s.hurting {
                s.hurts += 1;
            }
            s.hurting = hurting;
            g.keys.attacks = s.attacks;
            g.keys.uses = s.uses;
            g.wheel.turned = s.wheel;
            g.fight = live::Fight {
                hits: s.hits,
                hurts: s.hurts,
                reach: s.reach,
            };
            now.counted = Counted {
                won: s.won,
                swings: self.swings_started as i32,
                landed: s.landed,
                reach: s.reach,
                mined: 0,
            };
            g.server.address = live::Text::new(if away.is_some() { &s.server[1] } else { "" });
        });
        g.always.fps = self.fps as i32;
        let known = state(|s| s.memory).filter(|(at, _)| at.elapsed().as_millis() < 500);
        let known = known.unwrap_or_else(|| {
            let read = horizon_client::debug_overlay::ProcessMemory::read();
            let most = read.map_or([0, 0], |m| [m.used, m.max].map(|n| (n >> 20) as i32));
            (Instant::now(), most)
        });
        state(|s| s.memory = Some(known));
        [g.always.memory, g.always.memory_most] = known.1;
        g.always.now = self.started.elapsed().as_millis() as i32;
        g.keys = live::Keys {
            forward: held(Action::Forward),
            left: held(Action::Left),
            back: held(Action::Back),
            right: held(Action::Right),
            jump: held(Action::Jump),
            sneak: held(Action::Sneak),
            sprint: held(Action::Sprint),
            attack: u8::from(free && self.physical_buttons.contains(&MouseButton::Left)),
            use_item: u8::from(free && self.physical_buttons.contains(&MouseButton::Right)),
            ..g.keys
        };
        g.player = live::Player {
            x,
            y,
            z,
            yaw: self.yaw,
            pitch: self.pitch,
            health: p.health.health(),
            health_most: most,
            absorption: p.health.absorption(),
            hunger: p.health.food.food,
            saturation: p.health.food.saturation,
            air: p.air,
            armor,
            level: self.experience.level,
            progress: self.experience.progress,
            ground: p.ground.on_ground.into(),
            sprinting: p.sprinting.into(),
            sneaking: held(Action::Sneak),
            flying: p.flying.into(),
            riding: self.riding.is_some().into(),
            water: p.is_eye_in_fluid(horizon_client::motion::WATER).into(),
            dimension: match self.dim.id() {
                "minecraft:the_nether" => -1,
                "minecraft:the_end" => 1,
                _ => 0,
            },
        };
        g.items.chosen = self.selected as i32;
        let light = self.world.light(at[0], at[1], at[2]);
        g.world = live::World {
            age: self.world.game_time as i32,
            time: self.world.day_time.rem_euclid(24_000) as i32,
            raining: (self.weather_levels(1.).0 > 0.2).into(),
            light: i32::from((light & 15).max(light >> 4)),
            entities: self.mobs.len() as i32,
            chunks: self.renderer.as_ref().map_or(0, |r| r.drawn_sections) as i32,
            biome: live::Text::new(self.biome_at([x, y, z]).trim_start_matches("minecraft:")),
            pack: live::Text::new(
                self.settings
                    .resource_packs
                    .last()
                    .map_or("Default", |p| p.trim_start_matches("file/")),
            ),
        };
        g.server.on = away.is_some().into();
        g.server.ping = away.and_then(|_| self.own_latency()).unwrap_or(0).max(0);
        g.server.players = away.map_or(1, |r| r.listed_player_count()) as i32;
        g.act.creature = creature.into();
        g.land.map = 0;
        if let Some(hit) = self.pick().filter(|_| !creature) {
            let state = self.world.block(hit.pos[0], hit.pos[1], hit.pos[2]);
            let name = self.res.facts().get(state).name.to_string();
            [g.block.x, g.block.y, g.block.z] = hit.pos;
            let block = Text::translate(&format!("block.{}", name.replace(':', ".")), &[]);
            now.stuff.block = Stack {
                title: block.plain(),
                name,
                count: 1,
                ..Stack::default()
            };
        }

        let stack = |s: &Option<ItemStack>| self.kestrel_stack(s.as_ref());
        now.stuff = Stuff {
            hand: self.kestrel_stack(self.inventory.get(self.selected).and_then(|s| s.as_ref())),
            armor: std::array::from_fn(|i| stack(&self.armor[i])),
            other: stack(&self.offhand),
            slots: self.inventory.iter().take(36).map(stack).collect(),
            effects: effects
                .list
                .iter()
                .filter(|e| e.show_icon)
                .map(|e| Effect {
                    name: e.id.into(),
                    title: Text::translate(&format!("effect.minecraft.{}", e.id), &[]).plain(),
                    level: e.amplifier + 1,
                    ticks: e.duration,
                })
                .collect(),
            block: std::mem::take(&mut now.stuff.block),
            waits: std::mem::take(&mut now.stuff.waits),
        };
        now.held = if free {
            seam::answer(|a| a.watched.clone())
                .into_iter()
                .filter(|code| self.kestrel_down(*code))
                .collect()
        } else {
            Vec::new()
        };
        now.live = Some(Box::new(g));

        // The HUD's facts change with the game's steps, not with its frames.
        let fresh = (self.visual_ticks() as u64, self.debug, self.selected);
        if state(|s| s.told.replace(fresh)) != Some(fresh) {
            let mut hud = self.kestrel_hud();
            hud.pinned = self.kestrel_pinned();
            if let Some((slot, left, words, on)) = self.kestrel_watch() {
                hud.watch = Some((slot, left, self.kestrel_words(&words), on));
            }
            now.hud = Some(hud);
        }
    }
    pub(super) fn kestrel_down(&self, code: i32) -> bool {
        if code < 0 {
            self.physical_buttons
                .iter()
                .any(|b| button(*b) == code + 100)
        } else {
            self.physical_keys.iter().any(|k| number(*k) == code)
        }
    }

    /// What the chosen item can do, which is all of its lines but its name.
    fn kestrel_details(&self) -> Vec<Words> {
        const MOST: usize = 6;
        let held = self.inventory[self.selected].as_ref();
        let Some(held) = held.filter(|_| super::kestrel_changes::on("item_details")) else {
            return Vec::new();
        };
        let lines = self.stack_tooltip(held).into_iter().skip(1);
        let lines = lines.filter(|(text, _)| !text.plain().trim().is_empty());
        let grey = |(text, _): (Text, u32)| {
            let mut words = self.kestrel_words(&text);
            for run in &mut words.runs {
                run.color = run.color.or(Some(0xaaaaaa));
            }
            words
        };
        lines.take(MOST).map(grey).collect()
    }
    /// Hypixel says everything as text, in SkyBlock too. Sparrow reads it a few times in a second.
    fn kestrel_sky(&mut self, plays: bool) {
        use horizon_client::tab_list;
        let late = |s: &mut State| s.sky.as_ref().is_none_or(|(at, _)| at.elapsed().as_millis() >= 250);
        if !state(late) {
            return;
        }
        let plain = |text: &Text| text.spans.iter().map(|s| &*s.text).collect::<String>();
        let board = self.sidebar_objective().filter(|_| plays).map(|o| {
            let (title, lines) = horizon_client::hud_overlays::sidebar_contents(&self.score.board, o);
            (plain(&title), lines.iter().map(|l| plain(&l.name)).collect())
        });
        let mut now = seam::Sky::default();
        let here = |(title, lines): &(String, Vec<String>)| {
            title.to_uppercase().contains("SKYBLOCK")
                || lines.iter().any(|l| {
                    // A picture that no letter stands for can be in the middle of it.
                    let shown = |c: &char| c.is_ascii();
                    l.chars().filter(shown).collect::<String>().trim_end().ends_with("hypixel.net")
                })
        };
        if let Some((title, board)) = board.filter(here) {
            if !title.to_uppercase().contains("SKYBLOCK") {
                let thing = |s: &Option<ItemStack>| {
                    s.as_ref().map_or_else(Default::default, |s| {
                        let kind = s.item.trim_start_matches("minecraft:").to_string();
                        (kind, self.real_stack_name(s).plain(), s.count)
                    })
                };
                now.bag = self.inventory.iter().take(36).map(thing).collect();
            }
            (now.title, now.board) = (title, board);
            if let Some((players, ..)) = self.remote_tab_players() {
                let board = &self.score.board;
                let all = tab_list::ordered_players(&players, board).into_iter();
                now.tab = all.map(|p| plain(&tab_list::name_for_display(p, board))).collect();
            }
            if let Some(below) = &self.tab_list.footer {
                now.below = plain(below).split('\n').map(Into::into).collect();
            }
            let t = &self.titles;
            if let Some(text) = t.overlay.as_ref().filter(|_| t.overlay_time > 0) {
                now.action = plain(text);
            }
        }
        let new = state(|s| {
            let was = s.sky.replace((Instant::now(), now.clone()));
            was.map_or(!now.title.is_empty(), |w| w.1 != now)
        });
        if new {
            tell(News::Sky(now));
        }
    }
    fn kestrel_hud(&self) -> Hud {
        let Some(p) = &self.player else {
            return Hud::default();
        };
        let spectator = self.spectator();
        let part = |left: i32, of: f32| (left as f32 / of).min(1.);
        let t = &self.titles;
        let name = &self.tool_highlight;
        Hud {
            tick: self.visual_ticks() as i32,
            spectator,
            bars: !self.creative && !spectator,
            hurt: p.health.hurt.cooldown > 0,
            hardcore: self.level.hardcore,
            under: p.is_eye_in_fluid(horizon_client::motion::WATER),
            mount: self.mount_index().map(|i| {
                let m = &self.mobs[i];
                [m.health, m.attrs.max_health as f32]
            }),
            jump: (!spectator && self.jumpable_mount()).then_some(self.mount.jump_scale),
            pinned: Vec::new(),
            meal: self.inventory.get(self.selected).and_then(Option::as_ref).and_then(|s| {
                let usual = self.items().get(&s.item).and_then(|i| i.food);
                let (full, rich) = horizon_client::item_sync::food(s, usual)?;
                Some((full as i32, rich))
            }),
            frames: if self.debug && self.debug_charts.fps {
                let all = &self.debug_charts.frame_times;
                (0..all.len()).map(|n| (all.get(n, 0) as f32 / 1e5).round() / 10.).collect()
            } else {
                Vec::new()
            },
            level_wide: self
                .gui
                .atlas
                .font
                .width_text(&Text::literal(self.experience.level.to_string())),
            item_name: name.last.as_ref().filter(|_| name.timer > 0).map(|last| {
                let text = name.tip.clone().unwrap_or_else(|| last.styled());
                (self.kestrel_words(&text), part(name.timer, 10.))
            }),
            item_lines: self.kestrel_details(),
            action: t
                .overlay
                .as_ref()
                .filter(|_| t.overlay_time > 0)
                .map(|text| (self.kestrel_words(text), part(t.overlay_time, 20.))),
            title: t.title.as_ref().filter(|_| t.time > 0).map(|title| {
                let left = if t.time > t.fade_out + t.stay {
                    (t.fade_in + t.stay + t.fade_out - t.time) as f32 / t.fade_in.max(1) as f32
                } else {
                    part(t.time, t.fade_out.max(1) as f32)
                };
                let below = t.subtitle.as_ref().map(|s| self.kestrel_words(s));
                (self.kestrel_words(title), below.unwrap_or_default(), left)
            }),
            bosses: self
                .boss_overlay
                .bars(self.visual_millis() as u128)
                .iter()
                .map(|b| (self.kestrel_words(&b.name), b.progress))
                .collect(),
            board: self.sidebar_objective().map(|objective| {
                let (title, lines) =
                    horizon_client::hud_overlays::sidebar_contents(&self.score.board, objective);
                let lines = lines
                    .iter()
                    .map(|l| (self.kestrel_words(&l.name), self.kestrel_words(&l.score)));
                (self.kestrel_words(&title), lines.collect())
            }),
            debug: self.debug,
            sleep: match self.sleep_timer {
                0 => 0.,
                n if n <= 100 => n as f32 / 100.,
                n => (1. - (n - 100) as f32 / 10.).max(0.),
            },
            weak: self.kestrel_weak(),
            watch: None,
        }
    }

    /// Servers say something every second. Without a word for three, the player hears of it.
    fn kestrel_weak(&self) -> Option<(String, u64, bool)> {
        let away = self.remote.as_ref().is_some_and(|r| r.external_server);
        let still = HEARD.get().filter(|_| away)?.elapsed();
        let again = if still.as_secs() >= 3 {
            QUIET.set(Some(Instant::now()));
            false
        } else {
            let quiet = QUIET.get()?;
            if quiet.elapsed().as_millis() > 2200 {
                QUIET.set(None);
                return None;
            }
            true
        };
        let [name, address] = self.kestrel_server_name();
        let name = if name.is_empty() { address } else { name };
        Some((name, if again { 0 } else { still.as_secs() }, again))
    }

    /// What only the game can draw, where Sparrow left room for it in its last frame.
    pub(in crate::game) fn kestrel_pictures(&mut self, batch: &mut HudBatch, menu: bool) {
        if !seam::on() {
            return;
        }
        if !menu {
            self.kestrel_tint(batch);
        }
        if menu == (self.screen != Screen::Playing) {
            self.kestrel_alert(batch);
        }
        let all = seam::answer(|a| {
            if menu {
                a.on_menu.clone()
            } else {
                a.on_hud.clone()
            }
        });
        for one in all {
            if self.kestrel_view_picture(batch, &one) {
                continue;
            }
            let [x, y, w, _] = one.at.map(|n| n / batch.scale);
            if let What::Sky(which) = one.what {
                self.kestrel_paint(batch, which, [x, y], w);
                continue;
            }
            let stack = |name: &str, count: i32| {
                let known = self.items().get(name).is_some();
                known.then(|| ItemStack::new(name, count.max(1) as u32))
            };
            let draw = match &one.what {
                What::Item(name, left) => {
                    let Some(mut s) = stack(name, 1) else {
                        continue;
                    };
                    let whole = self.items().get(&s.item).map_or(0, |i| i.max_damage);
                    s.damage = (whole as f32 * (1. - left)).round().max(0.) as u32;
                    Some(s)
                }
                What::Items(name, count) => stack(name, *count),
                What::Head(id) => {
                    let skin = self.player_face_skin(*id);
                    let mut draws = Vec::new();
                    let all = u32::MAX;
                    horizon_client::tab_list::face(&mut draws, &skin, 0, 0, 8, true, false, all);
                    batch.draw_transformed([0.; 2], w / 8., [x, y], |batch| {
                        horizon_client::hud_layout::paint(batch, &self.gui.atlas, &draws);
                    });
                    continue;
                }
                What::Place(slot) if self.spectator_gui.is_menu_active() => {
                    let draws = self.kestrel_watch_piece(*slot);
                    batch.draw_transformed([0.; 2], w / 16., [x, y], |batch| {
                        horizon_client::hud_layout::paint(batch, &self.gui.atlas, &draws);
                    });
                    continue;
                }
                What::Place(slot) => self.inventory.get(*slot).cloned().flatten(),
                What::Effect(name) => {
                    let sprite = format!("mob_effect/{name}");
                    batch.draw_transformed([0.; 2], w / 18., [x, y], |batch| {
                        batch.sprite(&self.gui.atlas, &sprite, 0., 0.);
                    });
                    continue;
                }
                _ => continue,
            };
            if let Some(stack) = draw {
                let start = batch.vertices.len();
                batch.draw_transformed([0.; 2], w / 16., [x, y], |batch| {
                    self.draw_item_icon(batch, &stack, 0., 0., -1, false);
                    self.draw_item_decorations(batch, &stack, 0., 0., None);
                });
                super::kestrel_views::cut(batch, start, &one);
            }
        }
        if menu {
            self.kestrel_held(batch);
        }
    }
    /// Where the pointer is, in the window's pixels.
    pub(super) fn kestrel_pointer(&self) -> [f32; 2] {
        state(|s| s.pointer)
    }

    /// An event of the window. True when Sparrow took it.
    pub(in crate::game) fn kestrel_event(&mut self, event: &WindowEvent) -> bool {
        if !seam::on() || self.pack_reload.is_some() {
            return false;
        }
        if let WindowEvent::CursorMoved { position, .. } = event {
            state(|s| s.pointer = [position.x as f32, position.y as f32]);
        }
        self.kestrel_sweeps(event);
        let menu = self.kestrel_menu();
        let [shift, ctrl] = [self.modifiers.shift_key(), self.modifiers.control_key()];
        if menu == Menu::None {
            if self.kestrel_replay_event(event) {
                return true;
            }
            if self.screen == Screen::Playing && self.title.is_none() {
                self.kestrel_plays_event(event);
                if let WindowEvent::KeyboardInput { event, .. } = event
                    && let PhysicalKey::Code(key) = event.physical_key
                    && event.state == ElementState::Pressed
                {
                    return self.kestrel_press(key, event.repeat, None);
                }
            }
            return false;
        }
        let input = match event {
            WindowEvent::CursorMoved { .. } => Input::Pointer {
                at: state(|s| s.pointer),
                alt: self.modifiers.alt_key(),
            },
            WindowEvent::MouseInput {
                state, button: b, ..
            } => Input::Button {
                which: button(*b),
                down: *state == ElementState::Pressed,
                shift,
                ctrl,
            },
            WindowEvent::MouseWheel { delta, .. } => {
                let notches = match delta {
                    MouseScrollDelta::LineDelta(_, y) => *y,
                    MouseScrollDelta::PixelDelta(p) => p.y as f32 / 40.,
                };
                // A long tooltip comes before the list behind it.
                if menu == Menu::View && self.kestrel_roll(notches) {
                    return true;
                }
                Input::Wheel {
                    notches,
                    shift,
                    ctrl,
                }
            }
            WindowEvent::KeyboardInput { event, .. } => {
                let PhysicalKey::Code(key) = event.physical_key else {
                    return true;
                };
                if event.state != ElementState::Pressed {
                    // The game must not think that a key stays down.
                    return false;
                }
                let letter = event.text.as_ref().and_then(|t| t.chars().next());
                return self.kestrel_press(key, event.repeat, letter);
            }
            _ => return false,
        };
        seam::with(|k| k.input(input));
        match event {
            _ if menu != Menu::View => true,
            WindowEvent::MouseInput { state, button, .. } => {
                self.kestrel_view_button(*button, *state == ElementState::Pressed)
            }
            // The wheel chooses what comes out of a bundle.
            WindowEvent::MouseWheel { delta, .. } => {
                let (x, y) = match delta {
                    MouseScrollDelta::LineDelta(x, y) => (f64::from(*x), f64::from(*y)),
                    MouseScrollDelta::PixelDelta(p) => (p.x / 40., p.y / 40.),
                };
                self.bundle_scroll(x, y);
                true
            }
            // The game follows the pointer while someone spreads things over slots.
            WindowEvent::CursorMoved { .. } => false,
            _ => true,
        }
    }
    /// A key that goes down. False when the game must act on it too.
    pub(in crate::game) fn kestrel_press(
        &mut self,
        key: KeyCode,
        repeat: bool,
        letter: Option<char>,
    ) -> bool {
        match self.kestrel_menu() {
            Menu::View => self.kestrel_view_key(key, repeat, letter),
            Menu::None => {
                let quick = key == KeyCode::ShiftRight
                    && !repeat
                    && seam::on()
                    && self.screen == Screen::Playing
                    && self.title.is_none()
                    && self.player.is_some()
                    && !self.remote_screen_up();
                if quick {
                    self.kestrel_quick();
                }
                quick
            }
            _ => {
                self.kestrel_key(key, repeat, letter);
                true
            }
        }
    }
    pub(super) fn kestrel_key(&self, key: KeyCode, repeat: bool, letter: Option<char>) {
        let input = Input::Key {
            code: number(key),
            shift: self.modifiers.shift_key(),
            ctrl: self.modifiers.control_key() || self.modifiers.super_key(),
            repeat,
            letter: letter.filter(|l| !l.is_control()),
        };
        seam::with(|k| k.input(input));
    }
    /// Clicks and the wheel, for plugins that count them.
    fn kestrel_plays_event(&self, event: &WindowEvent) {
        match event {
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                button,
                ..
            } => {
                // shortcut: an attack at a creature in reach counts as a hit without waiting
                // for the server's answer, until its damage packet is used for this.
                let struck = self.crosshair_entity_hit();
                let hit = struck.as_ref().map(|h| h.distance as f32);
                state(|s| match button {
                    MouseButton::Left => {
                        s.attacks += 1;
                        if let Some(reach) = hit {
                            s.hits += 1;
                            s.landed += 1;
                            s.reach = reach;
                            s.struck = struck.map(|h| (h.id, Instant::now()));
                        }
                    }
                    MouseButton::Right => s.uses += 1,
                    _ => {}
                });
            }
            WindowEvent::MouseWheel {
                delta: MouseScrollDelta::LineDelta(_, y),
                ..
            } => state(|s| s.wheel += y.signum() as i32),
            _ => {}
        }
    }
    pub(super) fn kestrel_quick(&mut self) {
        self.keys.clear();
        self.set_screen(QUICK);
        self.capture(false);
    }

    /// Lists for the menu that just opened.
    fn kestrel_news(&mut self) {
        let languages = horizon_client::lang::available(&[&self.pack.source]);
        let languages = languages.into_iter().map(|l| [l.label(), l.code]);
        tell(News::Languages(languages.map(|[a, b]| [b, a]).collect()));
        self.kestrel_options();
        self.kestrel_stage_forgets();
        self.kestrel_me();
        kestrel_speakers();
        if self.title.is_some() || super::kestrel_stage::staged() {
            tell(News::Worlds(kestrel_worlds()));
            self.kestrel_servers();
        }
        self.kestrel_here();
    }
    /// Who plays, for the page with the skins.
    fn kestrel_me(&self) {
        let auth = horizon_client::auth::current();
        let name = self.options.player_name();
        let uuid = match &auth {
            Some(a) => a.uuid,
            None => horizon_protocol::crypto::offline_uuid(&name),
        };
        let me = seam::Me {
            name,
            id: auth.as_ref().map_or_else(String::new, |a| format!("{:032x}", a.uuid)),
            session: auth.map_or_else(String::new, |a| a.access_token().into()),
        };
        let usual = horizon_client::tab_list::default_skin(uuid);
        seam::with(|k| k.me(me, format!("textures/{usual}.png")));
    }
    fn kestrel_becomes(&mut self, me: &seam::Me) {
        use horizon_client::auth;
        let Some(uuid) = auth::parse_uuid(&me.id) else {
            return;
        };
        auth::set_current(auth::AuthSession::new(&me.name, uuid, &me.session));
        auth::prepare_chat_keys(true);
        self.options.player_name = Some(me.name.clone());
        horizon_client::telemetry::note_player(&me.name);
        self.kestrel_me();
    }
    pub(super) fn kestrel_options(&self) {
        // Horizon's friends are a service that this build leaves out, and emotes belong to
        // Sparrow's Online Play.
        let emotes = super::kestrel_looks::there();
        let keys = horizon_client::keybinds::all_mappings()
            .filter(|(id, ..)| *id != "key.friends" && (emotes || *id != "key.emote"));
        let keys = keys.map(|(id, usual, group)| Key {
            id: (*id).into(),
            label: horizon_client::lang::tr(id, &[]),
            group: horizon_client::lang::tr(&format!("key.category.minecraft.{group}"), &[]),
            key: self.settings.keys.get(id).into(),
            usual: (*usual).into(),
        });
        tell(News::Keys(keys.collect()));
        let all = [
            self.settings.file.serialize(),
            self.settings.horizon.serialize(),
            self.settings.extras.serialize(),
        ];
        tell(News::Options(all.join("\n")));
    }
    /// Change the player's own world, which the server thread has.
    fn kestrel_server(&self, change: impl FnOnce(&mut Game<'_>) + Send + 'static) {
        if let Some(server) = &self.integrated {
            server.call(change);
        }
        self.kestrel_here();
    }
    /// Where the player is, or nothing in a world of their own.
    /// A server that something else than Sparrow's menu joins, such as the start of the game.
    pub(super) fn kestrel_joins(&self, address: &str, name: Option<&str>) {
        state(|s| {
            if s.server[1] != address {
                s.server = [name.unwrap_or(address), address].map(Into::into);
            }
        });
    }
    pub(super) fn kestrel_address(&self) -> String {
        let away = self.remote.as_ref().is_some_and(|r| r.external_server);
        if away { state(|s| s.server[1].clone()) } else { String::new() }
    }
    pub(in crate::game) fn kestrel_here(&self) {
        let plays = self.title.is_none() && !super::kestrel_stage::staged();
        let here = (plays && self.player.is_some()).then(|| {
            let away = self.remote.as_ref().filter(|r| r.external_server);
            // The world is the server thread's, and only that one knows these.
            let own = self.integrated.as_ref().and_then(|server| {
                server.call(|g| {
                    let rules = g.ui.rules.available_rules();
                    let rules =
                        rules.filter_map(|r| Some((r.name.clone(), g.ui.rules.get(&r.name)?)));
                    let rules = rules.map(|(name, value)| {
                        let name = name.trim_start_matches("minecraft:").to_owned();
                        (name, value.to_string())
                    });
                    (g.server_options(), g.level.seed, rules.collect::<Vec<_>>())
                })
            });
            let (own, seed, rules) = match own {
                Some((own, seed, rules)) => (Some(own), Some(seed), rules),
                None => (None, None, Vec::new()),
            };
            let kept =
                { rules.iter() }.any(|(name, value)| name == "keep_inventory" && value == "true");
            let [name, address] = state(|s| s.server.clone());
            Here {
                name: if away.is_some() {
                    name
                } else {
                    let own = self.integrated.as_ref();
                    own.map(|i| i.world_name.clone()).unwrap_or_default()
                },
                address: if away.is_some() {
                    address
                } else {
                    String::new()
                },
                mode: self.mode.id(),
                hardcore: self.level.hardcore,
                difficulty: own.as_ref().map_or(0, |o| o.difficulty.into()),
                seed,
                cheats: own.as_ref().is_some_and(|o| o.cheats),
                locked: own.as_ref().is_some_and(|o| o.difficulty_locked),
                port: own.as_ref().and_then(|o| o.port),
                rules,
                packs: away.and_then(|_| {
                    let file = horizon_client::multiplayer::servers_file(&kestrel_saves());
                    let (shown, hidden) = horizon_protocol::servers::load_all(&file);
                    let mut all = shown.into_iter().chain(hidden);
                    let address = state(|s| s.server[1].clone());
                    all.find(|s| s.ip == address)?.accept_textures
                }),
                players: away.map_or(1, |r| r.listed_player_count()) as i32,
                ping: away.and_then(|_| self.own_latency()).unwrap_or(0),
                death: (self.screen == Screen::Dead).then(|| {
                    let sent = self.remote.as_ref().and_then(|r| r.kestrel_death());
                    let cause = self.ui.death_text.as_ref().or(sent);
                    cause.map(|c| self.kestrel_words(c)).unwrap_or_default()
                }),
                score: self.experience.score,
                at: self.player.as_ref().map_or([0; 3], |p| {
                    [p.position.x, p.position.y, p.position.z].map(|n| n.floor() as i32)
                }),
                keeps: self
                    .player
                    .as_ref()
                    .filter(|_| away.is_none())
                    .and_then(|p| {
                        let gone = p.position.y < f64::from(self.world.bottom_y());
                        (kept || !gone).then_some(kept)
                    }),
            }
        });
        tell(News::Here(here));
    }
    fn kestrel_servers(&self) {
        let saved = horizon_protocol::servers::load(&horizon_client::multiplayer::servers_file(
            &kestrel_saves(),
        ));
        let all = saved.into_iter().map(|s| Server {
            state: state(|t| t.pings.get(&s.ip).cloned()),
            packs: s.accept_textures,
            name: s.name,
            address: s.ip,
        });
        tell(News::Servers(all.collect()));
    }
    /// Ask each saved server how it is, away from the game's thread.
    fn kestrel_check(&self) {
        let file = horizon_client::multiplayer::servers_file(&kestrel_saves());
        let to = state(|s| {
            s.pings.clear();
            s.answers.get_or_insert_with(channel).0.clone()
        });
        for server in horizon_protocol::servers::load(&file) {
            let to = to.clone();
            let work = move || {
                let answer = horizon_client::net::ping(&server.ip, Duration::from_secs(5)).ok();
                let _ = to.send((server.ip, answer.map(|(json, ping)| answered(&json, ping))));
            };
            let _ = std::thread::Builder::new()
                .name("kestrel-ping".into())
                .spawn(work);
        }
    }

    /// Between frames: what the player asked for in Sparrow's menus.
    pub(in crate::game) fn kestrel_asks(&mut self, event_loop: &dyn EventLoopCtl) {
        if !seam::on() {
            return;
        }
        let mut heard = false;
        while let Some((address, answer)) = state(|s| {
            s.answers
                .as_ref()
                .and_then(|(_, from)| from.try_recv().ok())
        }) {
            state(|s| s.pings.insert(address, answer));
            heard = true;
        }
        if heard {
            self.kestrel_servers();
        }
        let loading = self.integrated_starting.is_some() || self.pending_entry.is_some();
        if state(|s| std::mem::replace(&mut s.loading, loading)) && !loading {
            tell(News::Loading(String::new()));
        }
        let (asks, resume, quit, respawn, opens, say) = seam::answer(|a| {
            (
                std::mem::take(&mut a.asks),
                std::mem::take(&mut a.resume),
                std::mem::take(&mut a.quit),
                std::mem::take(&mut a.respawn),
                std::mem::take(&mut a.opens),
                std::mem::take(&mut a.say),
            )
        });
        let menu = self.kestrel_menu();
        let mut done = Ok(());
        if resume && matches!(menu, Menu::Paused | Menu::Quick) {
            self.set_screen(Screen::Playing);
            self.capture(true);
        }
        if respawn && menu == Menu::Dead {
            done = self.respawn_player();
        }
        if quit {
            // Out of the world, or out of the game from the first screen.
            self.kestrel_strikes();
            done = if self.title.is_some() {
                self.title_action(event_loop, title::Action::Quit)
            } else {
                self.close_world()
            };
        }
        if opens && self.screen == Screen::Playing && self.title.is_none() {
            self.kestrel_quick();
        }
        if !say.is_empty() && self.title.is_none() {
            self.kestrel_say(&say);
        }
        for ask in asks {
            if done.is_ok() {
                done = self.kestrel_ask(event_loop, ask);
            }
        }
        if let Some(ask) = self.kestrel_arrives()
            && done.is_ok()
        {
            done = self.kestrel_ask_now(event_loop, ask);
        }
        if let Err(problem) = done {
            log::warn!("Sparrow's menu asked for something that failed. {problem:#}");
            tell(News::Say(
                "That didn't work. The game's log says why.".into(),
            ));
        }
    }
    fn kestrel_say(&mut self, text: &str) {
        match text.strip_prefix('/') {
            Some(command) => {
                self.run_command(command);
            }
            None => self.handle_chat_input(text),
        }
    }

    pub(super) fn kestrel_ask(&mut self, event_loop: &dyn EventLoopCtl, ask: Ask) -> super::Result<()> {
        match self.kestrel_goes(ask) {
            Some(ask) => self.kestrel_ask_now(event_loop, ask),
            None => Ok(()),
        }
    }
    fn kestrel_ask_now(&mut self, event_loop: &dyn EventLoopCtl, ask: Ask) -> super::Result<()> {
        use horizon_client::clipboard::Clipboard;
        match ask {
            Ask::News => self.kestrel_news(),
            Ask::Option(key, value) => {
                if key == "fullscreen" {
                    if self.settings.file.bool("fullscreen") != (value == "true") {
                        self.toggle_fullscreen();
                    }
                } else if ["sky", "fog", "weather", "animatedTextures"].contains(&key.as_str()) {
                    self.set_graphics_option(&key, &value)?;
                } else if key == "threeDSkinLayers" {
                    self.settings.extras.three_d_skin_layers = value == "true";
                    self.handle_option_events(vec![horizon_client::options_ui::Event::Changed])?;
                } else {
                    self.apply_client_option(&key, &value)?;
                }
                self.kestrel_options();
                if key == "soundDevice" {
                    kestrel_speakers();
                }
            }
            Ask::Copy(text) => self.clipboard.set(&text),
            Ask::Picture(size, pixels) => {
                let done = self.clipboard.set_picture(size, pixels);
                if let Err(problem) = &done {
                    log::error!("Sparrow: could not copy a picture. {problem}");
                }
                tell(News::Say(
                    match done {
                        Ok(()) => "Copied the picture.",
                        Err(_) => "The picture couldn't be copied.",
                    }
                    .into(),
                ));
            }
            Ask::Packs(packs) => {
                use horizon_protocol::servers::{ServerList, lock};
                let file = horizon_client::multiplayer::servers_file(&kestrel_saves());
                let address = state(|s| s.server[1].clone());
                {
                    let _guard = lock();
                    let mut list = ServerList::load_for_update(&file)?;
                    for one in list.shown.iter_mut().chain(&mut list.hidden) {
                        if one.ip == address {
                            one.accept_textures = packs;
                        }
                    }
                    list.save()?;
                }
                self.kestrel_servers();
                self.kestrel_here();
            }
            Ask::Paste => {
                let text = self.clipboard.get();
                seam::with(|k| k.input(Input::Text(text)));
            }
            Ask::Play(folder) => {
                let name = { kestrel_worlds().into_iter() }.find(|w| w.folder == folder);
                let name = name.map_or_else(|| folder.clone(), |w| w.name);
                state(|s| (s.loading, s.opening) = (true, (name, false)));
                match &mut self.title {
                    Some(title) => {
                        let action = title.kestrel_play(&folder);
                        self.title_action(event_loop, action)?;
                    }
                    None => self.open_existing_world(&folder)?,
                }
            }
            Ask::Create(new) => {
                let mut blocks = new.flat.iter().flat_map(|f| &f.layers);
                if let Some((_, block)) =
                    blocks.find(|(_, b)| self.pack.assets.registry.default_state(b).is_none())
                {
                    let name = block.trim_start_matches("minecraft:");
                    tell(News::Say(format!("This game has no block called {name}.")));
                    tell(News::Loading(String::new()));
                    return Ok(());
                }
                let mut rules = title::WorldOptions::default().rules;
                for (name, value) in &new.rules {
                    if !rules.set_string(name, value) {
                        log::warn!("Sparrow: the game rule {name} can't be {value}.");
                    }
                }
                state(|s| (s.loading, s.opening) = (true, (new.name.clone(), true)));
                let options = title::WorldOptions {
                    hardcore: new.hardcore,
                    difficulty: new.difficulty,
                    commands: Some(new.cheats),
                    world_type: match new.kind.as_str() {
                        "flat" => horizon_client::save::WorldPreset::Flat,
                        "large_biomes" => horizon_client::save::WorldPreset::LargeBiomes,
                        "amplified" => horizon_client::save::WorldPreset::Amplified,
                        _ => horizon_client::save::WorldPreset::Normal,
                    },
                    structures: new.structures,
                    bonus_chest: new.chest,
                    rules,
                    flat_settings: new.flat.as_ref().map(|f| title::FlatSettings {
                        biome: f.biome.clone(),
                        features: f.grown,
                        lakes: f.lakes,
                        layers: { f.layers.iter() }
                            .map(|(height, block)| title::FlatLayer {
                                block: block.clone(),
                                height: *height,
                            })
                            .collect(),
                        structure_overrides: Some(f.places.clone()),
                    }),
                    ..Default::default()
                };
                self.open_world(
                    &new.folder,
                    Some(&new.name),
                    new.seed,
                    new.creative,
                    Some(&options),
                )?;
            }
            Ask::Join { name, address } => {
                state(|s| (s.server, s.loading) = ([name.clone(), address.clone()], true));
                let join = title::Action::Connect {
                    address,
                    lan: false,
                    realm: false,
                    server_name: Some(name),
                };
                self.title_action(event_loop, join)?;
            }
            Ask::Servers(all) => {
                use horizon_protocol::servers::{ServerEntry, ServerList, load, lock};
                let file = horizon_client::multiplayer::servers_file(&kestrel_saves());
                let before = load(&file);
                let all: Vec<_> = all
                    .into_iter()
                    .map(|seam::Server { name, address: ip, packs, .. }| {
                        // Icons and accepted rules stay with their server.
                        let known = before.iter().find(|s| s.ip == ip).cloned();
                        let mut one = known.unwrap_or_else(|| ServerEntry::new(&name, &ip));
                        (one.name, one.ip, one.accept_textures) = (name, ip, packs);
                        one
                    })
                    .collect();
                {
                    let _guard = lock();
                    ServerList::load_for_update(&file)?.save_shown(&all)?;
                }
                self.kestrel_servers();
            }
            Ask::Check => self.kestrel_check(),
            Ask::Screen(name) => match name {
                "stats" => self.open_stats(),
                "progress" => self.kestrel_progress_check(),
                "world" => self.open_world_options(),
                _ => {
                    let from_title = self.title.is_some();
                    self.open_options(from_title);
                }
            },
            Ask::Profile(ask) => {
                let file = Self::options_path();
                self.settings.save(&file);
                let before = self.settings.file.serialize();
                if seam::with(|k| k.profile(&ask)) == Some(true) {
                    let now = std::fs::read_to_string(&file)?;
                    let before: std::collections::HashSet<_> = before.lines().collect();
                    for line in now.lines().filter(|l| !before.contains(l)) {
                        // Another version may have written options that this one doesn't know.
                        if let Some((key, value)) = line.split_once(':')
                            && let Err(problem) =
                                self.apply_client_option(key, value.trim_matches('"'))
                        {
                            log::info!("The profile's option {key} stays. {problem:#}");
                        }
                    }
                }
                self.kestrel_options();
            }
            Ask::View(ask) => self.kestrel_view_ask(event_loop, ask)?,
            Ask::Home(words) => self.kestrel_home(&words),
            Ask::Skin(skin, turns) => self.kestrel_wears(skin, turns),
            Ask::Become(me) => self.kestrel_becomes(&me),
            Ask::Level(name) => {
                self.kestrel_server(move |g| {
                    g.as_console(|g| g.run_command(&format!("difficulty {name}")));
                });
            }
            Ask::Rule(name, value) => {
                self.kestrel_server(move |g| {
                    if g.allow_commands() {
                        g.as_console(|g| g.run_command(&format!("gamerule {name} {value}")));
                    }
                });
            }
            Ask::Open => {
                use horizon_gameplay::commands::publish::PublishHost;
                self.kestrel_server(|g| {
                    if g.lan_port().is_none() {
                        g.open_to_lan(horizon_client::lan::available_port(), false);
                    }
                });
            }
        }
        Ok(())
    }
}

/// The computer's sound devices. Asking for them takes a while.
static SPEAKERS: std::sync::Mutex<Option<Vec<String>>> = std::sync::Mutex::new(None);
fn kestrel_speakers() {
    std::thread::spawn(|| {
        let all = horizon_client::audio::output_devices();
        *SPEAKERS.lock().unwrap() = Some(all);
    });
}

pub(super) fn kestrel_run(s: &horizon_client::text::Span) -> Run {
    Run {
        text: super::kestrel_things::nameless(&s.text).unwrap_or_else(|| s.text.clone()),
        color: s.style.color.map(|c| c & 0xff_ffff),
        bold: s.style.is_bold(),
        struck: s.style.strikethrough == Some(true),
        under: s.style.underlined == Some(true),
        slanted: s.style.is_italic(),
    }
}
pub(super) fn kestrel_lines(text: &Text) -> Vec<Vec<Run>> {
    let mut lines = vec![Vec::new()];
    for run in text.spans.iter().map(kestrel_run) {
        for (i, part) in run.text.split('\n').enumerate() {
            if i > 0 {
                lines.push(Vec::new());
            }
            if let Some(line) = lines.last_mut() {
                line.push(Run {
                    text: part.into(),
                    ..run.clone()
                });
            }
        }
    }
    if text.plain().trim().is_empty() {
        lines.clear();
    }
    lines
}
/// Servers write names in their own way. It is the last name of someone here before the
/// message begins, as in `Book.java`.
fn kestrel_writer<'a>(said: &str, names: impl Iterator<Item = &'a str> + Clone) -> Option<&'a str> {
    let end = said
        .find([':', '\u{bb}', '>'])
        .filter(|at| (1..80).contains(at))?;
    let words = said[..end].split(|c: char| !c.is_ascii_alphanumeric() && c != '_');
    let mut words = words.filter(|w| !w.is_empty()).rev();
    words.find_map(|w| names.clone().find(|n| n.eq_ignore_ascii_case(w)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_writer_of_a_message_is_someone_here() {
        let names = ["Robin_1", "Wren"];
        let by = |said: &str| kestrel_writer(said, names.into_iter());
        assert_eq!(by("<wren> hello"), Some("Wren"));
        assert_eq!(by("[MVP+] Robin_1: hi Wren"), Some("Robin_1"));
        assert_eq!(by("Party \u{bb} Wren joined"), None);
        assert_eq!(by("Wren joined the game"), None);
        assert_eq!(by(": Wren"), None);
    }
}

fn kestrel_saves() -> PathBuf {
    std::env::current_dir().unwrap_or_default().join("saves")
}
/// The newest first.
pub(super) fn kestrel_worlds() -> Vec<World> {
    let world = |w: title::WorldEntry| World {
        folder: w.folder,
        name: w.name,
        mode: w.game_mode,
        hardcore: w.hardcore,
        cheats: w.commands,
        played: w
            .modified
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_millis() as i64),
        version: w.version,
        broken: w.corrupted || w.incompatible.is_some(),
    };
    title::list_worlds(&kestrel_saves())
        .into_iter()
        .map(world)
        .collect()
}
fn answered(json: &serde_json::Value, ping: u128) -> Answered {
    let said = horizon_client::component::to_text(&json["description"], &mut |s| Text::literal(s))
        .resolve_legacy();
    let mut lines = vec![Words::default()];
    for span in &said.spans {
        for (i, part) in span.text.split('\n').enumerate() {
            if i > 0 {
                lines.push(Words::default());
            }
            if let Some(line) = lines.last_mut() {
                line.runs.push(Run {
                    text: part.into(),
                    color: span.style.color.map(|c| c & 0xff_ffff),
                    bold: span.style.is_bold(),
                    ..Run::default()
                });
            }
        }
    }
    lines.truncate(2);
    let count = |key: &str| json["players"][key].as_i64();
    let icon = json["favicon"].as_str().filter(|i| i.len() < 1 << 18);
    let icon = icon.and_then(|i| i.strip_prefix("data:image/png;base64,"));
    let icon = icon.map(|i| i.split_whitespace().collect::<String>());
    Answered {
        icon: icon.and_then(|i| horizon_client::skins::base64_decode(&i)),
        lines,
        players: count("online").zip(count("max")).map(|(a, b)| [a, b]),
        ping: ping as i32,
    }
}
