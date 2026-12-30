//! Signs a player in with Microsoft, in their own browser.
//!
//! Kestrel never sees a password. Microsoft sends the browser back to this
//! computer with a code that only works together with a secret made for this one
//! attempt. The code is exchanged for a Minecraft session, step by step, with
//! the four servers in `web.rs`. Nothing here is printed or logged.
mod browser;
mod keep;
#[cfg(target_os = "macos")]
mod keychain;
#[cfg(target_os = "linux")]
mod keyring;
mod steps;
mod web;

pub use keep::face;
pub use web::{Body, Online, Reply, SKINS, Web, encode, look_up, wear};

use serde::{Deserialize, Serialize};
use std::{
    fmt,
    sync::atomic::AtomicBool,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

/// Kestrel's registration with Microsoft. It is public and not a secret.
const CLIENT: &str = "a11cf735-5f7e-48b8-92f9-82bac1fabae9";
/// Open a page in the player's own browser.
pub fn open_link(link: &str) -> std::io::Result<()> {
    let mut command = if cfg!(windows) {
        let mut c = std::process::Command::new("rundll32");
        c.arg("url.dll,FileProtocolHandler");
        c
    } else if cfg!(target_os = "macos") {
        std::process::Command::new("open")
    } else {
        std::process::Command::new("xdg-open")
    };
    command.arg(link).spawn()?;
    Ok(())
}

/// How long the browser page may stay open.
const PATIENCE: Duration = Duration::from_secs(600);
/// A session with less time left than this is replaced before playing.
const SPARE: u64 = 6 * 3600;

/// Why signing in did not work.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Problem {
    /// The player stopped it.
    Cancelled,
    /// A server could not be reached.
    Offline(String),
    /// The saved sign-in no longer works.
    Ended(String),
    Other(String),
}
impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Self::Cancelled => f.write_str("Signing in was cancelled."),
            Self::Offline(e) | Self::Ended(e) | Self::Other(e) => f.write_str(e),
        }
    }
}
pub type Result<T> = std::result::Result<T, Problem>;

/// Someone who owns Minecraft and is signed in.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Account {
    name: String,
    id: String,
    /// What the game shows to servers.
    session: String,
    /// When the session ends, in seconds since 1970.
    until: u64,
    /// Gets a new session without asking the player again.
    refresh: String,
    /// Where Mojang has the picture of the skin. Empty when it isn't known.
    #[serde(default)]
    skin: String,
}
impl fmt::Debug for Account {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "Account({})", self.name)
    }
}

fn now() -> u64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    since.map_or(0, |d| d.as_secs())
}

impl Account {
    /// Ask the player to sign in. `open` shows a page in their browser. `scene` is a
    /// PNG that the browser shows behind Kestrel's last word.
    pub fn sign_in(
        web: &dyn Web,
        scene: Vec<u8>,
        open: impl FnOnce(&str) -> std::io::Result<()>,
        stop: &AtomicBool,
    ) -> Result<Self> {
        let attempt = browser::Attempt::new(scene)?;
        let code = attempt.ask(open, stop, PATIENCE)?;
        let grant = steps::redeem(web, &attempt, &code)?;
        steps::enter(web, grant)
    }
    pub fn name(&self) -> &str {
        &self.name
    }
    pub fn id(&self) -> &str {
        &self.id
    }
    /// The secret that the game needs to join servers.
    pub fn session(&self) -> &str {
        &self.session
    }
    /// Download the picture of the skin, a PNG. Nobody needs it, so problems don't matter.
    pub fn skin(&self) -> Option<Vec<u8>> {
        web::picture(&self.skin)
    }
    /// Whether the session is about to end.
    pub fn stale(&self) -> bool {
        self.until < now() + SPARE
    }
    /// Get a new session. The player does nothing.
    pub fn renew(&self, web: &dyn Web) -> Result<Self> {
        steps::enter(web, steps::refresh(web, &self.refresh)?)
    }
}
