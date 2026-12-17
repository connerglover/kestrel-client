use crate::{Error, Result, disk};
use serde::{Deserialize, Serialize};
use std::path::Path;

const FILE: &str = "kestrel-lockdown.json";
const LOCK: &str = "kestrel-lockdown.lock";
const LIMIT: usize = 1024;
const SCHEMA: u8 = 1;

/// Persistent policy for an installation in an explicitly selected, stable
/// local directory. Read failures must be handled as unavailable policy.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LockdownState {
    locked: bool,
    generation: u64,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Record {
    schema: u8,
    locked: bool,
    generation: u64,
}

impl LockdownState {
    /// An absent file denotes an installation that has never entered lockdown.
    pub fn read(root: &Path) -> Result<Self> {
        let root = disk::selected_directory(root)?;
        let bytes = disk::snapshot_bytes(&root.join(FILE), LIMIT)?;
        Self::decode(bytes.as_deref())
    }

    /// Enter lockdown with a new generation, even if already engaged.
    pub fn engage(root: &Path) -> Result<Self> {
        Self::transition(root, None)
    }

    /// Leave lockdown only for the exact generation approved by the caller.
    pub fn release(root: &Path, generation: u64) -> Result<Self> {
        Self::transition(root, Some(generation))
    }

    pub fn locked(self) -> bool {
        self.locked
    }

    pub fn generation(self) -> u64 {
        self.generation
    }

    fn decode(bytes: Option<&[u8]>) -> Result<Self> {
        let Some(bytes) = bytes else {
            return Ok(Self {
                locked: false,
                generation: 0,
            });
        };
        let invalid = || Error::Invalid("Invalid installation lockdown state.");
        if bytes.iter().find(|b| !b.is_ascii_whitespace()) != Some(&b'{') {
            return Err(invalid());
        }
        let record: Record = serde_json::from_slice(bytes).map_err(|_| invalid())?;
        if record.schema != SCHEMA {
            return Err(Error::UnsupportedSchema);
        }
        if record.generation == 0 {
            return Err(invalid());
        }
        Ok(Self {
            locked: record.locked,
            generation: record.generation,
        })
    }

    fn transition(root: &Path, release_generation: Option<u64>) -> Result<Self> {
        let root = disk::selected_directory(root)?;
        let snapshot = disk::snapshot_bytes(&root.join(FILE), LIMIT)?;
        let previous = Self::decode(snapshot.as_deref())?;
        if let Some(generation) = release_generation
            && (!previous.locked || previous.generation != generation)
        {
            return Err(Error::Invalid(
                "Lockdown changed. Check its current generation before release.",
            ));
        }
        let next = Self {
            locked: release_generation.is_none(),
            generation: previous.generation.checked_add(1).ok_or(Error::TooLarge)?,
        };
        // Reserve the final generation for release so no engage can produce
        // a lockdown state whose generation cannot be advanced to unlock.
        if next.locked && next.generation == u64::MAX {
            return Err(Error::TooLarge);
        }
        let bytes = disk::encode(
            &Record {
                schema: SCHEMA,
                locked: next.locked,
                generation: next.generation,
            },
            LIMIT,
        )?;
        disk::publish_bytes(&root, FILE, LOCK, &bytes, snapshot.as_deref(), LIMIT)?;
        Ok(next)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn transitions_remember_rapid_lock_unlock_and_reject_stale_release() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let profiles = root.join("profiles.json");
        fs::write(&profiles, b"unchanged").unwrap();
        let initial = LockdownState::read(root).unwrap();
        assert!(!initial.locked());
        assert_eq!(initial.generation(), 0);
        assert!(LockdownState::release(root, 0).is_err());
        assert!(!root.join(FILE).exists());
        assert!(!root.join(LOCK).exists());

        let entered = LockdownState::engage(root).unwrap();
        assert!(entered.locked());
        assert_eq!(entered.generation(), 1);
        assert_eq!(LockdownState::read(root).unwrap(), entered);
        let exited = LockdownState::release(root, entered.generation()).unwrap();
        assert!(!exited.locked());
        assert_ne!(initial.generation(), exited.generation());
        assert_eq!(exited.generation(), 2);
        assert_eq!(LockdownState::read(root).unwrap(), exited);

        let reentered = LockdownState::engage(root).unwrap();
        assert_eq!(reentered.generation(), 3);
        assert!(LockdownState::release(root, entered.generation()).is_err());
        assert_eq!(LockdownState::read(root).unwrap(), reentered);
        let renewed = LockdownState::engage(root).unwrap();
        assert_eq!(renewed.generation(), 4);
        assert!(LockdownState::release(root, reentered.generation()).is_err());
        let released = LockdownState::release(root, renewed.generation()).unwrap();
        assert_eq!(released.generation(), 5);
        assert!(LockdownState::release(root, released.generation()).is_err());
        assert_eq!(fs::read(profiles).unwrap(), b"unchanged");
        assert!(!root.join("profiles.lock").exists());
    }

    #[test]
    fn rejects_malformed_unsupported_and_oversized_files_without_resetting() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let file = root.join(FILE);
        for bytes in [
            b"[".as_slice(),
            b"[1,true,1]",
            br#"{"schema":2,"locked":true,"generation":1}"#,
            br#"{"schema":1,"locked":true,"generation":0}"#,
            br#"{"schema":1,"locked":true,"generation":1,"locked":false}"#,
            br#"{"schema":1,"locked":true,"generation":1,"ignored":0}"#,
            br#"{"schema":1,"locked":true}"#,
            br#"{"schema":1,"locked":true,"generation":-1}"#,
            br#"{"schema":1,"locked":true,"generation":18446744073709551616}"#,
            &vec![b' '; LIMIT + 1],
        ] {
            fs::write(&file, bytes).unwrap();
            assert!(LockdownState::read(root).is_err());
            assert!(LockdownState::engage(root).is_err());
            assert!(LockdownState::release(root, 1).is_err());
            assert_eq!(fs::read(&file).unwrap(), bytes);
            assert!(!root.join(LOCK).exists());
        }
    }

    #[test]
    fn reserves_room_to_release_and_rejects_exhausted_generations() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let file = root.join(FILE);
        let previous = Record {
            schema: SCHEMA,
            locked: true,
            generation: u64::MAX - 1,
        };
        let bytes = serde_json::to_vec(&previous).unwrap();
        fs::write(&file, &bytes).unwrap();
        assert!(matches!(LockdownState::engage(root), Err(Error::TooLarge)));
        assert_eq!(fs::read(&file).unwrap(), bytes);
        let final_state = LockdownState::release(root, previous.generation).unwrap();
        assert!(!final_state.locked());
        assert_eq!(final_state.generation(), u64::MAX);
        assert!(matches!(LockdownState::engage(root), Err(Error::TooLarge)));
        assert_eq!(LockdownState::read(root).unwrap(), final_state);
    }

    #[test]
    fn refuses_existing_lock_contention_and_missing_installations() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let missing = root.join("missing");
        assert!(LockdownState::read(&missing).is_err());
        assert!(LockdownState::engage(&missing).is_err());
        assert!(!missing.exists());

        let locked = LockdownState::engage(root).unwrap();
        let bytes = fs::read(root.join(FILE)).unwrap();
        let lock = fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(root.join(LOCK))
            .unwrap();
        lock.try_lock().unwrap();
        assert!(matches!(LockdownState::engage(root), Err(Error::Conflict)));
        assert!(matches!(
            LockdownState::release(root, locked.generation()),
            Err(Error::Conflict)
        ));
        assert_eq!(fs::read(root.join(FILE)).unwrap(), bytes);
        drop(lock);
        assert!(
            !LockdownState::release(root, locked.generation())
                .unwrap()
                .locked()
        );
    }
}
