//! The controllers themselves, through SDL, which knows nearly all of them without other programs.
use kestrel_overlay::pads::Kind;
use sdl3_sys::everything::*;
use std::{
    ffi::CStr,
    ptr::null_mut,
    sync::{Arc, Mutex, OnceLock, PoisonError},
    thread,
    time::{Duration, Instant},
};

/// The buttons in the order that pad.rs has. The triggers aren't buttons, so they are left out.
const BUTTONS: [SDL_GamepadButton; 22] = [
    SDL_GamepadButton::SOUTH,
    SDL_GamepadButton::EAST,
    SDL_GamepadButton::WEST,
    SDL_GamepadButton::NORTH,
    SDL_GamepadButton::DPAD_UP,
    SDL_GamepadButton::DPAD_DOWN,
    SDL_GamepadButton::DPAD_LEFT,
    SDL_GamepadButton::DPAD_RIGHT,
    SDL_GamepadButton::START,
    SDL_GamepadButton::BACK,
    SDL_GamepadButton::LEFT_SHOULDER,
    SDL_GamepadButton::RIGHT_SHOULDER,
    SDL_GamepadButton::INVALID,
    SDL_GamepadButton::INVALID,
    SDL_GamepadButton::LEFT_STICK,
    SDL_GamepadButton::RIGHT_STICK,
    SDL_GamepadButton::LEFT_PADDLE1,
    SDL_GamepadButton::RIGHT_PADDLE1,
    SDL_GamepadButton::LEFT_PADDLE2,
    SDL_GamepadButton::RIGHT_PADDLE2,
    SDL_GamepadButton::TOUCHPAD,
    SDL_GamepadButton::MISC1,
];
const TRIGGERS: [(usize, SDL_GamepadAxis); 2] = [
    (12, SDL_GamepadAxis::LEFT_TRIGGER),
    (13, SDL_GamepadAxis::RIGHT_TRIGGER),
];
/// A resting stick isn't further out than this, and doesn't move more than that.
const REST: f32 = 0.35;
const STEADY: f32 = 0.03;

/// What the last touched controller does.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Held {
    pub here: bool,
    /// Also those that were pressed and let go again since this was last taken.
    pub buttons: u32,
    /// Only those that are down.
    pub down: u32,
    /// Right and up, from -1 to 1.
    pub sticks: [[f32; 2]; 2],
    /// How far each stick is from its middle when nobody touches it, once that was measured.
    pub rest: Option<[f32; 2]>,
    /// Degrees that it was turned since this was last taken, right and up.
    pub moved: [f32; 2],
}

impl Held {
    /// This, with what was before it and that nobody took yet.
    fn after(self, before: &Self) -> Self {
        Self {
            buttons: self.buttons | before.buttons,
            moved: [0, 1].map(|i| before.moved[i] + self.moved[i]),
            ..self
        }
    }
    /// What there is, which then only has to have what comes next.
    pub fn take(&mut self) -> Self {
        let now = *self;
        self.moved = [0.; 2];
        self.buttons = self.down;
        now
    }
}

/// What changes only with another controller, or slowly.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct About {
    pub id: u32,
    pub make: String,
    pub name: String,
    pub kind: Kind,
    /// In percent. A controller on a cable that is full says nothing.
    pub battery: Option<u8>,
    pub charging: bool,
    pub motion: bool,
    pub has: u32,
    pub all: Vec<(u32, String)>,
}

/// Between the game and the thread that has the controllers.
#[derive(Default)]
pub struct Shared {
    pub held: Held,
    pub about: Option<About>,
    /// Another one that the player chose.
    pub choose: Option<u32>,
    /// Look again how loose the sticks are.
    pub measure: bool,
    /// The game wants to know how it's turned.
    pub motion: bool,
    /// The strength of the slow and the fast motor, from 0 to 1.
    pub shake: [f32; 2],
    /// When the game last asked. Nobody listens without it.
    pub asked: Option<Instant>,
}

/// SDL belongs to the thread that began it, so there is only one for as long as the game runs.
pub fn shared() -> Arc<Mutex<Shared>> {
    static ALL: OnceLock<Arc<Mutex<Shared>>> = OnceLock::new();
    let shared = ALL.get_or_init(|| {
        let shared = Arc::<Mutex<Shared>>::default();
        let to = shared.clone();
        let _ = thread::Builder::new()
            .name("kestrel-pad".into())
            .spawn(move || listen(&to));
        shared
    });
    shared.clone()
}

/// Whether SDL works. Only for the thread that uses it.
pub fn begin() -> bool {
    // SAFETY: The names and values are texts that end with a zero.
    unsafe {
        for (hint, value) in [
            // The game's window isn't SDL's, so SDL would think it's in the background.
            (SDL_HINT_JOYSTICK_ALLOW_BACKGROUND_EVENTS, c"1"),
            (SDL_HINT_JOYSTICK_THREAD, c"1"),
            (SDL_HINT_NO_SIGNAL_HANDLERS, c"1"),
        ] {
            SDL_SetHint(hint, value.as_ptr());
        }
        let works = SDL_Init(SDL_INIT_GAMEPAD);
        if !works {
            let why = CStr::from_ptr(SDL_GetError()).to_string_lossy();
            println!("[Kestrel] Controllers can't be used. {why}");
        }
        works
    }
}

fn listen(shared: &Mutex<Shared>) {
    if !begin() {
        return;
    }
    let mut pads = Pads::default();
    let mut told: Option<(u32, usize, Instant)> = None;
    loop {
        let (motion, shake, wanted) = {
            let mut s = shared.lock().unwrap_or_else(PoisonError::into_inner);
            let wanted = { s.asked }.is_some_and(|at| at.elapsed() < Duration::from_secs(1));
            if let Some(id) = s.choose.take() {
                pads.touch(SDL_JoystickID(id));
            }
            if std::mem::take(&mut s.measure) {
                pads.measure();
            }
            (s.motion, s.shake, wanted)
        };
        let shake = if wanted { shake } else { [0.; 2] };
        let now = pads.step(motion && wanted, shake);
        // The battery is only worth a look now and then.
        let key = (pads.here(), pads.all.len());
        let new = { told }.is_none_or(|(id, count, at)| {
            (id, count) != key || at.elapsed() > Duration::from_secs(5)
        });
        let about = new.then(|| pads.about());
        if new {
            told = Some((key.0, key.1, Instant::now()));
        }
        {
            let mut s = shared.lock().unwrap_or_else(PoisonError::into_inner);
            s.held = if wanted { now.after(&s.held) } else { now };
            if let Some(about) = about {
                s.about = about;
            }
        }
        // Without a controller there is only looking for one.
        thread::sleep(Duration::from_millis(match now.here && wanted {
            true => 4,
            false => 100,
        }));
    }
}

/// Every connected controller. The one that was touched last is the player's.
#[derive(Default)]
pub struct Pads {
    all: Vec<Pad>,
    last: usize,
}
struct Pad {
    id: SDL_JoystickID,
    at: *mut SDL_Gamepad,
    motion: bool,
    shake: [f32; 2],
    shaken: Option<Instant>,
    rest: Rest,
    drift: [f32; 3],
    turned: u64,
}

impl Pads {
    /// What happened since the last time.
    pub fn step(&mut self, motion: bool, shake: [f32; 2]) -> Held {
        let mut moved = [0.; 2];
        // SAFETY: SDL fills in the event, and its kind says which part of it is there. The
        // controllers were opened here and are closed only once.
        unsafe {
            let mut event: SDL_Event = std::mem::zeroed();
            while SDL_PollEvent(&mut event) {
                match event.event_type() {
                    SDL_EventType::GAMEPAD_ADDED => {
                        let id = event.gdevice.which;
                        let at = SDL_OpenGamepad(id);
                        if !at.is_null() && self.all.iter().all(|p| p.id != id) {
                            self.last = self.all.len();
                            let pad = Pad::new(id, at);
                            println!("[Kestrel] Controller connected: {}", pad.name());
                            self.all.push(pad);
                        }
                    }
                    SDL_EventType::GAMEPAD_REMOVED => {
                        let id = event.gdevice.which;
                        if let Some(i) = self.all.iter().position(|p| p.id == id) {
                            SDL_CloseGamepad(self.all.remove(i).at);
                            self.last = self.last.min(self.all.len().saturating_sub(1));
                        }
                    }
                    SDL_EventType::GAMEPAD_BUTTON_DOWN => self.touch(event.gbutton.which),
                    // A loose stick of another controller isn't a touch.
                    SDL_EventType::GAMEPAD_AXIS_MOTION
                        if event.gaxis.value.unsigned_abs() > 16000 =>
                    {
                        self.touch(event.gaxis.which);
                    }
                    SDL_EventType::GAMEPAD_SENSOR_UPDATE => {
                        let e = event.gsensor;
                        let last = self.last;
                        let pad = self
                            .all
                            .iter_mut()
                            .enumerate()
                            .find(|(_, p)| p.id == e.which);
                        if let Some((i, pad)) = pad
                            && e.sensor == SDL_SensorType::GYRO.0
                        {
                            let by = pad.turn(e.data, e.sensor_timestamp);
                            if i == last {
                                moved = [moved[0] + by[0], moved[1] + by[1]];
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
        let last = self.last;
        for (i, pad) in self.all.iter_mut().enumerate() {
            pad.want(motion && i == last);
            pad.shake(if i == last { shake } else { [0.; 2] });
        }
        self.all.get_mut(last).map_or(Held::default(), |pad| Held {
            moved,
            ..pad.held()
        })
    }
    fn here(&self) -> u32 {
        self.all.get(self.last).map_or(0, |p| p.id.0)
    }
    fn measure(&mut self) {
        for pad in &mut self.all {
            pad.rest = Rest::default();
        }
    }
    fn about(&self) -> Option<About> {
        let all = self.all.iter().map(|p| (p.id.0, p.name())).collect();
        self.all.get(self.last).map(|p| About { all, ..p.about() })
    }
    fn touch(&mut self, id: SDL_JoystickID) {
        if let Some(i) = self.all.iter().position(|p| p.id == id) {
            self.last = i;
        }
    }
}

impl Pad {
    fn new(id: SDL_JoystickID, at: *mut SDL_Gamepad) -> Self {
        Self {
            id,
            at,
            motion: false,
            shake: [0.; 2],
            shaken: None,
            rest: Rest::default(),
            drift: [0.; 3],
            turned: 0,
        }
    }
    fn name(&self) -> String {
        // SAFETY: The controller is open. SDL keeps the name for as long as it is.
        unsafe {
            let name = SDL_GetGamepadName(self.at);
            if name.is_null() {
                return "Controller".into();
            }
            CStr::from_ptr(name).to_string_lossy().into()
        }
    }
    fn about(&self) -> About {
        // SAFETY: The controller is open, and the numbers are written into places of ours.
        unsafe {
            let mut percent = -1;
            let power = SDL_GetGamepadPowerInfo(self.at, &mut percent);
            let some = !matches!(
                power,
                SDL_POWERSTATE_ERROR | SDL_POWERSTATE_UNKNOWN | SDL_POWERSTATE_NO_BATTERY
            );
            let has = |(i, b): (usize, &SDL_GamepadButton)| {
                u32::from(*b != SDL_GamepadButton::INVALID && SDL_GamepadHasButton(self.at, *b))
                    << i
            };
            let guid = SDL_GetGamepadGUIDForID(self.id);
            About {
                id: self.id.0,
                make: guid.data.iter().map(|b| format!("{b:02x}")).collect(),
                name: self.name(),
                kind: match SDL_GetGamepadType(self.at) {
                    SDL_GAMEPAD_TYPE_PS3 | SDL_GAMEPAD_TYPE_PS4 | SDL_GAMEPAD_TYPE_PS5 => {
                        Kind::PlayStation
                    }
                    SDL_GAMEPAD_TYPE_NINTENDO_SWITCH_PRO
                    | SDL_GAMEPAD_TYPE_NINTENDO_SWITCH_JOYCON_LEFT
                    | SDL_GAMEPAD_TYPE_NINTENDO_SWITCH_JOYCON_RIGHT
                    | SDL_GAMEPAD_TYPE_NINTENDO_SWITCH_JOYCON_PAIR
                    | SDL_GAMEPAD_TYPE_GAMECUBE => Kind::Nintendo,
                    _ => Kind::Xbox,
                },
                battery: u8::try_from(percent).ok().filter(|_| some),
                charging: matches!(power, SDL_POWERSTATE_CHARGING | SDL_POWERSTATE_CHARGED),
                motion: SDL_GamepadHasSensor(self.at, SDL_SensorType::GYRO),
                has: BUTTONS.iter().enumerate().map(has).sum(),
                all: Vec::new(),
            }
        }
    }
    fn held(&mut self) -> Held {
        // SAFETY: The controller is open. SDL answers 0 for what it doesn't have.
        let axis = |a| unsafe { f32::from(SDL_GetGamepadAxis(self.at, a)) / 32767. };
        let down =
            |b| b != SDL_GamepadButton::INVALID && unsafe { SDL_GetGamepadButton(self.at, b) };
        let buttons = { BUTTONS.iter().enumerate() }.map(|(i, b)| u32::from(down(*b)) << i);
        let pulled = TRIGGERS.map(|(i, a)| u32::from(axis(a) > 0.4) << i);
        let sticks = [
            [axis(SDL_GamepadAxis::LEFTX), -axis(SDL_GamepadAxis::LEFTY)],
            [
                axis(SDL_GamepadAxis::RIGHTX),
                -axis(SDL_GamepadAxis::RIGHTY),
            ],
        ];
        let down = buttons.sum::<u32>() | pulled[0] | pulled[1];
        Held {
            here: true,
            buttons: down,
            down,
            sticks,
            rest: self.rest.look(sticks),
            moved: [0.; 2],
        }
    }
    fn want(&mut self, motion: bool) {
        if motion != self.motion {
            self.motion = motion;
            self.turned = 0;
            // SAFETY: The controller is open. Those without the sensor answer no.
            unsafe { SDL_SetGamepadSensorEnabled(self.at, SDL_SensorType::GYRO, motion) };
        }
    }
    /// Degrees right and up, from how fast it turns around each axis.
    fn turn(&mut self, speed: [f32; 3], time: u64) -> [f32; 2] {
        let passed = time.saturating_sub(self.turned) as f32 / 1e9;
        let first = std::mem::replace(&mut self.turned, time) == 0;
        // A sensor at rest still says something, which would slowly turn the view.
        let mut now = speed;
        for (n, drift) in now.iter_mut().zip(&mut self.drift) {
            let off = *n - *drift;
            if off.abs() < 0.03 {
                *drift += off * 0.02;
            }
            *n = off;
        }
        if first || passed > 0.1 {
            return [0.; 2];
        }
        [-now[1], now[0]].map(|n| n.to_degrees() * passed)
    }
    fn shake(&mut self, to: [f32; 2]) {
        // It stops by itself if the game hangs, so it's told again and again.
        let old = { self.shaken }.is_none_or(|at| at.elapsed() > Duration::from_millis(200));
        if to == self.shake && !(old && to != [0.; 2]) {
            return;
        }
        self.shake = to;
        self.shaken = Some(Instant::now());
        let [slow, fast] = to.map(|n| (n.clamp(0., 1.) * 65535.) as u16);
        // SAFETY: The controller is open. Those that can't shake answer no.
        unsafe { SDL_RumbleGamepad(self.at, slow, fast, 400) };
    }
}

/// Finds out how far the sticks are from the middle on their own.
#[derive(Default)]
struct Rest {
    since: Option<Instant>,
    from: [[f32; 2]; 2],
    found: Option<[f32; 2]>,
}
impl Rest {
    fn look(&mut self, sticks: [[f32; 2]; 2]) -> Option<[f32; 2]> {
        if self.found.is_none() {
            let far = |s: [f32; 2]| s[0].hypot(s[1]);
            let all = || sticks.iter().zip(&self.from);
            let calm = all().all(|(s, f)| {
                far(*s) < REST && (s[0] - f[0]).abs() < STEADY && (s[1] - f[1]).abs() < STEADY
            });
            match self.since {
                Some(at) if calm => {
                    if at.elapsed() > Duration::from_millis(700) {
                        self.found = Some(sticks.map(far));
                    }
                }
                _ => (self.since, self.from) = (Some(Instant::now()), sticks),
            }
        }
        self.found
    }
}

impl Drop for Pads {
    fn drop(&mut self) {
        for pad in &mut self.all {
            // SAFETY: It was opened here and is forgotten with this.
            unsafe { SDL_CloseGamepad(std::mem::replace(&mut pad.at, null_mut())) };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering::Relaxed};

    static SHAKEN: AtomicU32 = AtomicU32::new(0);
    unsafe extern "C" fn shaken(_: *mut std::ffi::c_void, slow: u16, fast: u16) -> bool {
        SHAKEN.store(u32::from(slow) << 16 | u32::from(fast), Relaxed);
        true
    }
    unsafe extern "C" fn sensed(_: *mut std::ffi::c_void, _: bool) -> bool {
        true
    }

    /// The only test that may use SDL, since it stays with one thread.
    #[test]
    fn a_made_up_controller_is_heard_shaken_and_turned() {
        assert!(begin());
        let sensor = SDL_VirtualJoystickSensorDesc {
            r#type: SDL_SensorType::GYRO,
            rate: 250.,
        };
        let desc = SDL_VirtualJoystickDesc {
            r#type: SDL_JOYSTICK_TYPE_GAMEPAD.0 as u16,
            naxes: 6,
            nbuttons: 26,
            nsensors: 1,
            sensors: &sensor,
            Rumble: Some(shaken),
            SetSensorsEnabled: Some(sensed),
            ..Default::default()
        };
        let mut pads = Pads::default();
        // SAFETY: The description and the sensor outlive the call, and the controller is only
        // touched before it's taken away.
        unsafe {
            let id = SDL_AttachVirtualJoystick(&desc);
            assert_ne!(id.0, 0);
            assert!(pads.step(true, [0.; 2]).here);
            let of = SDL_GetJoystickFromID(id);
            SDL_SetJoystickVirtualButton(of, SDL_GamepadButton::SOUTH.0, true);
            SDL_SetJoystickVirtualButton(of, SDL_GamepadButton::LEFT_PADDLE1.0, true);
            SDL_SetJoystickVirtualAxis(of, SDL_GamepadAxis::LEFTY.0, -32768);
            SDL_SetJoystickVirtualAxis(of, SDL_GamepadAxis::RIGHT_TRIGGER.0, 32767);
            SDL_UpdateJoysticks();
            let held = pads.step(true, [1., 0.5]);
            assert_eq!(held.buttons, 1 | 1 << 16 | 1 << 13);
            assert!(held.sticks[0][1] > 0.99, "{held:?}");
            assert_eq!(SHAKEN.load(Relaxed), 65535 << 16 | 32767);
            // A quarter of a turn each second to the left, for a tenth of a second.
            let speed = [0., std::f32::consts::FRAC_PI_2, 0.];
            for i in 1..=11u64 {
                let at = i * 10_000_000;
                let gyro = SDL_SensorType::GYRO;
                SDL_SendJoystickVirtualSensorData(of, gyro, at, speed.as_ptr(), 3);
            }
            let moved = pads.step(true, [0.; 2]).moved;
            assert!((moved[0] + 9.).abs() < 0.1 && moved[1] == 0., "{moved:?}");
            assert_eq!(SHAKEN.load(Relaxed), 0);
            let about = pads.about().unwrap();
            assert!(about.motion && about.has & 1 << 16 != 0 && about.make.len() == 32);
            assert_eq!((about.all.len(), about.id), (1, id.0));
            SDL_DetachVirtualJoystick(id);
            assert!(!pads.step(true, [0.; 2]).here);
        }
    }

    #[test]
    fn a_quick_press_between_two_frames_counts_once() {
        let of = |down| Held {
            here: true,
            buttons: down,
            down,
            moved: [1., 0.],
            ..Held::default()
        };
        let mut all = of(0).after(&of(5).after(&of(4)));
        let first = all.take();
        assert_eq!((first.buttons, first.moved), (5, [3., 0.]));
        assert_eq!((all.take().buttons, all.moved), (0, [0., 0.]));
        // One that is still down stays so, however often the game asks.
        let mut all = of(2).after(&of(0));
        assert_eq!([all.take().buttons, all.take().buttons], [2, 2]);
    }

    #[test]
    fn a_resting_stick_is_measured_and_a_moved_one_is_not() {
        let mut rest = Rest::default();
        let loose = [[0.05, 0.], [0., 0.12]];
        assert_eq!(rest.look(loose), None);
        std::thread::sleep(Duration::from_millis(400));
        assert_eq!(rest.look([[0.9, 0.], [0., 0.]]), None);
        std::thread::sleep(Duration::from_millis(400));
        assert_eq!(rest.look(loose), None);
        std::thread::sleep(Duration::from_millis(400));
        assert_eq!(rest.look(loose), None);
        std::thread::sleep(Duration::from_millis(400));
        assert_eq!(rest.look(loose), Some([0.05, 0.12]));
    }
}
