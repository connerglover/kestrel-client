//! Sealing on a Mac: the file is encrypted, and its key is in the player's Keychain.
//!
//! Apple's own `security` asks for the key. The Keychain only trusts the program that put
//! something there, and here both the launcher and the game's Java need it.
use chacha20poly1305::{KeyInit, XChaCha20Poly1305, XNonce, aead::Aead};
use std::{
    io::{self, Write},
    path::Path,
    process::{Command, Stdio},
    sync::Mutex,
};

const TOOL: &str = "/usr/bin/security";
const NAME: &str = "-a kestrel -s kestrel-sign-in";
const NONCE: usize = 24;
type Key = [u8; 32];

fn random<const N: usize>() -> io::Result<[u8; N]> {
    let mut bytes = [0; N];
    getrandom::fill(&mut bytes).map_err(io::Error::other)?;
    Ok(bytes)
}
fn hex(key: &Key) -> String {
    key.iter().map(|b| format!("{b:02x}")).collect()
}
fn unhex(text: &str) -> Option<Key> {
    let text = text.trim();
    if text.len() != 64 || !text.is_ascii() {
        return None;
    }
    let mut key = Key::default();
    for (i, byte) in key.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&text[2 * i..2 * i + 2], 16).ok()?;
    }
    Some(key)
}

fn find() -> Option<Key> {
    let said = Command::new(TOOL)
        .arg("find-generic-password")
        .args(NAME.split(' '))
        .arg("-w")
        .stderr(Stdio::null())
        .output()
        .ok()?;
    unhex(std::str::from_utf8(&said.stdout).ok()?)
}
/// Put a new key there. It never replaces one, so what is already encrypted stays readable.
fn make() -> io::Result<()> {
    let key = hex(&random()?);
    let mut tool = Command::new(TOOL)
        .arg("-i")
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    // Not as an argument, which every program could read.
    let line = format!("add-generic-password {NAME} -l \"Kestrel sign-in\" -w {key}\n");
    let told = tool.stdin.take().unwrap().write_all(line.as_bytes());
    tool.wait()?;
    told
}
fn key(new: bool) -> Option<Key> {
    static KEY: Mutex<Option<Key>> = Mutex::new(None);
    let mut kept = KEY.lock().unwrap_or_else(|e| e.into_inner());
    if kept.is_none() {
        *kept = find();
    }
    if kept.is_none() && new {
        make().ok()?;
        *kept = find();
    }
    *kept
}

/// Returns nothing where the Keychain gives no key. Then the sign-in isn't kept.
pub fn close(_: &Path, plain: &[u8]) -> io::Result<Option<Vec<u8>>> {
    let Some(key) = key(true) else {
        return Ok(None);
    };
    let nonce = random::<NONCE>()?;
    let sealed = XChaCha20Poly1305::new(&key.into())
        .encrypt(&XNonce::from(nonce), plain)
        .map_err(|_| io::Error::other("The sign-in couldn't be encrypted"))?;
    Ok(Some([&nonce[..], &sealed].concat()))
}
pub fn open(_: &Path, sealed: &[u8]) -> Option<Vec<u8>> {
    let (nonce, sealed) = sealed.split_first_chunk::<NONCE>()?;
    XChaCha20Poly1305::new(&key(false)?.into())
        .decrypt(&XNonce::from(*nonce), sealed)
        .ok()
}
/// The key stays, since the other file may still need it.
pub fn forget(_: &Path) {}
