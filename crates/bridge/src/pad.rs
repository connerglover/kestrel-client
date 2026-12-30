//! Controllers. A thread listens to them, and the game asks with every frame what is held.
use held::{About, Held, Shared};
use kestrel_overlay::{
    Options,
    pads::{ACTIONS, BUTTONS, Device, WHEEL},
};
use std::{
    sync::{Arc, Mutex},
    time::Instant,
};

#[cfg(feature = "pads")]
mod device;
mod held;

/// Forward, left, back and right come after them.
const MOVES: u32 = 16;
/// The place of "Radial menu" among the actions.
const RADIAL: usize = 15;
/// How long a part of it counts as pressed, in seconds.
const CLICK: f32 = 0.12;
/// Below this the battery is worth a word, in percent.
const LOW: u8 = 15;
/// Degrees each second with the stick all the way to the side.
const TURN: f32 = 240.;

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
    /// Degrees all at once, from moving the controller and from flicks.
    pub by: [f32; 2],
    /// Keys of the game and of plugins, by their ids.
    pub keys: Vec<String>,
    /// The radial menu is open, and which part the stick points to.
    pub wheel: Option<Option<usize>>,
}

/// What the game says about its side.
#[derive(Default)]
pub struct Side {
    pub aiming: bool,
    /// A menu is open.
    pub menu: bool,
    /// The controller was used last, and not the mouse or the keyboard.
    pub using: bool,
    /// What happened that can be felt, by its place in `FELT`, with how strong it was.
    pub felt: Vec<(usize, f32)>,
}

/// Something that shakes the controller.
struct Feel {
    /// The setting with its strength.
    set: usize,
    seconds: f32,
    /// The slow and the fast motor at the start. Both fade.
    motors: [f32; 2],
}
const FEELS: [&str; 5] = [
    "pad_shake_hurt",
    "pad_shake_dig",
    "pad_shake_boom",
    "pad_shake_item",
    "pad_shake_menu",
];
/// In the order that Pad.java has.
const FELT: [Feel; 9] = {
    const fn feel(set: usize, seconds: f32, slow: f32, fast: f32) -> Feel {
        Feel {
            set,
            seconds,
            motors: [slow, fast],
        }
    }
    [
        feel(0, 0.4, 0.9, 0.5),   // Damage
        feel(1, 0.09, 0., 0.25),  // Hitting a block
        feel(1, 0.16, 0.35, 0.5), // It breaks
        feel(2, 0.8, 1., 0.6),    // An explosion
        feel(2, 1.6, 0.7, 0.1),   // Thunder
        feel(3, 0.1, 0., 0.2),    // Drawing a bow
        feel(3, 0.14, 0.1, 0.6),  // Letting go of it
        feel(3, 0.2, 0.5, 0.5),   // Something breaks in the hand
        feel(4, 0.05, 0., 0.3),   // Another control in a menu
    ]
};

/// Turning at once to where the stick points, and then along with it.
#[derive(Default)]
struct Flick {
    /// Where the stick points while it is out.
    at: Option<f32>,
    /// What is left of the turn.
    left: f32,
}
impl Flick {
    /// Degrees to the right.
    fn turn(&mut self, stick: [f32; 2], passed: f32) -> f32 {
        if stick[0].hypot(stick[1]) < 0.85 {
            self.at = None;
        } else {
            let now = stick[0].atan2(stick[1]).to_degrees();
            let by = now - self.at.unwrap_or(0.);
            self.left += (by + 180.).rem_euclid(360.) - 180.;
            self.at = Some(now);
        }
        // Most of it in a tenth of a second, so that the eye can follow.
        let step = self.left * (1. - (-passed * 25.).exp());
        self.left -= step;
        step
    }
}

#[derive(Default)]
pub struct Pad {
    shared: Option<Arc<Mutex<Shared>>>,
    set: Set,
    seen: Option<u64>,
    last: Option<Instant>,
    flick: Flick,
    shakes: Vec<(usize, f32, Instant)>,
    held: Held,
    about: Option<About>,
    wheel: Option<Option<usize>>,
    /// What was chosen in it, and since when.
    chosen: Option<(usize, Instant)>,
    warned: bool,
    /// The buttons and sticks of a test, instead of a real controller.
    pub pretend: Option<(u32, [[f32; 2]; 2])>,
}
#[derive(Default)]
struct Set {
    on: bool,
    /// The dead zone, or none to measure it.
    loose: Option<f32>,
    turn: [f32; 2],
    does: [Bound; 22],
    wheel: [Bound; 8],
    motion: Motion,
    /// How fast the view follows the controller, right and up.
    follow: [f32; 2],
    flick: bool,
    shakes: [f32; 5],
}
/// What a button does.
#[derive(Clone, Default)]
enum Bound {
    #[default]
    Nothing,
    Action(usize),
    Key(String),
}
impl Bound {
    fn read(options: &Options, id: &str) -> Self {
        let what = options.bound(id);
        match ACTIONS.iter().position(|a| *a == what) {
            Some(i) => Self::Action(i),
            None if what.contains('.') => Self::Key(what.into()),
            None => Self::Nothing,
        }
    }
    fn press(&self, does: &mut Does) {
        match self {
            Self::Nothing => {}
            Self::Action(i) => does.actions |= 1 << i,
            Self::Key(id) => does.keys.push(id.clone()),
        }
    }
}
#[derive(Clone, Copy, Default, PartialEq)]
enum Motion {
    #[default]
    Off,
    Always,
    Aiming,
}
impl Set {
    fn read(options: &Options) -> Self {
        let share = |id| options.num(id) / 100.;
        let speed = share("pad_look") * TURN;
        let up = if options.on("pad_invert") { -1. } else { 1. };
        Self {
            on: options.on("pad"),
            loose: (!options.on("pad_measure")).then(|| share("pad_loose")),
            turn: [speed, speed * share("pad_high") * up],
            does: BUTTONS.map(|id| Bound::read(options, id)),
            wheel: WHEEL.map(|id| Bound::read(options, id)),
            motion: match options.text("pad_motion") {
                "Always" => Motion::Always,
                "While aiming a bow" => Motion::Aiming,
                _ => Motion::Off,
            },
            follow: [share("pad_motion_speed"), share("pad_motion_speed") * up],
            flick: options.on("pad_flick"),
            shakes: FEELS.map(|id| share(id) * share("pad_shake")),
        }
    }
    fn does(&self, held: &Held) -> Does {
        let mut does = Does::default();
        for (i, bound) in self.does.iter().enumerate() {
            if held.buttons & 1 << i != 0 {
                bound.press(&mut does);
            }
        }
        let [x, y] = past(held.sticks[0], self.dead(held, 0));
        // The game walks in eight directions, as it does with a keyboard.
        let moves = [y > 0.38, x < -0.38, y < -0.38, x > 0.38];
        for (i, on) in (0..).zip(moves) {
            does.actions |= u32::from(on) << (MOVES + i);
        }
        let [across, up] = eased(past(held.sticks[1], self.dead(held, 1)));
        Does {
            buttons: held.buttons,
            pointer: eased([x, y]),
            turn: match self.flick {
                true => [0.; 2],
                false => [across * self.turn[0], up * self.turn[1]],
            },
            ..does
        }
    }
    /// How far a stick moves before it counts.
    fn dead(&self, held: &Held, stick: usize) -> f32 {
        // Sticks differ, and a loose one gets looser, so a little is added.
        let rest = || held.rest.map_or(0.18, |r| (r[stick] + 0.06).max(0.08));
        self.loose.unwrap_or_else(rest)
    }
}
impl Pad {
    /// Nothing while no controller is connected.
    pub fn read(&mut self, options: &Options, side: &Side) -> Option<Does> {
        if self.seen != Some(options.revision) {
            self.seen = Some(options.revision);
            self.set = Set::read(options);
        }
        if !self.set.on {
            return None;
        }
        let now = Instant::now();
        let motors = self.feel(now, &side.felt);
        let mut held = {
            let shared = self.shared.get_or_insert_with(held::shared);
            let mut shared = shared.lock().ok()?;
            shared.asked = Some(now);
            shared.motion = self.set.motion != Motion::Off;
            shared.shake = motors;
            if self.about != shared.about {
                self.about.clone_from(&shared.about);
            }
            shared.held.take()
        };
        let passed = { self.last.replace(now) }.map_or(0., |t| (now - t).as_secs_f32().min(0.1));
        if let Some((buttons, sticks)) = self.pretend {
            held = Held {
                here: true,
                buttons,
                down: buttons,
                sticks,
                ..Held::default()
            };
            self.about = Some(About {
                name: "Test controller".into(),
                ..About::default()
            });
        }
        if !held.here {
            return None;
        }
        self.held = held;
        let mut does = self.set.does(&held);
        let open = !side.menu && does.actions & 1 << RADIAL != 0;
        does.actions &= !(1 << RADIAL);
        if open {
            // The stick points and doesn't look around meanwhile.
            let [x, y] = held.sticks[1];
            let out = x.hypot(y) > 0.5;
            let part = (x.atan2(y).to_degrees().rem_euclid(360.) / 45.).round() as usize % 8;
            self.wheel = Some(out.then_some(part));
            does.turn = [0.; 2];
        } else {
            if let Some(Some(part)) = self.wheel.take().filter(|_| !side.menu) {
                self.chosen = Some((part, now));
            }
            if self.set.motion == Motion::Always || self.set.motion == Motion::Aiming && side.aiming
            {
                does.by = [0, 1].map(|i| held.moved[i] * self.set.follow[i]);
            }
            if self.set.flick {
                does.by[0] += self.flick.turn(held.sticks[1], passed);
            }
        }
        does.wheel = self.wheel;
        if let Some((part, since)) = self.chosen {
            self.set.wheel[part].press(&mut does);
            if (now - since).as_secs_f32() > CLICK {
                self.chosen = None;
            }
        }
        Some(does)
    }
    /// The controller for the menus, or nothing without one.
    pub fn device(&self) -> Option<Device> {
        let about = self.about.as_ref().filter(|_| self.set.on)?;
        let loose = [0, 1].map(|i| (self.set.dead(&self.held, i) * 100.).round() as u8);
        Some(Device {
            make: about.make.clone(),
            name: about.name.clone(),
            kind: about.kind,
            battery: about.battery,
            motion: about.motion,
            has: about.has,
            down: self.held.down,
            sticks: self.held.sticks,
            loose: self.held.rest.map(|_| loose),
            all: about.all.clone(),
        })
    }
    pub fn choose(&self, id: u32) {
        if let Some(Ok(mut shared)) = self.shared.as_ref().map(|s| s.lock()) {
            shared.choose = Some(id);
        }
    }
    pub fn measure(&self) {
        if let Some(Ok(mut shared)) = self.shared.as_ref().map(|s| s.lock()) {
            shared.measure = true;
        }
    }
    /// Once for each time that the battery gets low.
    pub fn runs_low(&mut self) -> bool {
        let Some(about) = &self.about else {
            return false;
        };
        let low = about.battery.is_some_and(|b| b <= LOW) && !about.charging;
        if about.battery.is_some_and(|b| b > LOW + 5) || about.charging {
            self.warned = false;
        }
        let before = self.warned;
        self.warned |= low;
        low && !before
    }
    /// How strong both motors are now.
    fn feel(&mut self, now: Instant, felt: &[(usize, f32)]) -> [f32; 2] {
        for (kind, strong) in felt.iter().filter(|f| f.0 < FELT.len()) {
            self.shakes.retain(|s| s.0 != *kind);
            self.shakes.push((*kind, strong.clamp(0., 1.), now));
        }
        let mut motors = [0f32; 2];
        self.shakes.retain(|(kind, strong, since)| {
            let feel = &FELT[*kind];
            let left = 1. - (now - *since).as_secs_f32() / feel.seconds;
            for (all, one) in motors.iter_mut().zip(feel.motors) {
                *all = all.max(one * left.max(0.) * strong * self.set.shakes[feel.set]);
            }
            left > 0.
        });
        motors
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
        let actions = set.does.iter().filter_map(|b| match b {
            Bound::Action(i) => Some(*i),
            _ => None,
        });
        let mut does: Vec<_> = actions.collect();
        assert_eq!(does.len(), 16, "{does:?}");
        does.sort();
        does.dedup();
        assert_eq!(does.len(), 16);

        let mut held = Held {
            here: true,
            ..Held::default()
        };
        held.sticks[0] = [0.1, -0.1];
        held.sticks[1] = [0.05, 0.1];
        assert_eq!(set.does(&held), Does::default());
        held.buttons = 1;
        held.sticks[0] = [0.7, 0.7];
        held.sticks[1] = [1., 0.];
        let now = set.does(&held);
        assert_eq!(now.actions, 1 | 1 << MOVES | 1 << (MOVES + 3));
        assert!((now.turn[0] - TURN).abs() < 0.1 && now.turn[1] == 0.);
        held.sticks[1] = [0.5, 0.];
        assert!(set.does(&held).turn[0] < TURN / 3.);
    }

    #[test]
    fn a_flick_turns_to_where_the_stick_points() {
        let mut flick = Flick::default();
        let run = |f: &mut Flick, stick| (0..60).map(|_| f.turn(stick, 0.016)).sum::<f32>();
        assert!((run(&mut flick, [1., 0.]) - 90.).abs() < 0.1);
        // On to the back, the short way, and nothing when it's let go.
        assert!((run(&mut flick, [0., -1.]) - 90.).abs() < 0.1);
        assert!((run(&mut flick, [-1., 0.]) - 90.).abs() < 0.1);
        assert!(run(&mut flick, [0., 0.]).abs() < 0.1);
        assert!((run(&mut flick, [-1., 0.]) + 90.).abs() < 0.1);
    }

    #[test]
    fn shaking_fades_and_follows_its_setting() {
        let dir = tempfile::tempdir().unwrap();
        let mut options = Options::open(&dir.path().join("o.json"), 70.).unwrap().0;
        let mut pad = Pad {
            set: Set::read(&options),
            ..Pad::default()
        };
        let now = Instant::now();
        let first = pad.feel(now, &[(0, 1.), (99, 1.)]);
        let later = pad.feel(now + std::time::Duration::from_millis(200), &[]);
        assert!(
            first[0] > 0.8 && later[0] > 0.3 && later[0] < first[0],
            "{first:?} {later:?}"
        );
        let over = now + std::time::Duration::from_secs(1);
        assert_eq!(pad.feel(over, &[]), [0.; 2]);
        assert!(pad.shakes.is_empty());
        options.set_num("pad_shake_hurt", 0.);
        pad.set = Set::read(&options);
        assert_eq!(pad.feel(over, &[(0, 1.)]), [0.; 2]);
    }
}
