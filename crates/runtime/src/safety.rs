//! A session belongs to an installation, independent of profile and guest paths.
use kestrel_store::LockdownState;
use std::path::{Path, PathBuf};

#[derive(Clone)]
pub struct Session {
    root: PathBuf,
    start: Option<LockdownState>,
}

impl Session {
    pub fn at(root: &Path) -> Self {
        Self {
            root: root.to_owned(),
            start: LockdownState::read(root).ok(),
        }
    }

    /// A release is for new processes. Even a completed engage/release cycle
    /// invalidates a running process that missed both individual transitions.
    pub fn blocked(&self) -> bool {
        self.start.is_none_or(|initial| {
            initial.locked() || LockdownState::read(&self.root).ok() != Some(initial)
        })
    }

    pub fn require_active(&self) -> Result<(), &'static str> {
        if self.blocked() {
            Err("Lockdown active, changed or unreadable. Check kestrel lockdown status.")
        } else {
            Ok(())
        }
    }

    pub fn engage(&self) -> kestrel_store::Result<LockdownState> {
        LockdownState::engage(&self.root)
    }
}
