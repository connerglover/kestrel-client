//! Plays with a controller, as `Pad.java` does it for 1.8.9. Kestrel reads the controllers and says
//! what the player set. In a world its buttons press the game's own keys, so a server sees nothing
//! that a keyboard can't do. In menus the left stick moves the pointer and the cross moves between
//! the controls.
use super::{Game, Result, event_loop::EventLoopCtl};
use horizon_client::{
    gamepad::{self, Button, PadState, Rumble},
    gameplay_guide::{Active, Facts, Target, Verb},
    held::Source,
};
use kestrel_seam::{
    self as seam, Pushed, Sticks,
    shared::{SNAP, THUNDER},
};
use std::{
    cell::{Cell, RefCell},
    time::Instant,
};
use winit::{
    dpi::PhysicalPosition,
    event::{DeviceId, ElementState, MouseButton, MouseScrollDelta, TouchPhase, WindowEvent},
    keyboard::KeyCode,
};

/// Bits of the buttons, as in pad.rs.
const A: u32 = 1;
const B: u32 = 2;
const X: u32 = 4;
const Y: u32 = 8;
const CROSS: u32 = 0b1111 << 4;
const START: u32 = 1 << 8;
const LB: u32 = 1 << 10;
const RB: u32 = 1 << 11;
const RT: u32 = 1 << 13;
/// The buttons that a test can press, in that order.
const ALL: [Button; 16] = [
    Button::South,
    Button::East,
    Button::West,
    Button::North,
    Button::DPadUp,
    Button::DPadDown,
    Button::DPadLeft,
    Button::DPadRight,
    Button::Start,
    Button::Select,
    Button::LeftBumper,
    Button::RightBumper,
    Button::LeftTrigger,
    Button::RightTrigger,
    Button::LeftStick,
    Button::RightStick,
];
/// The game's keys for what buttons do. Sneaking, the quick menu and pausing are done by hand.
const DOES: [&str; 20] = [
    "key.jump",
    "",
    "key.attack",
    "key.use",
    "key.inventory",
    "key.drop",
    gamepad::HOTBAR_NEXT,
    gamepad::HOTBAR_PREVIOUS,
    "key.sprint",
    "key.playerlist",
    "key.chat",
    "key.togglePerspective",
    "key.pickItem",
    "",
    "",
    "",
    "key.forward",
    "key.left",
    "key.back",
    "key.right",
];
const SNEAK: usize = 1;
const QUICK: usize = 13;
const PAUSE: usize = 14;
/// How long the cross is held before it goes on by itself, and how fast then, in seconds.
const WAIT: f64 = 0.4;
const AGAIN: f64 = 0.09;

/// What can be felt, in the order that pad.rs has.
#[derive(Clone, Copy)]
enum Felt {
    Hurt,
    Dig,
    Broken,
    Boom,
    Thunder,
    Draw,
    Shot,
    Snap,
    Moved,
}

#[derive(Default)]
struct Pad {
    /// What was held in the last frame, or nothing if that doesn't count.
    before: Option<[u32; 2]>,
    /// The keys of the game that a button was given, by their names.
    names: Vec<String>,
    /// The player last used the controller, and not the keyboard or mouse.
    using: bool,
    /// The stick moves the pointer.
    moving: bool,
    /// What the controller holds down in the game.
    held: u32,
    screen: (u8, u64),
    /// Where the pointer was put, to notice when the mouse moves it.
    at: [f32; 2],
    wheel: f64,
    again: f64,
    /// The cross was used last, so A presses what it is on.
    crossed: bool,
    last: Option<Instant>,
    tick: u64,
    /// How long the bow has been drawn, in ticks.
    draws: u32,
    hints: Vec<(i32, String)>,
    /// `horizon-ctl pad` is the controller from now on.
    pretends: bool,
}
thread_local! {
    static PAD: RefCell<Pad> = RefCell::default();
    static FELT: Cell<[f32; 9]> = const { Cell::new([0.; 9]) };
}

fn feel(what: Felt, strong: f64) {
    let mut all = FELT.get();
    all[what as usize] = all[what as usize].max(strong.clamp(0., 1.) as f32);
    FELT.set(all);
}
/// Something that Horizon lets controllers feel.
pub(super) fn rumbles(rumble: Rumble) {
    match rumble {
        Rumble::Hurt(_) => feel(Felt::Hurt, 1.),
        Rumble::BlockBroken => feel(Felt::Broken, 1.),
        Rumble::Explosion { distance, .. } => feel(Felt::Boom, 1. - distance / 40.),
        Rumble::Totem => feel(Felt::Boom, 1.),
        _ => {}
    }
}
/// The player used the keyboard or the mouse.
pub(super) fn yields() {
    PAD.with_borrow_mut(|p| p.using = false);
}
/// The window says that the pointer moved, but only since the controller put it there.
pub(super) fn echoes(event: &WindowEvent) -> bool {
    let WindowEvent::CursorMoved { position, .. } = event else {
        return false;
    };
    PAD.with_borrow(|p| p.using && near([position.x as f32, position.y as f32], p.at))
}
fn near(a: [f32; 2], b: [f32; 2]) -> bool {
    (a[0] - b[0]).abs() + (a[1] - b[1]).abs() < 3.
}
fn middle([x, y, w, h]: [f32; 4]) -> [f32; 2] {
    [x + w / 2., y + h / 2.]
}
/// The next slot from here in one direction.
fn next(slots: &[[f32; 4]], [x, y]: [f32; 2], [right, down]: [f32; 2]) -> Option<[f32; 2]> {
    let far = |at: &[f32; 2]| {
        let (across, below) = (at[0] - x, at[1] - y);
        let ahead = across * right + below * down;
        let aside = if right != 0. { below } else { across };
        (ahead > 4.).then_some(ahead + 3. * aside.abs())
    };
    let all = slots.iter().map(|s| middle(*s));
    let all = all.filter_map(|at| Some((far(&at)?, at)));
    all.min_by(|a, b| a.0.total_cmp(&b.0)).map(|one| one.1)
}
/// The slot that is so close that the pointer goes there when it stops.
fn closest(slots: &[[f32; 4]], [x, y]: [f32; 2]) -> Option<[f32; 2]> {
    let all = slots.iter().map(|s| {
        let at = middle(*s);
        ((at[0] - x).hypot(at[1] - y) / s[2].max(1.), at)
    });
    let best = all.min_by(|a, b| a.0.total_cmp(&b.0))?;
    (best.0 < 1.).then_some(best.1)
}
fn verb(verb: Verb) -> &'static str {
    match verb {
        Verb::Use => "Use",
        Verb::Open => "Open",
        Verb::Ride => "Ride",
        Verb::Trade => "Trade",
        Verb::Feed => "Feed",
        Verb::Place => "Place",
        Verb::Eat => "Eat",
        Verb::Drink => "Drink",
        Verb::Shoot => "Draw",
        Verb::Load => "Load",
        Verb::Throw => "Throw",
        Verb::Raise => "Block hits",
        Verb::Equip => "Put on",
        Verb::Fish => "Cast",
        Verb::Zoom => "Look through",
        Verb::Boost => "Boost",
    }
}
/// What the buttons do in the world right now. The numbers are those of pads.rs.
fn world(f: &Facts) -> Vec<(i32, &'static str)> {
    let mut all = Vec::new();
    let (hits, takes) = match f.target {
        Target::Entity { attackable, takes } => (attackable.then_some("Attack"), takes),
        Target::Block { breakable, takes } => (breakable.then_some("Break"), takes),
        Target::None => (None, None),
    };
    if !f.spectator {
        all.extend(hits.map(|text| (2, text)));
    }
    let does = match f.using {
        Some(Active::Shoot) => Some("Shoot"),
        Some(Active::Throw) => Some("Throw"),
        Some(Active::Stop) => None,
        None => takes.or(f.item_use).map(verb),
    };
    all.extend(does.map(|text| (3, text)));
    if !f.spectator {
        all.extend([(7, "Previous item"), (6, "Next item"), (4, "Inventory")]);
        if f.main_hand_item {
            all.push((5, "Drop item"));
        }
    }
    let up = match () {
        () if f.flying => "Up",
        () if f.in_water => "Swim up",
        () if f.can_glide => "Glide",
        () => "Jump",
    };
    let down = match () {
        () if f.riding => "Get off",
        () if f.flying => "Down",
        () => "Sneak",
    };
    all.extend([(0, up), (1, down)]);
    all
}

impl Game<'_> {
    /// Once per loop iteration. `state` is the controller of `horizon-ctl pad`.
    pub(super) fn kestrel_sticks(&mut self, event_loop: &dyn EventLoopCtl, state: &PadState) {
        let mut pad = PAD.with_borrow_mut(std::mem::take);
        pad.pretends |= *state != PadState::default();
        let pretend = pad.pretends.then(|| {
            let bit = |(i, b): (usize, &Button)| u32::from(state.held(*b)) << i;
            (ALL.iter().enumerate().map(bit).sum(), [state.left, state.right])
        });
        self.pad_sense(&mut pad);
        let menu = self.pad_in_menu();
        let felt = FELT.take().into_iter().zip(0..).filter(|f| f.0 > 0.);
        let sticks = Sticks {
            aiming: !menu && pad.draws > 0,
            menu,
            using: pad.using,
            crossed: pad.crossed,
            felt: felt.map(|(strong, i)| (i, strong)).collect(),
            hints: match () {
                () if !pad.using => Vec::new(),
                () if menu => self.pad_box(),
                () => pad.hints.clone(),
            },
            pretend,
        };
        let now = seam::with(|k| k.sticks(&sticks)).flatten();
        let passed = pad.last.replace(Instant::now());
        let passed = passed.map_or(0., |t| t.elapsed().as_secs_f64().min(0.1));
        let done = match now.filter(|_| self.pad_has_window() || pad.pretends) {
            Some(now) => self.pad_acts(event_loop, &mut pad, now, menu, passed),
            None => {
                pad.before = None;
                self.pad_lets(&mut pad, 0)
            }
        };
        if let Err(problem) = done {
            log::warn!("Kestrel's controller had a problem. {problem}");
        }
        PAD.set(pad);
    }
    /// Twenty times a second, what happens to the player and in their hand.
    fn pad_sense(&mut self, pad: &mut Pad) {
        if self.player.is_none() || self.ticks == pad.tick {
            return;
        }
        pad.tick = self.ticks;
        for (sound, what) in [(&THUNDER, Felt::Thunder), (&SNAP, Felt::Snap)] {
            if sound.get() == 1 {
                sound.set(0);
                feel(what, 1.);
            }
        }
        if self.mining.is_some() && self.ticks.is_multiple_of(4) {
            feel(Felt::Dig, 1.);
        }
        if !pad.using {
            pad.draws = 0;
            return;
        }
        let facts = self.pad_guide_facts();
        if facts.using == Some(Active::Shoot) {
            pad.draws += 1;
            if pad.draws.is_multiple_of(2) {
                feel(Felt::Draw, f64::from(pad.draws) / 20.);
            }
        } else if std::mem::take(&mut pad.draws) > 0 {
            feel(Felt::Shot, 1.);
        }
        let hints = world(&facts).into_iter();
        pad.hints = hints.map(|(what, text)| (what, text.into())).collect();
    }
    fn pad_sorts(&self) -> bool {
        matches!(self.kestrel_viewed(), Some("chest" | "hopper" | "dispenser"))
            && self.kestrel_sorts()
    }
    /// What the buttons do with the slot at the pointer.
    fn pad_box(&self) -> Vec<(i32, String)> {
        let mut all = Vec::new();
        if super::kestrel_views::slots().is_empty() {
            return all;
        }
        let mut say = |what, text: &str| all.push((what, text.into()));
        let full = self.kestrel_over();
        match (self.carried.is_some(), full) {
            (true, Some(_)) => {
                say(100, "Put down");
                say(102, "Put one");
            }
            (false, Some(true)) => {
                say(100, "Take");
                say(102, "Half");
                say(103, "Move over");
                say(113, "Drop");
            }
            _ => {}
        }
        if self.pad_sorts() {
            say(110, "Sort");
            say(111, "Take all");
        }
        say(101, "Close");
        all
    }
    fn pad_acts(
        &mut self,
        event_loop: &dyn EventLoopCtl,
        pad: &mut Pad,
        now: Pushed,
        menu: bool,
        passed: f64,
    ) -> Result<()> {
        let sticks = now.pointer.iter().chain(&now.turn).any(|n| *n != 0.);
        if now.buttons != 0 || now.actions != 0 || sticks {
            pad.using = true;
            self.last_input = Instant::now();
        }
        let old = std::mem::replace(&mut pad.names, now.keys.clone());
        let Some([buttons, actions]) = pad.before.replace([now.buttons, now.actions]) else {
            // What was held when the window came back doesn't count as pressed.
            return Ok(());
        };
        let mut pressed = now.buttons & !buttons;
        let released = buttons & !now.buttons;
        let begun = now.actions & !actions;
        let screen = if menu {
            (self.kestrel_menu() as u8 + 1, self.key_screen())
        } else {
            (0, 0)
        };
        if screen != pad.screen {
            pad.screen = screen;
            pad.crossed = false;
            pad.at = self.kestrel_pointer();
            if menu {
                // The button that opened it doesn't press anything in it.
                pressed = 0;
            }
        }
        for name in old.iter().filter(|n| menu || !now.keys.contains(n)) {
            self.pad_action(name, false)?;
        }
        if menu {
            self.pad_lets(pad, 0)?;
            // Or it types on the keyboard on the screen instead.
            return match now.types {
                true => Ok(()),
                false => self.pad_points(event_loop, pad, &now, [pressed, released], passed),
            };
        }
        if self.player.is_none() {
            return Ok(());
        }
        if (now.buttons != 0 || sticks) && !self.captured && self.focused {
            self.capture(true);
        }
        let turn = [0, 1].map(|i| f64::from(now.turn[i]) * passed + f64::from(now.by[i]));
        if turn != [0.; 2] {
            self.look_turn(turn[0] / 0.15, -turn[1] / 0.15);
        }
        self.pad_lets(pad, now.actions)?;
        for name in now.keys.iter().filter(|n| !old.contains(n)) {
            self.pad_action(name, true)?;
        }
        if begun & 1 << QUICK != 0 {
            self.kestrel_quick();
        } else if begun & 1 << PAUSE != 0 {
            self.key_pressed(KeyCode::Escape, KeyCode::Escape)?;
        }
        Ok(())
    }
    /// Hold what these actions stand for, and let go of what only the controller held.
    fn pad_lets(&mut self, pad: &mut Pad, actions: u32) -> Result<()> {
        let before = std::mem::replace(&mut pad.held, actions);
        for (i, name) in DOES.iter().enumerate() {
            let down = actions & 1 << i != 0;
            if down == (before & 1 << i != 0) {
                continue;
            }
            if i == SNEAK {
                let key = KeyCode::ShiftLeft;
                self.mapped_key(key, down, false, key, Source::Pad)?;
            } else if !name.is_empty() {
                self.pad_action(name, down)?;
            }
        }
        Ok(())
    }

    // ---------- In menus ----------

    fn pad_points(
        &mut self,
        event_loop: &dyn EventLoopCtl,
        pad: &mut Pad,
        now: &Pushed,
        [pressed, released]: [u32; 2],
        passed: f64,
    ) -> Result<()> {
        let slots = super::kestrel_views::slots();
        let pointer = self.kestrel_pointer();
        if pointer != pad.at {
            pad.crossed &= near(pointer, pad.at);
            pad.at = pointer;
        }
        if now.pointer != [0.; 2] {
            let high = self.renderer.as_ref().map_or(720, |r| r.config.height);
            let step = (passed * f64::from(high) * 1.3) as f32;
            pad.crossed = false;
            pad.moving = true;
            let to = [
                pad.at[0] + now.pointer[0] * step,
                pad.at[1] - now.pointer[1] * step,
            ];
            self.pad_moves(event_loop, pad, to);
        } else if std::mem::take(&mut pad.moving)
            && now.snaps
            && let Some(to) = closest(&slots, pad.at)
        {
            self.pad_moves(event_loop, pad, to);
        }
        pad.wheel += f64::from(now.turn[1]) * passed / 12.;
        if pad.wheel.abs() >= 1. {
            let notches = pad.wheel.trunc();
            pad.wheel -= notches;
            self.pad_sends(
                event_loop,
                WindowEvent::MouseWheel {
                    device_id: DeviceId::dummy(),
                    delta: MouseScrollDelta::LineDelta(0., notches as f32),
                    phase: TouchPhase::Moved,
                },
            );
        }
        self.pad_crosses(event_loop, pad, now.buttons, pressed, passed, &slots)?;
        if !slots.is_empty() {
            if pressed & (LB | RB) != 0 && self.pad_sorts() {
                match pressed & LB != 0 {
                    true => self.kestrel_sort(),
                    false => self.kestrel_take_all(),
                }
            } else if pressed & RT != 0 && self.carried.is_none() {
                self.pad_action("key.drop", true)?;
                self.pad_action("key.drop", false)?;
            }
        }
        if pressed & A != 0 && pad.crossed && slots.is_empty() {
            self.pad_types(KeyCode::Enter, false)?;
        } else if pressed & Y != 0 {
            // It moves a whole stack to the other side, like Shift and a click.
            self.pad_with_modifier(KeyCode::ShiftLeft, |g| {
                g.pad_clicks(event_loop, MouseButton::Left, true);
                g.pad_clicks(event_loop, MouseButton::Left, false);
            });
        } else if pressed & (A | X) != 0 {
            let right = pressed & X != 0;
            self.pad_clicks(event_loop, [MouseButton::Left, MouseButton::Right][usize::from(right)], true);
        }
        if released & A != 0 {
            self.pad_clicks(event_loop, MouseButton::Left, false);
        }
        if released & X != 0 {
            self.pad_clicks(event_loop, MouseButton::Right, false);
        }
        if pressed & (B | START) != 0 {
            self.pad_types(KeyCode::Escape, false)?;
        }
        Ok(())
    }
    fn pad_crosses(
        &mut self,
        event_loop: &dyn EventLoopCtl,
        pad: &mut Pad,
        down: u32,
        pressed: u32,
        passed: f64,
        slots: &[[f32; 4]],
    ) -> Result<()> {
        if down & CROSS == 0 {
            return Ok(());
        }
        pad.again -= passed;
        let fresh = pressed & CROSS != 0;
        if !fresh && pad.again > 0. {
            return Ok(());
        }
        pad.again = if fresh { WAIT } else { AGAIN };
        let ways = [
            (KeyCode::ArrowUp, [0., -1.]),
            (KeyCode::ArrowDown, [0., 1.]),
            (KeyCode::ArrowLeft, [-1., 0.]),
            (KeyCode::ArrowRight, [1., 0.]),
        ];
        for (i, (key, way)) in ways.into_iter().enumerate() {
            if down & 1 << (4 + i) == 0 {
                continue;
            }
            pad.crossed = true;
            feel(Felt::Moved, 1.);
            if slots.is_empty() {
                self.pad_types(key, !fresh)?;
            } else if let Some(to) = next(slots, pad.at, way) {
                self.pad_moves(event_loop, pad, to);
            }
        }
        Ok(())
    }
    /// A key in the open menu, or in the game's own screen.
    fn pad_types(&mut self, key: KeyCode, repeat: bool) -> Result<()> {
        if self.kestrel_press(key, repeat, None) {
            return Ok(());
        }
        self.key_pressed(key, key)
    }
    fn pad_moves(&mut self, event_loop: &dyn EventLoopCtl, pad: &mut Pad, to: [f32; 2]) {
        let size = self.renderer.as_ref().map_or([1, 1], |r| [r.config.width, r.config.height]);
        let to = [0, 1].map(|i| to[i].clamp(0., size[i] as f32 - 1.).round());
        pad.at = to;
        let position = PhysicalPosition::new(f64::from(to[0]), f64::from(to[1]));
        if self.focused
            && !self.options.offscreen
            && let Some(window) = &self.window
        {
            let _ = window.set_cursor_position(position);
        }
        self.pad_sends(
            event_loop,
            WindowEvent::CursorMoved {
                device_id: DeviceId::dummy(),
                position,
            },
        );
    }
    fn pad_clicks(&mut self, event_loop: &dyn EventLoopCtl, button: MouseButton, down: bool) {
        let state = if down {
            ElementState::Pressed
        } else {
            ElementState::Released
        };
        self.pad_sends(
            event_loop,
            WindowEvent::MouseInput {
                device_id: DeviceId::dummy(),
                state,
                button,
            },
        );
    }
    fn pad_sends(&mut self, event_loop: &dyn EventLoopCtl, event: WindowEvent) {
        if let Some(id) = self.window.as_ref().map(|w| w.id()) {
            self.pad_synthetic_event(event_loop, id, event);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_cross_goes_from_slot_to_slot() {
        let slots = [[0., 0., 10., 10.], [20., 0., 10., 10.], [22., 30., 10., 10.]];
        assert_eq!(next(&slots, [5., 5.], [1., 0.]), Some([25., 5.]));
        assert_eq!(next(&slots, [25., 5.], [0., 1.]), Some([27., 35.]));
        assert_eq!(next(&slots, [5., 5.], [-1., 0.]), None);
        assert_eq!(closest(&slots, [28., 8.]), Some([25., 5.]));
        assert_eq!(closest(&slots, [60., 5.]), None);
    }
}
