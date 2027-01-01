//! The connection, on a thread of its own.
use crate::talk::{self, Ask, Tell};
use std::{
    io::ErrorKind,
    net::{TcpStream, ToSocketAddrs},
    sync::{
        Arc, Mutex,
        mpsc::{self, Receiver, RecvTimeoutError, Sender},
    },
    time::{Duration, Instant},
};
use tungstenite::{Message, WebSocket, protocol::WebSocketConfig, stream::MaybeTlsStream};

pub(crate) enum Did {
    /// Mojang has to hear this from the player's game.
    Join(String),
    Heard(Tell),
    Lost(String),
}
enum Order {
    Say(Ask),
    Joined(bool),
}
pub(crate) struct Link {
    pub name: String,
    orders: Sender<Order>,
    did: Receiver<Did>,
    shows: Arc<Mutex<(bool, bool, bool)>>,
}
impl Link {
    pub fn new(address: &str, name: &str, shows: (bool, bool, bool)) -> Self {
        let (orders, get) = mpsc::channel();
        let (tell, did) = mpsc::channel();
        let shows = Arc::new(Mutex::new(shows));
        let work = Work {
            address: address.into(),
            name: name.into(),
            orders: get,
            tell,
            shows: shows.clone(),
        };
        let thread = std::thread::Builder::new().name("Online Play".into());
        // Without a thread it stays at "asking", like without an answer.
        _ = thread.spawn(move || work.run());
        Self {
            name: name.into(),
            orders,
            did,
            shows,
        }
    }
    pub fn next(&self) -> Option<Did> {
        self.did.try_recv().ok()
    }
    pub fn send(&self, ask: Ask) {
        _ = self.orders.send(Order::Say(ask));
    }
    pub fn joined(&self, well: bool) {
        _ = self.orders.send(Order::Joined(well));
    }
    /// For the next time it connects.
    pub fn shows(&self, shows: (bool, bool, bool)) {
        *self.shows.lock().unwrap_or_else(|e| e.into_inner()) = shows;
    }
}
struct Work {
    address: String,
    name: String,
    orders: Receiver<Order>,
    tell: Sender<Did>,
    shows: Arc<Mutex<(bool, bool, bool)>>,
}
/// Why it ended: the player turned it off, or something to tell.
enum End {
    Off,
    Lost(String),
}
fn lost(_: impl std::fmt::Debug) -> End {
    End::Lost("Sparrow’s server doesn’t answer. It is tried again by itself.".into())
}
type Socket = WebSocket<MaybeTlsStream<TcpStream>>;

impl Work {
    fn run(self) {
        let mut wait = 5;
        loop {
            let began = Instant::now();
            let End::Lost(why) = self.talk() else { return };
            if self.tell.send(Did::Lost(why)).is_err() {
                return;
            }
            // Longer each time, so that a server that starts again isn't run over.
            wait = if began.elapsed().as_secs() > 60 {
                5
            } else {
                wait
            };
            let until = Instant::now() + Duration::from_secs(wait);
            wait = (wait * 2).min(300);
            loop {
                let left = until.saturating_duration_since(Instant::now());
                match self.orders.recv_timeout(left) {
                    Ok(_) => {}
                    Err(RecvTimeoutError::Timeout) => break,
                    Err(RecvTimeoutError::Disconnected) => return,
                }
            }
        }
    }
    fn talk(&self) -> End {
        let Err(end) = self.talks();
        end
    }
    fn talks(&self) -> Result<std::convert::Infallible, End> {
        let mut socket = connect(&self.address)?;
        let Some(Tell::Hello { nonce }) = read(&mut socket, Duration::from_secs(10))? else {
            return Err(lost(()));
        };
        let salt = talk::random();
        let hash = talk::proof(&self.address, &nonce, &salt);
        self.tell.send(Did::Join(hash)).map_err(|_| End::Off)?;
        loop {
            match self.orders.recv_timeout(Duration::from_secs(40)) {
                Ok(Order::Joined(true)) => break,
                Ok(Order::Joined(false)) => {
                    return Err(End::Lost("Mojang didn’t confirm who you are.".into()));
                }
                Ok(Order::Say(_)) => {}
                Err(RecvTimeoutError::Timeout) => return Err(lost(())),
                Err(RecvTimeoutError::Disconnected) => return Err(End::Off),
            }
        }
        let (seen, open, icon) = *self.shows.lock().unwrap_or_else(|e| e.into_inner());
        let name = self.name.clone();
        let login = Ask::Login {
            name,
            salt,
            seen,
            open,
            icon,
        };
        write(&mut socket, &login)?;
        let mut heard = Instant::now();
        loop {
            loop {
                match self.orders.try_recv() {
                    Ok(Order::Say(ask)) => write(&mut socket, &ask)?,
                    Ok(Order::Joined(_)) => {}
                    Err(mpsc::TryRecvError::Empty) => break,
                    Err(mpsc::TryRecvError::Disconnected) => {
                        _ = socket.close(None);
                        return Err(End::Off);
                    }
                }
            }
            match socket.read() {
                Ok(Message::Text(text)) => {
                    heard = Instant::now();
                    // A newer server may say more than this Sparrow knows.
                    if let Ok(tell) = serde_json::from_str(&text) {
                        let why = match &tell {
                            Tell::Bye { why } => Some(why.clone()),
                            _ => None,
                        };
                        self.tell.send(Did::Heard(tell)).map_err(|_| End::Off)?;
                        if let Some(why) = why {
                            return Err(End::Lost(why));
                        }
                    }
                }
                Ok(_) => heard = Instant::now(),
                Err(e) if waits(&e) => {
                    // The server asks for a sign of life more often than that.
                    if heard.elapsed().as_secs() > 90 {
                        return Err(lost(()));
                    }
                }
                Err(e) => return Err(lost(e)),
            }
        }
    }
}
/// Nothing came yet.
pub fn waits(e: &tungstenite::Error) -> bool {
    let kinds = [ErrorKind::WouldBlock, ErrorKind::TimedOut];
    matches!(e, tungstenite::Error::Io(e) if kinds.contains(&e.kind()))
}
fn write(socket: &mut Socket, ask: &Ask) -> Result<(), End> {
    let text = serde_json::to_string(ask).map_err(lost)?;
    socket.send(Message::text(text)).map_err(lost)
}
fn read(socket: &mut Socket, most: Duration) -> Result<Option<Tell>, End> {
    let until = Instant::now() + most;
    while Instant::now() < until {
        match socket.read() {
            Ok(Message::Text(text)) => return Ok(serde_json::from_str(&text).ok()),
            Ok(_) => {}
            Err(e) if waits(&e) => {}
            Err(e) => return Err(lost(e)),
        }
    }
    Ok(None)
}
fn connect(address: &str) -> Result<Socket, End> {
    let (safe, host) = match address.split_once("://") {
        Some(("wss", host)) => (true, host),
        Some(("ws", host)) if host.starts_with("127.0.0.1:") => (false, host),
        _ => return Err(lost(())),
    };
    let host = host.split('/').next().unwrap_or_default();
    let with_port = match host.contains(':') || !safe {
        true => host.to_string(),
        false => format!("{host}:443"),
    };
    let mut last = Err(lost(()));
    for at in with_port.to_socket_addrs().map_err(lost)? {
        match TcpStream::connect_timeout(&at, Duration::from_secs(8)) {
            Ok(s) => {
                last = Ok(s);
                break;
            }
            Err(e) => last = Err(lost(e)),
        }
    }
    let stream = last?;
    stream.set_nodelay(true).map_err(lost)?;
    let long = Some(Duration::from_secs(10));
    stream.set_read_timeout(long).map_err(lost)?;
    stream.set_write_timeout(long).map_err(lost)?;
    let config = WebSocketConfig::default()
        .max_message_size(Some(1 << 20))
        .max_frame_size(Some(1 << 20));
    let (socket, _) =
        tungstenite::client_tls_with_config(address, stream, Some(config), None).map_err(lost)?;
    let stream = match socket.get_ref() {
        MaybeTlsStream::Plain(s) => s,
        MaybeTlsStream::NativeTls(s) => s.get_ref(),
        _ => return Err(lost(())),
    };
    let short = Some(Duration::from_millis(100));
    stream.set_read_timeout(short).map_err(lost)?;
    Ok(socket)
}
