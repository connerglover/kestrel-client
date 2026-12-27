//! A small file of the player's own, such as their notes. One that can't be
//! read is set aside and never overwritten.
use serde::{Serialize, de::DeserializeOwned};
use std::{
    fs, io,
    path::{Path, PathBuf},
};

const LIMIT: u64 = 8 << 20;

pub struct Kept<T> {
    path: PathBuf,
    pub value: T,
    /// Something changed since the last save.
    pub changed: bool,
    /// The file is there but can't be read or moved, so it has to stay as it is.
    stuck: bool,
}

fn read<T: DeserializeOwned + Default>(path: &Path) -> Result<T, String> {
    match fs::metadata(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(T::default()),
        Ok(m) if m.len() > LIMIT => return Err("It is too large.".into()),
        Err(e) => return Err(e.to_string()),
        Ok(_) => {}
    }
    let bytes = fs::read(path).map_err(|e| e.to_string())?;
    serde_json::from_slice(&bytes).map_err(|_| "It is damaged.".into())
}

impl<T: Serialize + DeserializeOwned + Default + PartialEq> Kept<T> {
    /// `what` names the contents for the player, such as "Your notes".
    pub fn open(path: &Path, what: &str) -> (Self, Option<String>) {
        let mut kept = Self {
            path: path.into(),
            value: T::default(),
            changed: false,
            stuck: false,
        };
        let problem = match read(path) {
            Ok(value) => {
                kept.value = value;
                return (kept, None);
            }
            Err(why) => why,
        };
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let free = (1..1000)
            .map(|i| match i {
                1 => path.with_file_name(format!("{name}.damaged")),
                _ => path.with_file_name(format!("{name}.damaged {i}")),
            })
            .find(|p| !p.exists());
        let moved = free.filter(|to| fs::rename(path, to).is_ok());
        kept.stuck = moved.is_none();
        let then = match moved {
            Some(to) => format!(
                "The file is kept as {}.",
                to.file_name().unwrap_or_default().to_string_lossy()
            ),
            None => "Nothing new is saved until it can be read again.".into(),
        };
        (
            kept,
            Some(format!("{what} couldn't be read. {problem} {then}")),
        )
    }
    /// Take over what someone else saved. Returns whether anything is different.
    pub fn refresh(&mut self) -> bool {
        match read(&self.path) {
            Ok(new) if !self.changed && new != self.value => {
                self.value = new;
                self.stuck = false;
                true
            }
            _ => false,
        }
    }
    /// What couldn't be saved still counts as changed, so the next save tries it again.
    pub fn save(&mut self) -> Result<(), String> {
        if !self.changed {
            return Ok(());
        }
        let name = self.path.file_name().unwrap_or_default().to_string_lossy();
        let failed = |e: &dyn std::fmt::Display| format!("Could not save {name}. {e}");
        if self.stuck {
            return Err(failed(&"The old file can't be read."));
        }
        let bytes = serde_json::to_vec_pretty(&self.value).map_err(|e| failed(&e))?;
        crate::write_whole(&self.path, &bytes).map_err(|e| failed(&e))?;
        self.changed = false;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_failed_save_is_tried_again() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("notes.json");
        let (mut kept, _) = Kept::<Vec<String>>::open(&path, "Your notes");
        kept.value.push("One".into());
        kept.changed = true;
        // A folder in its place can't be replaced on any system.
        fs::create_dir_all(path.join("in the way")).unwrap();
        assert!(kept.save().is_err() && kept.save().is_err());
        fs::remove_dir_all(&path).unwrap();
        kept.save().unwrap();
        let kept = Kept::<Vec<String>>::open(&path, "Your notes").0;
        assert_eq!(kept.value, ["One"]);
    }

    #[test]
    fn a_damaged_file_is_set_aside_and_kept() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("notes.json");
        let open = || Kept::<Vec<String>>::open(&path, "Your notes");
        let (mut kept, problem) = open();
        assert!(problem.is_none());
        kept.value.push("One".into());
        kept.changed = true;
        kept.save().unwrap();
        assert_eq!(open().0.value, ["One"]);
        for name in ["notes.json.damaged", "notes.json.damaged 2"] {
            fs::write(&path, "{").unwrap();
            let (kept, problem) = open();
            assert!(kept.value.is_empty());
            let said =
                format!("Your notes couldn't be read. It is damaged. The file is kept as {name}.");
            assert_eq!(problem.unwrap(), said);
            assert_eq!(fs::read_to_string(dir.path().join(name)).unwrap(), "{");
        }
    }
}
