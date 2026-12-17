//! A private snapshot of the saved profile tree. Never use it for sharing.
//! V1 is limited to the governed profile schema. Keep secrets and grants out
//! of that schema. Revisit this boundary before adopting a newer schema.
use super::{Data, Error, Profile, Result, SCHEMA, Store, disk};
use sha2::{Digest, Sha256};
use std::{
    fs,
    path::{Path, PathBuf},
};

const MAGIC: &[u8] = b"KestrelProfiles\x00\x01";
const CHECKSUM: usize = 32;
const _: () = assert!(SCHEMA == 1);

pub struct ProfileBackup {
    data: Data,
    payload: Vec<u8>,
    checksum: [u8; CHECKSUM],
}

impl ProfileBackup {
    /// Take a consistent read of the selected saved store. Never include
    /// arbitrary neighboring files, profile links outside the store or paths.
    pub fn from_store(root: &Path, validate_style: impl Fn(&str) -> Result<()>) -> Result<Self> {
        let store = Store::open_existing(root)?;
        Self::checked(store.data, validate_style)
    }

    fn checked(data: Data, validate_style: impl Fn(&str) -> Result<()>) -> Result<Self> {
        data.check()?;
        if data.revision == u64::MAX || data.next_id == u64::MAX {
            return Err(Error::TooLarge);
        }
        // Validate even shadowed local overrides. They may become effective
        // when the owner later removes a link to another profile.
        for profile in &data.profiles {
            validate_style(&profile.kss)?;
        }
        let payload = disk::encode(&data, disk::MAX_BYTES)?;
        let checksum = Sha256::digest(&payload).into();
        Ok(Self {
            data,
            payload,
            checksum,
        })
    }

    /// Verify the bounded payload before decoding it. The checksum detects
    /// accidental changes only. Always validate the schema, graph and KSS.
    pub fn read(file: &Path, validate_style: impl Fn(&str) -> Result<()>) -> Result<Self> {
        let bytes = disk::read_selected_file(file, MAGIC.len() + CHECKSUM + disk::MAX_BYTES)?;
        let (digest, payload) = bytes
            .strip_prefix(MAGIC)
            .and_then(|rest| rest.split_at_checked(CHECKSUM))
            .ok_or(Error::Invalid("Invalid or unsupported profile backup."))?;
        if digest != &Sha256::digest(payload)[..] {
            return Err(Error::Invalid("Backup checksum mismatch."));
        }
        let data = serde_json::from_slice(payload)
            .map_err(|_| Error::Invalid("Invalid profile backup data."))?;
        let backup = Self::checked(data, validate_style)?;
        if backup.payload != payload {
            return Err(Error::Invalid("Unexpected profile backup encoding."));
        }
        Ok(backup)
    }

    pub fn write_new(&self, file: &Path) -> Result<()> {
        let bytes = [MAGIC, &self.checksum, &self.payload].concat();
        disk::write_new_file(file, &bytes)
    }

    pub fn checksum(&self) -> [u8; CHECKSUM] {
        self.checksum
    }
    pub fn profiles(&self) -> &[Profile] {
        &self.data.profiles
    }
    pub fn folder_count(&self) -> usize {
        self.data.folders.len()
    }
    pub fn selected_id(&self) -> u64 {
        self.data.selected
    }

    /// Check the user-selected directory and its parents without writing.
    pub fn recovery_target(root: &Path) -> Result<PathBuf> {
        let empty = Error::Invalid("Choose an existing empty folder for recovered profiles.");
        if root.as_os_str().is_empty() {
            return Err(empty);
        }
        let dest = disk::selected(&root.join("profiles.json"))?;
        if fs::read_dir(
            dest.parent()
                .ok_or(Error::Invalid("Missing destination folder."))?,
        )?
        .next()
        .transpose()?
        .is_some()
        {
            return Err(empty);
        }
        Ok(dest)
    }

    /// Recheck at commit and atomically publish the reviewed snapshot without
    /// replacing any existing file. Never reopen the source during confirmation.
    pub fn recover(&self, root: &Path) -> Result<()> {
        disk::write_new_file(&Self::recovery_target(root)?, &self.payload)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_valid_checksum_does_not_override_schema_or_link_validation() {
        let root = tempfile::tempdir().unwrap();
        let file = root.path().join("test.kbackup");
        let original = serde_json::to_value(Data::default()).unwrap();
        let mut cycle = original.clone();
        cycle["profiles"][0]["sources"]["style"] = 1.into();
        let mut grant = original.clone();
        grant["profiles"][0]["permissions"] = true.into();
        let mut future = original.clone();
        future["schema"] = 2.into();
        let mut overflow = original;
        overflow["revision"] = u64::MAX.into();
        for invalid in [cycle, grant, future, overflow] {
            let payload = serde_json::to_vec(&invalid).unwrap();
            let hash = Sha256::digest(&payload);
            fs::write(&file, [MAGIC, &hash, &payload].concat()).unwrap();
            assert!(ProfileBackup::read(&file, |_| Ok(())).is_err());
        }
    }

    #[test]
    fn corruption_and_oversize_are_rejected_before_styles_are_checked() {
        let root = tempfile::tempdir().unwrap();
        let file = root.path().join("test.kbackup");
        let validate = |_: &str| panic!("invalid payload reached style validation");
        let mut bytes = [MAGIC, &[0; CHECKSUM], b"{}"].concat();
        fs::write(&file, &bytes).unwrap();
        assert!(matches!(
            ProfileBackup::read(&file, validate),
            Err(Error::Invalid("Backup checksum mismatch."))
        ));
        bytes.resize(MAGIC.len() + CHECKSUM + disk::MAX_BYTES + 1, 0);
        fs::write(&file, bytes).unwrap();
        assert!(matches!(
            ProfileBackup::read(&file, validate),
            Err(Error::TooLarge)
        ));
    }
}
