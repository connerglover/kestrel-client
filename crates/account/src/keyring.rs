//! Sealing on Linux: what is secret stays in the desktop's keyring, which GNOME, KDE
//! and others offer as the Secret Service. The file beside it only says that it is there.
use futures_util::StreamExt;
use std::{collections::HashMap, io, path::Path, sync::mpsc, time::Duration};
use zbus::{Connection, OwnedObjectPath, OwnedVariant, Proxy, Variant, block_on};

const NAME: &str = "org.freedesktop.secrets";
const ROOT: &str = "/org/freedesktop/secrets";
const MARK: &[u8] = b"In the keyring of this computer";
/// How long someone may take to type the keyring's password.
const PATIENCE: Duration = Duration::from_secs(120);

/// A secret as the service passes it: session, parameters, value and its kind.
type Secret = (OwnedObjectPath, Vec<u8>, Vec<u8>, String);

struct Keyring {
    bus: Connection,
    session: OwnedObjectPath,
}
/// What the keyring finds this file's secret by.
fn about(file: &Path) -> HashMap<&'static str, String> {
    let file = std::path::absolute(file).unwrap_or_else(|_| file.into());
    HashMap::from([
        ("application", "kestrel".to_string()),
        ("file", file.to_string_lossy().into_owned()),
    ])
}

/// Ask the service for something. `kind` is the last word of the interface.
fn call<A, B>(bus: &Connection, path: &str, kind: &str, what: &str, with: &A) -> zbus::Result<B>
where
    A: serde::Serialize + zbus::DynamicType,
    B: serde::de::DeserializeOwned + zbus::Type,
{
    let kind = format!("org.freedesktop.Secret.{kind}");
    let answer = bus.call_method(Some(NAME), path, Some(&*kind), what, with);
    block_on(answer)?.body().deserialize()
}

impl Keyring {
    fn open() -> zbus::Result<Self> {
        let bus = block_on(Connection::session())?;
        let with = ("plain", Variant::from(""));
        let (_, session): (OwnedVariant, OwnedObjectPath) =
            call(&bus, ROOT, "Service", "OpenSession", &with)?;
        Ok(Self { bus, session })
    }
    /// Let the player answer what the keyring asks. Returns whether they agreed.
    fn answered(&self, prompt: &OwnedObjectPath) -> zbus::Result<bool> {
        if prompt.as_str() == "/" {
            return Ok(true);
        }
        let (tell, told) = mpsc::channel();
        let (bus, path) = (self.bus.clone(), prompt.clone());
        std::thread::spawn(move || {
            let agreed = block_on(async {
                let ask = Proxy::new(&bus, NAME, path, "org.freedesktop.Secret.Prompt").await?;
                let mut answers = ask.receive_signal("Completed").await?;
                ask.call_method("Prompt", &"").await?;
                let answer = answers.next().await.ok_or(zbus::Error::InvalidReply)?;
                let (dismissed, _): (bool, OwnedVariant) = answer.body().deserialize()?;
                Ok::<_, zbus::Error>(!dismissed)
            });
            let _ = tell.send(agreed);
        });
        match told.recv_timeout(PATIENCE) {
            Ok(agreed) => agreed,
            Err(_) => call(&self.bus, prompt, "Prompt", "Dismiss", &()).map(|()| false),
        }
    }
    fn unlock(&self, what: &[OwnedObjectPath]) -> zbus::Result<bool> {
        let (_, prompt): (Vec<OwnedObjectPath>, OwnedObjectPath) =
            call(&self.bus, ROOT, "Service", "Unlock", &(what,))?;
        self.answered(&prompt)
    }
    fn items(&self, file: &Path) -> zbus::Result<Vec<OwnedObjectPath>> {
        let (open, locked): (Vec<OwnedObjectPath>, Vec<OwnedObjectPath>) =
            call(&self.bus, ROOT, "Service", "SearchItems", &(about(file),))?;
        if locked.is_empty() || !self.unlock(&locked)? {
            return Ok(open);
        }
        Ok([open, locked].concat())
    }
    fn write(&self, file: &Path, plain: &[u8]) -> zbus::Result<bool> {
        let place: OwnedObjectPath = call(&self.bus, ROOT, "Service", "ReadAlias", &("default",))?;
        if place.as_str() == "/" || !self.unlock(std::slice::from_ref(&place))? {
            return Ok(false);
        }
        let label = Variant::from("Kestrel sign-in");
        let traits = HashMap::from([
            ("org.freedesktop.Secret.Item.Label", label),
            ("org.freedesktop.Secret.Item.Attributes", about(file).into()),
        ]);
        let kind = "application/json".to_string();
        let secret: Secret = (self.session.clone(), Vec::new(), plain.to_vec(), kind);
        let with = (traits, secret, true);
        let (_, prompt): (OwnedObjectPath, OwnedObjectPath) =
            call(&self.bus, &place, "Collection", "CreateItem", &with)?;
        self.answered(&prompt)
    }
    fn read(&self, file: &Path) -> zbus::Result<Option<Vec<u8>>> {
        let Some(item) = self.items(file)?.pop() else {
            return Ok(None);
        };
        let (secret,): (Secret,) = call(&self.bus, &item, "Item", "GetSecret", &(&self.session,))?;
        Ok(Some(secret.2))
    }
    fn forget(&self, file: &Path) -> zbus::Result<()> {
        for item in self.items(file)? {
            let prompt: OwnedObjectPath = call(&self.bus, &item, "Item", "Delete", &())?;
            self.answered(&prompt)?;
        }
        Ok(())
    }
}

/// Returns nothing where there is no keyring. Then the sign-in isn't kept.
pub fn close(file: &Path, plain: &[u8]) -> io::Result<Option<Vec<u8>>> {
    let kept = Keyring::open().and_then(|k| k.write(file, plain));
    Ok(kept.unwrap_or(false).then(|| MARK.to_vec()))
}
pub fn open(file: &Path, sealed: &[u8]) -> Option<Vec<u8>> {
    if sealed != MARK {
        return None;
    }
    Keyring::open().ok()?.read(file).ok()?
}
pub fn forget(file: &Path) {
    // Without the file nobody asks for it again, so a keyring that is gone doesn't matter.
    let _ = Keyring::open().and_then(|k| k.forget(file));
}
