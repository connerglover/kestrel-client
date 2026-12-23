//! Keeps the sign-in between starts.
//!
//! On Windows the file is encrypted for this Windows user, so a copy of it is
//! useless on another computer or to another user. Other systems don't have this
//! yet. There the sign-in lasts until the launcher closes.
use crate::Account;
use std::{fs, io, path::Path};

const FILE: &str = "account.bin";

impl Account {
    /// The account from last time. A damaged or foreign file counts as none.
    pub fn load(root: &Path) -> Option<Self> {
        let bytes = fs::read(root.join(FILE)).ok()?;
        serde_json::from_slice(&seal::open(&bytes)?).ok()
    }
    pub fn save(&self, root: &Path) -> io::Result<()> {
        use io::Write;
        let plain = serde_json::to_vec(self)?;
        let Some(sealed) = seal::close(&plain)? else {
            return Ok(());
        };
        let mut file = tempfile::NamedTempFile::new_in(root)?;
        file.write_all(&sealed)?;
        file.persist(root.join(FILE)).map_err(|e| e.error)?;
        Ok(())
    }
    /// Sign out on this computer.
    pub fn forget(root: &Path) -> io::Result<()> {
        match fs::remove_file(root.join(FILE)) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        }
    }
}

#[cfg(windows)]
mod seal {
    use std::{io, ptr::null};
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

    pub fn close(plain: &[u8]) -> io::Result<Option<Vec<u8>>> {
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
    pub fn open(sealed: &[u8]) -> Option<Vec<u8>> {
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

#[cfg(not(windows))]
mod seal {
    pub fn close(_: &[u8]) -> std::io::Result<Option<Vec<u8>>> {
        Ok(None)
    }
    pub fn open(_: &[u8]) -> Option<Vec<u8>> {
        None
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn the_file_hides_its_contents_and_signing_out_removes_it() {
        let dir = tempfile::tempdir().unwrap();
        let account = Account {
            name: "Robin".into(),
            id: "0".repeat(32),
            session: "session-secret".into(),
            until: 5,
            refresh: "refresh-secret".into(),
        };
        assert!(Account::load(dir.path()).is_none());
        account.save(dir.path()).unwrap();
        let file = dir.path().join(FILE);
        let bytes = fs::read(&file).unwrap();
        for hidden in ["Robin", "secret"] {
            assert!(!bytes.windows(hidden.len()).any(|w| w == hidden.as_bytes()));
        }
        assert_eq!(Account::load(dir.path()), Some(account));
        fs::write(&file, b"damaged").unwrap();
        assert!(Account::load(dir.path()).is_none());
        Account::forget(dir.path()).unwrap();
        Account::forget(dir.path()).unwrap();
        assert!(!file.exists());
    }
}
