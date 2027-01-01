//! Sparrow's server for Online Play. README.md says what it keeps, how it is run and what it can't
//! know. It writes no log of who came, from where or what they did.
mod hall;

use hall::{Hall, Kept};
use kestrel_online::talk::{self, Ask, Tell};
use std::{
    collections::BTreeMap,
    fs,
    io::{self, ErrorKind},
    net::{TcpListener, TcpStream},
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, MutexGuard,
        atomic::{AtomicUsize, Ordering},
        mpsc::{self, TryRecvError},
    },
    time::{Duration, Instant},
};
use tungstenite::{Message, WebSocket, protocol::WebSocketConfig};

/// Mojang, where a server asks whether a player told them that they join.
pub const MOJANG: &str = "https://sessionserver.mojang.com/session/minecraft/hasJoined";
// shortcut: a thread for each connection, enough for some thousand players
const MOST: usize = 4000;
/// Messages in a row, and how many more each second.
const BURST: f64 = 40.;
const RATE: f64 = 8.;

pub struct Server {
    hall: Mutex<Hall>,
    file: PathBuf,
    /// Who bought what, in a file beside it.
    owned: PathBuf,
    /// Whoever knows this is the store. Without one nobody is.
    key: Option<String>,
    /// Held while writing, so that an older state never lands on a newer one.
    disk: Mutex<()>,
    /// How players reach it, exactly as Sparrow knows it.
    address: String,
    mojang: String,
    count: AtomicUsize,
}
type Socket = WebSocket<TcpStream>;

fn held<T>(lock: &Mutex<T>) -> MutexGuard<'_, T> {
    lock.lock().unwrap_or_else(|e| e.into_inner())
}
/// Broken data stops the server instead of being written over.
fn open<T: serde::de::DeserializeOwned>(file: &Path) -> io::Result<BTreeMap<String, T>> {
    match fs::read(file) {
        Ok(bytes) => Ok(serde_json::from_slice(&bytes)?),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(BTreeMap::new()),
        Err(e) => Err(e),
    }
}
impl Server {
    pub fn new(
        file: &Path,
        address: &str,
        mojang: &str,
        key: Option<String>,
    ) -> io::Result<Arc<Self>> {
        let owned = file.with_file_name("owned.json");
        Ok(Arc::new(Self {
            hall: Mutex::new(Hall::new(open::<Kept>(file)?, open(&owned)?)),
            file: file.into(),
            owned,
            key: key.filter(|k| k.len() >= 32),
            disk: Mutex::new(()),
            address: address.into(),
            mojang: mojang.into(),
            count: AtomicUsize::new(0),
        }))
    }
    // shortcut: one file with everyone, fine up to some ten thousand players
    fn save(&self) -> io::Result<()> {
        let _disk = held(&self.disk);
        let mut hall = held(&self.hall);
        if !hall.new {
            return Ok(());
        }
        let bytes = serde_json::to_vec(&hall.all)?;
        let owned = serde_json::to_vec(&hall.owned)?;
        hall.new = false;
        drop(hall);
        let done = kestrel_store::write_whole(&self.file, &bytes)
            .and_then(|()| kestrel_store::write_whole(&self.owned, &owned));
        if done.is_err() {
            held(&self.hall).new = true;
        }
        done
    }
    pub fn run(self: &Arc<Self>, listener: TcpListener) {
        let me = self.clone();
        std::thread::spawn(move || {
            loop {
                std::thread::sleep(Duration::from_secs(1));
                held(&me.hall).sweep(Instant::now());
                if let Err(e) = me.save() {
                    eprintln!("The data could not be written. {e}");
                }
            }
        });
        for stream in listener.incoming().flatten() {
            if self.count.fetch_add(1, Ordering::Relaxed) >= MOST {
                self.count.fetch_sub(1, Ordering::Relaxed);
                continue;
            }
            let me = self.clone();
            let thread = std::thread::Builder::new().stack_size(256 << 10);
            let done = thread.spawn(move || {
                let _out = Out(&me.count);
                // It ends in many ways, and none of them is news.
                _ = me.serve(stream);
            });
            if done.is_err() {
                self.count.fetch_sub(1, Ordering::Relaxed);
            }
        }
    }
    fn serve(&self, stream: TcpStream) -> Option<()> {
        stream.set_nodelay(true).ok()?;
        let long = Some(Duration::from_secs(5));
        stream.set_read_timeout(long).ok()?;
        stream.set_write_timeout(long).ok()?;
        let config = WebSocketConfig::default()
            .max_message_size(Some(talk::LONGEST))
            .max_frame_size(Some(talk::LONGEST));
        let mut socket = tungstenite::accept_with_config(stream, Some(config)).ok()?;
        let nonce = talk::random();
        write(
            &mut socket,
            &Tell::Hello {
                nonce: nonce.clone(),
            },
        )?;
        let short = Some(Duration::from_millis(100));
        socket.get_ref().set_read_timeout(short).ok()?;

        // The player's game talks to Mojang first.
        let (came, mut login) = (Instant::now(), None);
        while login.is_none() && came.elapsed().as_secs() < 45 {
            login = read(&mut socket)?;
        }
        if let Some(Ask::Owns { key, id, items }) = login {
            // Compared as hashes, so that the time it takes says nothing about the key.
            let known = self.key.as_ref().map(|k| talk::key(k));
            if known != Some(talk::key(&key)) || !talk::is_id(&id) {
                return None;
            }
            held(&self.hall).owns(&id, items.clone());
            self.save().ok()?;
            return write(&mut socket, &Tell::Owned { items });
        }
        let Some(Ask::Login {
            name,
            salt,
            seen,
            open,
            icon,
        }) = login
        else {
            return None;
        };
        let proof = talk::proof(&self.address, &nonce, &salt);
        let Some((id, name)) = self.confirmed(&name, &proof) else {
            let why = "Mojang didn’t confirm who you are.".into();
            return write(&mut socket, &Tell::Bye { why });
        };
        let (tell, told) = mpsc::sync_channel(256);
        let session = held(&self.hall).enter(&id, &name, (seen, open, icon), tell);
        let _go = Go(self, &id, session);

        let (mut left, mut last) = (BURST, Instant::now());
        let (mut heard, mut pinged) = (Instant::now(), Instant::now());
        loop {
            loop {
                match told.try_recv() {
                    Ok(tell) => write(&mut socket, &tell)?,
                    Err(TryRecvError::Empty) => break,
                    // The same player came from somewhere else, or this one is too slow.
                    Err(TryRecvError::Disconnected) => return None,
                }
            }
            if pinged.elapsed().as_secs() >= 30 {
                pinged = Instant::now();
                socket.send(Message::Ping(Default::default())).ok()?;
            }
            let ask = match socket.read() {
                Ok(Message::Text(text)) => serde_json::from_str(&text).ok()?,
                Ok(_) => {
                    heard = Instant::now();
                    continue;
                }
                Err(e) if waits(&e) && heard.elapsed().as_secs() < 90 => continue,
                Err(_) => return None,
            };
            heard = Instant::now();
            left = (left + last.elapsed().as_secs_f64() * RATE).min(BURST) - 1.;
            last = Instant::now();
            if left < 0. {
                return None;
            }
            let deletes = matches!(ask, Ask::Delete);
            held(&self.hall).hear(&id, ask, Instant::now());
            if deletes {
                // It counts once it is off the disk.
                while self.save().is_err() {
                    std::thread::sleep(Duration::from_secs(5));
                }
                held(&self.hall).deleted(&id);
                while let Ok(tell) = told.recv() {
                    write(&mut socket, &tell)?;
                }
                return None;
            }
        }
    }
    /// The ID and name of the player who told Mojang this.
    fn confirmed(&self, name: &str, proof: &str) -> Option<(String, String)> {
        if !talk::is_name(name) {
            return None;
        }
        let tls = ureq::tls::TlsConfig::builder()
            .provider(ureq::tls::TlsProvider::NativeTls)
            .root_certs(ureq::tls::RootCerts::PlatformVerifier)
            .build();
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .tls_config(tls)
            .max_redirects(0)
            .user_agent("kestrel-online")
            .timeout_global(Some(Duration::from_secs(15)))
            .build()
            .into();
        let url = format!("{}?username={name}&serverId={proof}", self.mojang);
        let mut answer = agent.get(url).call().ok()?;
        let body = answer.body_mut().with_config().limit(64 << 10);
        let all: serde_json::Value = serde_json::from_str(&body.read_to_string().ok()?).ok()?;
        let id = all["id"].as_str()?.replace('-', "").to_lowercase();
        let name = all["name"].as_str()?;
        (talk::is_id(&id) && talk::is_name(name)).then(|| (id, name.into()))
    }
}
/// Counts down even if something went wrong in between.
struct Out<'a>(&'a AtomicUsize);
impl Drop for Out<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::Relaxed);
    }
}
struct Go<'a>(&'a Server, &'a str, u64);
impl Drop for Go<'_> {
    fn drop(&mut self) {
        held(&self.0.hall).go(self.1, self.2, Instant::now());
    }
}
fn waits(e: &tungstenite::Error) -> bool {
    let kinds = [ErrorKind::WouldBlock, ErrorKind::TimedOut];
    matches!(e, tungstenite::Error::Io(e) if kinds.contains(&e.kind()))
}
fn write(socket: &mut Socket, tell: &Tell) -> Option<()> {
    let text = serde_json::to_string(tell).ok()?;
    socket.send(Message::text(text)).ok()
}
/// Something wrong ends it, nothing yet is `Some(None)`.
fn read(socket: &mut Socket) -> Option<Option<Ask>> {
    match socket.read() {
        Ok(Message::Text(text)) => Some(Some(serde_json::from_str(&text).ok()?)),
        Ok(_) => Some(None),
        Err(e) if waits(&e) => Some(None),
        Err(_) => None,
    }
}
