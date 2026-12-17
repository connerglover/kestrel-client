//! Stage 1 display-only WebAssembly ABI. A trusted policy grants one capability
//! before loading a module. The guest receives one i32 and returns one i32.
//! No linked functions, pointers into the host, strings or executable UI commands.
//!
//! Load off the render thread. Use [Worker] for live traffic. [Plugin::update]
//! is synchronous for test tools and dedicated worker threads.
#![forbid(unsafe_code)]

mod admission;
pub mod bundled;
pub mod catalog;
pub mod library;
pub mod package;
pub mod safety;
pub mod theme;
mod worker;

use std::fmt;
use wasmi::{Store, StoreLimits, TrapCode, TypedFunc};
pub use worker::Worker;

pub const MAX_MODULE_BYTES: usize = 256 * 1024;
pub const MAX_MEMORY_BYTES: usize = 8 * 1024 * 1024;
pub const FUEL_PER_EVENT: u64 = 100_000;

/// Selected by trusted host code, never inferred from a package declaration.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Capability {
    Fps,
    Keys,
}

impl Capability {
    fn entry(self) -> &'static str {
        match self {
            Self::Fps => "kestrel_fps_v1",
            Self::Keys => "kestrel_keys_v1",
        }
    }

    fn sample(self, frame: Frame) -> u16 {
        match self {
            Self::Fps => frame.fps,
            Self::Keys if frame.focused => (frame.actions & ACTION_MASK).into(),
            Self::Keys => 0,
        }
    }
}

/// Host-side frame. Set focused = false during text entry, blur and menus.
/// Only sanctioned logical actions go here, regardless of physical bindings.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Frame {
    pub fps: u16,
    pub actions: u8,
    pub focused: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(u8)]
pub enum Action {
    Forward = 1,
    Left = 2,
    Back = 4,
    Right = 8,
    Jump = 16,
}

const ACTIONS: [Action; 5] = [
    Action::Forward,
    Action::Left,
    Action::Back,
    Action::Right,
    Action::Jump,
];
const ACTION_MASK: u8 = 0x1f;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Display {
    Fps(u16),
    Keys(u8),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Element {
    Text {
        style_id: &'static str,
        value: u16,
    },
    Key {
        style_id: &'static str,
        action: Action,
        pressed: bool,
    },
}

impl Display {
    /// The compositor resolves each ID only inside this instance's own subtree.
    pub fn elements(self) -> impl Iterator<Item = Element> {
        let count = if matches!(self, Self::Fps(_)) {
            1
        } else {
            ACTIONS.len()
        };
        ACTIONS
            .into_iter()
            .take(count)
            .map(move |action| match self {
                Self::Fps(value) => Element::Text {
                    style_id: "fps",
                    value,
                },
                Self::Keys(keys) => Element::Key {
                    style_id: "keystrokes",
                    action,
                    pressed: keys & action as u8 != 0,
                },
            })
    }
}

/// Stable diagnostics only. Never propagate untrusted module names or error text.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Error {
    InvalidModule,
    Limit,
    Forbidden,
    Abi,
    Fuel,
    Trap,
    InvalidOutput,
    Suspended,
    WorkerStopped,
    Deadline,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::InvalidModule => "invalid WebAssembly module",
            Self::Limit => "plugin exceeds a resource limit",
            Self::Forbidden => "plugin requested an unsupported capability",
            Self::Abi => "plugin interface does not match its grant",
            Self::Fuel => "plugin instruction budget exhausted",
            Self::Trap => "plugin execution trapped",
            Self::InvalidOutput => "plugin produced an invalid display value",
            Self::Suspended => "plugin suspended",
            Self::WorkerStopped => "plugin worker unavailable",
            Self::Deadline => "plugin exceeded the callback deadline",
        })
    }
}
impl std::error::Error for Error {}

pub struct Plugin {
    capability: Capability,
    store: Store<StoreLimits>,
    entry: TypedFunc<i32, i32>,
    suspended: bool,
}

impl Plugin {
    pub fn load(bytes: &[u8], capability: Capability) -> Result<Self, Error> {
        admission::load(bytes, capability)
    }

    /// The owner may replace a suspended instance with a freshly validated one.
    /// Never reuse an instance across profiles, grants or activation generations.
    pub fn update(&mut self, frame: Frame) -> Result<Display, Error> {
        self.invoke(self.capability.sample(frame))
    }

    fn invoke(&mut self, sample: u16) -> Result<Display, Error> {
        if self.suspended {
            return Err(Error::Suspended);
        }
        // Every error path leaves the guest suspended, including bad replies.
        self.suspended = true;
        self.store
            .set_fuel(FUEL_PER_EVENT)
            .map_err(|_| Error::Limit)?;
        let result = self
            .entry
            .call(&mut self.store, sample.into())
            .map_err(|err| match err.as_trap_code() {
                Some(TrapCode::OutOfFuel) => Error::Fuel,
                _ => Error::Trap,
            })?;
        let reply = match self.capability {
            Capability::Fps => Display::Fps(result.try_into().map_err(|_| Error::InvalidOutput)?),
            Capability::Keys if (0..=i32::from(ACTION_MASK)).contains(&result) => {
                // A guest may suppress indicators but never assert a released action.
                Display::Keys((result as u8) & sample as u8)
            }
            Capability::Keys => return Err(Error::InvalidOutput),
        };
        self.suspended = false;
        Ok(reply)
    }
}
