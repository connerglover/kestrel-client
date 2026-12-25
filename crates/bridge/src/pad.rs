//! Controllers. A thread listens to them, and the game asks with every frame what is held.
use gilrs::{Axis, Button, Gamepad, Gilrs};
use kestrel_overlay::Options;
use std::{
    sync::{
        Arc, Mutex, Weak,
        atomic::{AtomicBool, Ordering::Relaxed},
    },
    thread,
    time::Duration,
};

/// Every button with its setting. Pad.java knows the numbers of the first four and of
/// the directions.
const BUTTONS: [(Button, &str); 16] = [
    (Button::South, "pad_a"),
    (Button::East, "pad_b"),
    (Button::West, "pad_x"),
    (Button::North, "pad_y"),
    (Button::DPadUp, "pad_up"),
    (Button::DPadDown, "pad_down"),
    (Button::DPadLeft, "pad_left"),
    (Button::DPadRight, "pad_right"),
    (Button::Start, "pad_start"),
    (Button::Select, "pad_back"),
    (Button::LeftTrigger, "pad_lb"),
    (Button::RightTrigger, "pad_rb"),
    (Button::LeftTrigger2, "pad_lt"),
    (Button::RightTrigger2, "pad_rt"),
    (Button::LeftThumb, "pad_ls"),
    (Button::RightThumb, "pad_rs"),
];
/// What a button can do, in the order that Pad.java has.
const ACTIONS: [&str; 15] = [
    "Jump",
    "Sneak",
    "Attack",
    "Use",
    "Inventory",
    "Drop item",
    "Next item",
    "Previous item",
    "Sprint",
    "Player list",
    "Chat",
    "Change view",
    "Pick block",
    "Quick menu",
    "Pause",
];
/// Forward, left, back and right come after them.
const MOVES: u32 = 16;
/// Degrees each second with the stick all the way to the side.
const TURN: f32 = 240.;

#[derive(Clone, Copy, Default)]
struct Held {
    here: bool,
    buttons: u32,
    left: [f32; 2],
    right: [f32; 2],
}
impl Held {
    fn of(pad: &Gamepad) -> Self {
        let down = |(i, b): (usize, &(Button, &str))| u32::from(pad.is_pressed(b.0)) << i;
        let stick = |x, y| [pad.value(x), pad.value(y)];
        Self {
            here: true,
            buttons: BUTTONS.iter().enumerate().map(down).sum(),
            left: stick(Axis::LeftStickX, Axis::LeftStickY),
            right: stick(Axis::RightStickX, Axis::RightStickY),
        }
    }
}

/// How far a stick is from its middle, from nothing to 1, without its loose part.
fn past(at: [f32; 2], loose: f32) -> [f32; 2] {
    let far = at[0].hypot(at[1]);
    if far <= loose || far == 0. {
        return [0.; 2];
    }
    let k = ((far - loose) / (1. - loose)).min(1.) / far;
    at.map(|n| n * k)
}
/// Slow near the middle, so that small turns are exact.
fn eased(at: [f32; 2]) -> [f32; 2] {
    at.map(|n| n * at[0].hypot(at[1]))
}

/// What the game does with it.
#[derive(Debug, Default, PartialEq)]
pub struct Does {
    pub buttons: u32,
    pub actions: u32,
    pub pointer: [f32; 2],
    /// Degrees each second, right and up.
    pub turn: [f32; 2],
}

#[derive(Default)]
pub struct Pad {
    held: Option<Arc<Mutex<Held>>>,
    set: Set,
    seen: Option<u64>,
}
#[derive(Default)]
struct Set {
    on: bool,
    loose: f32,
    turn: [f32; 2],
    does: [Option<usize>; 16],
}
impl Set {
    fn read(options: &Options) -> Self {
        let speed = options.num("pad_look") / 100. * TURN;
        let high = speed * 0.7 * if options.on("pad_invert") { -1. } else { 1. };
        let action = |b: &(Button, &str)| ACTIONS.iter().position(|a| *a == options.text(b.1));
        Self {
            on: options.on("pad"),
            loose: options.num("pad_loose") / 100.,
            turn: [speed, high],
            does: BUTTONS.each_ref().map(action),
        }
    }
    fn does(&self, held: Held) -> Does {
        let pressed = (0..16).filter(|i| held.buttons & 1 << i != 0);
        let mut actions = { pressed.filter_map(|i| self.does[i]) }.fold(0, |all, a| all | 1 << a);
        let [x, y] = past(held.left, self.loose);
        // The game walks in eight directions, as it does with a keyboard.
        let moves = [y > 0.38, x < -0.38, y < -0.38, x > 0.38];
        for (i, on) in (0..).zip(moves) {
            actions |= u32::from(on) << (MOVES + i);
        }
        let [across, up] = eased(past(held.right, self.loose));
        Does {
            buttons: held.buttons,
            actions,
            pointer: eased([x, y]),
            turn: [across * self.turn[0], up * self.turn[1]],
        }
    }
}
impl Pad {
    /// Nothing while no controller is connected.
    pub fn read(&mut self, options: &Options) -> Option<Does> {
        if self.seen != Some(options.revision) {
            self.seen = Some(options.revision);
            self.set = Set::read(options);
            if !self.set.on {
                self.held = None;
            }
        }
        if !self.set.on {
            return None;
        }
        let held = self.held.get_or_insert_with(|| {
            let held = Arc::new(Mutex::new(Held::default()));
            let to = Arc::downgrade(&held);
            let _ = thread::Builder::new()
                .name("kestrel-pad".into())
                .spawn(move || listen(&to));
            held
        });
        let held = *held.lock().ok()?;
        held.here.then(|| self.set.does(held))
    }
}

/// Until nobody wants to know anymore.
fn listen(to: &Weak<Mutex<Held>>) {
    static SAID: AtomicBool = AtomicBool::new(false);
    let mut all = match Gilrs::new() {
        Ok(all) => all,
        Err(e) => {
            if !SAID.swap(true, Relaxed) {
                println!("[Kestrel] Controllers can't be used. {e}");
            }
            return;
        }
    };
    let mut last = None;
    loop {
        let event = all.next_event_blocking(Some(Duration::from_millis(500)));
        let Some(to) = to.upgrade() else { return };
        // The one that was touched last.
        if let Some(event) = event {
            last = Some(event.id);
        }
        while let Some(event) = all.next_event() {
            last = Some(event.id);
        }
        let pad = last.and_then(|id| all.connected_gamepad(id));
        if let Ok(mut held) = to.lock() {
            *held = pad.map_or(Held::default(), |p| Held::of(&p));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sticks_and_buttons_become_what_the_player_set() {
        let dir = tempfile::tempdir().unwrap();
        let options = Options::open(&dir.path().join("o.json"), 70.).unwrap().0;
        let set = Set::read(&options);
        assert!(set.on);
        // Every button of a new player does something, and no two do the same.
        let mut does: Vec<_> = set.does.iter().flatten().collect();
        assert!(does.len() >= 15, "{does:?}");
        does.sort();
        does.dedup();
        assert_eq!(does.len(), set.does.iter().flatten().count());

        let mut held = Held {
            here: true,
            ..Held::default()
        };
        held.left = [0.1, -0.1];
        held.right = [0.05, 0.1];
        assert_eq!(set.does(held), Does::default());
        held.buttons = 1;
        held.left = [0.7, 0.7];
        held.right = [1., 0.];
        let now = set.does(held);
        assert_eq!(now.actions, 1 | 1 << MOVES | 1 << (MOVES + 3));
        assert!((now.turn[0] - TURN).abs() < 0.1 && now.turn[1] == 0.);
        held.right = [0.5, 0.];
        assert!(set.does(held).turn[0] < TURN / 3.);
    }
}
