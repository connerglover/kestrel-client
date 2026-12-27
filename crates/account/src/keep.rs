//! Keeps the sign-in between starts.
//!
//! On Windows the file is encrypted for this Windows user, so a copy of it is
//! useless on another computer or to another user. On Linux the desktop's keyring
//! has it. On a Mac the file is encrypted with a key from the Keychain. Elsewhere, and
//! without a keyring, it lasts until the launcher closes.
use crate::Account;
use serde::{Serialize, de::DeserializeOwned};
use std::{
    fs, io,
    path::{Path, PathBuf},
    time::SystemTime,
};

/// The account in use. Launchers from before there could be several know only this one.
const FILE: &str = "account.bin";
/// Everyone who is signed in, with the one in use.
const ALL: &str = "accounts.bin";

fn read<T: DeserializeOwned>(file: &Path) -> Option<T> {
    serde_json::from_slice(&seal::open(file, &fs::read(file).ok()?)?).ok()
}
fn write(root: &Path, name: &str, what: &impl Serialize) -> io::Result<()> {
    let file = root.join(name);
    match seal::close(&file, &serde_json::to_vec(what)?)? {
        Some(sealed) => put(&file, &sealed),
        None => Ok(()),
    }
}
/// Replace a file at once, so that nobody reads half of it.
fn put(path: &Path, bytes: &[u8]) -> io::Result<()> {
    use io::Write;
    let folder = path.parent().unwrap_or(Path::new("."));
    let mut file = tempfile::NamedTempFile::new_in(folder)?;
    file.write_all(bytes)?;
    file.as_file().sync_all()?;
    file.persist(path).map_err(|e| e.error)?;
    Ok(())
}
/// Where the picture of an account's skin is kept. It is public, unlike the sign-in.
pub fn face(root: &Path, id: &str) -> PathBuf {
    root.join("faces").join(format!("{id}.png"))
}
fn remove(file: &Path) -> io::Result<()> {
    match fs::remove_file(file) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        done => {
            seal::forget(file);
            done
        }
    }
}

impl Account {
    /// Who was signed in last time, and the id of the one in use. A damaged or foreign
    /// file counts as nobody.
    pub fn load(root: &Path) -> (Vec<Self>, Option<String>) {
        let mut all: Vec<Self> = read(&root.join(ALL)).unwrap_or_default();
        let used = read::<Self>(&root.join(FILE));
        let id = used.as_ref().map(|a| a.id.clone());
        if let Some(used) = used {
            // An older launcher may have renewed this one since.
            match all.iter_mut().find(|a| a.id == used.id) {
                Some(old) if old.until <= used.until => *old = used,
                Some(_) => {}
                None => all.insert(0, used),
            }
        }
        (all, id)
    }
    /// Keep everyone who is signed in. Whoever isn't in the list is signed out.
    pub fn save(all: &[Self], used: Option<&Self>, root: &Path) -> io::Result<()> {
        if all.is_empty() {
            remove(&root.join(ALL))?;
        } else {
            write(root, ALL, &all)?;
        }
        match used {
            Some(used) => write(root, FILE, used),
            None => remove(&root.join(FILE)),
        }
    }
    /// Play as this one from now on, beside everyone who is signed in already.
    pub fn keep(&self, root: &Path) -> io::Result<()> {
        let mut all = Self::load(root).0;
        match all.iter_mut().find(|a| a.id == self.id) {
            Some(old) => *old = self.clone(),
            None => all.push(self.clone()),
        }
        Self::save(&all, Some(self), root)
    }
    /// When the list last changed. The launcher and the game both change it.
    pub fn changed(root: &Path) -> Option<SystemTime> {
        fs::metadata(root.join(ALL)).and_then(|m| m.modified()).ok()
    }
    /// Keep the skin, for the face beside the name.
    pub fn keep_face(&self, root: &Path) {
        if let Some(skin) = self.skin()
            && fs::create_dir_all(root.join("faces")).is_ok()
        {
            // Without it there is a plain figure.
            let _ = put(&face(root, &self.id), &skin);
        }
    }
}

#[cfg(windows)]
mod seal {
    use std::{io, path::Path, ptr::null};
    use windows_sys::Win32::{
        Foundation::LocalFree,
        Security::Cryptography::{
            CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData,
        },
    };

    fn blob(bytes: &[u8]) -> CRYPT_INTEGER_BLOB {
        CRYPT_INTEGER_BLOB {
            cbData: bytes.len() as u32,
            pbData: bytes.as_ptr().cast_mut(),
        }
    }
    /// Copy what Windows made and give its memory back.
    ///
    /// # Safety
    /// `made` must come from a successful call of one of the two functions below.
    unsafe fn take(made: CRYPT_INTEGER_BLOB) -> Vec<u8> {
        unsafe {
            let bytes = std::slice::from_raw_parts(made.pbData, made.cbData as usize).to_vec();
            LocalFree(made.pbData.cast());
            bytes
        }
    }

    pub fn close(_: &Path, plain: &[u8]) -> io::Result<Option<Vec<u8>>> {
        let mut made = blob(&[]);
        // SAFETY: Windows only reads `plain` and fills in `made`.
        unsafe {
            let from = blob(plain);
            let flags = CRYPTPROTECT_UI_FORBIDDEN;
            if CryptProtectData(&from, null(), null(), null(), null(), flags, &mut made) == 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(Some(take(made)))
        }
    }
    pub fn forget(_: &Path) {}
    pub fn open(_: &Path, sealed: &[u8]) -> Option<Vec<u8>> {
        let mut made = blob(&[]);
        // SAFETY: Windows only reads `sealed` and fills in `made`.
        unsafe {
            let from = blob(sealed);
            let flags = CRYPTPROTECT_UI_FORBIDDEN;
            let none = std::ptr::null_mut();
            let done = CryptUnprotectData(&from, none, null(), null(), null(), flags, &mut made);
            (done != 0).then(|| take(made))
        }
    }
}

#[cfg(target_os = "macos")]
use crate::keychain as seal;
#[cfg(target_os = "linux")]
use crate::keyring as seal;
#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
mod seal {
    use std::path::Path;
    pub fn forget(_: &Path) {}
    pub fn close(_: &Path, _: &[u8]) -> std::io::Result<Option<Vec<u8>>> {
        Ok(None)
    }
    pub fn open(_: &Path, _: &[u8]) -> Option<Vec<u8>> {
        None
    }
}

#[cfg(all(test, any(windows, target_os = "linux", target_os = "macos")))]
mod tests {
    use super::*;

    fn someone(name: &str, until: u64) -> Account {
        Account {
            name: name.into(),
            id: name.repeat(32),
            session: "session-secret".into(),
            until,
            refresh: "refresh-secret".into(),
            skin: String::new(),
        }
    }

    /// Linux and the Mac need a keyring that is unlocked. KESTREL_KEYRING says that there is one.
    fn keeps(root: &Path) -> bool {
        let file = root.join("try");
        let kept = seal::close(&file, b"try").unwrap();
        seal::forget(&file);
        let must = cfg!(windows) || std::env::var_os("KESTREL_KEYRING").is_some();
        assert!(kept.is_some() || !must);
        kept.is_some()
    }

    #[test]
    fn the_files_hide_their_contents_and_signing_out_removes_them() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        assert_eq!(Account::load(root), (Vec::new(), None));
        if !keeps(root) {
            return;
        }
        let all = [someone("a", 5), someone("b", 5)];
        Account::save(&all, Some(&all[1]), root).unwrap();
        for file in [FILE, ALL] {
            let bytes = fs::read(root.join(file)).unwrap();
            for hidden in ["bbbb", "secret"] {
                assert!(!bytes.windows(hidden.len()).any(|w| w == hidden.as_bytes()));
            }
        }
        assert_eq!(Account::load(root), (all.to_vec(), Some(all[1].id.clone())));
        fs::write(root.join(ALL), b"damaged").unwrap();
        let left = (vec![all[1].clone()], Some(all[1].id.clone()));
        assert_eq!(Account::load(root), left);
        Account::save(&[], None, root).unwrap();
        Account::save(&[], None, root).unwrap();
        assert!(!root.join(FILE).exists() && !root.join(ALL).exists());
    }

    /// The file from before there could be several accounts still counts.
    #[test]
    fn an_older_launcher_and_this_one_get_along() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        if !keeps(root) {
            return;
        }
        write(root, FILE, &someone("a", 5)).unwrap();
        let (all, used) = Account::load(root);
        assert_eq!((all.len(), used), (1, Some(all[0].id.clone())));
        let two = [someone("a", 5), someone("b", 5)];
        Account::save(&two, Some(&two[0]), root).unwrap();
        // The older one renews the session it knows.
        write(root, FILE, &someone("a", 9)).unwrap();
        assert_eq!(Account::load(root).0[0].until, 9);
        assert_eq!(Account::load(root).0.len(), 2);
    }
}
