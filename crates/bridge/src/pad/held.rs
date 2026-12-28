//! What the game and the thread that has the controllers tell each other.
use kestrel_overlay::pads::Kind;
use std::{
    sync::{Arc, Mutex, OnceLock},
    time::Instant,
};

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
    pub fn after(self, before: &Self) -> Self {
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
        // Another game has controllers of its own.
        #[cfg(feature = "opengl")]
        {
            let to = shared.clone();
            let _ = std::thread::Builder::new()
                .name("kestrel-pad".into())
                .spawn(move || super::device::listen(&to));
        }
        shared
    });
    shared.clone()
}
