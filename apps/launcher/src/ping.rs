//! Asks a server of the player's list who is playing, the way the game's own list does.
//!
//! shortcut: it doesn't look up SRV records, so a server that is only found through one
//! seems silent here. Add a DNS client when players miss it.
use crate::library::{Result, Server};
use std::{
    io::{Read, Write},
    net::{TcpStream, ToSocketAddrs},
    thread,
    time::{Duration, Instant},
};

const PATIENCE: Duration = Duration::from_secs(5);
/// Icons and lists of mods can be long.
const LIMIT: usize = 1 << 20;

fn number(mut n: u32, to: &mut Vec<u8>) {
    while n > 127 {
        to.push(n as u8 | 128);
        n >>= 7;
    }
    to.push(n as u8);
}
/// The length comes first.
fn packet(body: &[u8]) -> Vec<u8> {
    let mut all = Vec::new();
    number(body.len() as u32, &mut all);
    all.extend(body);
    all
}
fn place(address: &str) -> (&str, u16) {
    let split = address.rsplit_once(':').filter(|a| !a.0.contains(':'));
    match split.and_then(|(host, port)| Some((host, port.parse().ok()?))) {
        Some(found) => found,
        None => (address, 25565),
    }
}

struct Line {
    stream: TcpStream,
    until: Instant,
}
impl Line {
    /// A server that sends a little now and then doesn't get more time.
    fn fill(&mut self, mut to: &mut [u8]) -> std::io::Result<()> {
        while !to.is_empty() {
            let left = self.until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Err(std::io::ErrorKind::TimedOut.into());
            }
            self.stream.set_read_timeout(Some(left))?;
            match self.stream.read(to)? {
                0 => return Err(std::io::ErrorKind::UnexpectedEof.into()),
                n => to = &mut to[n..],
            }
        }
        Ok(())
    }
    fn number(&mut self) -> std::io::Result<usize> {
        let mut all = 0;
        for i in 0..5 {
            let mut one = [0];
            self.fill(&mut one)?;
            all |= u64::from(one[0] & 127) << (i * 7);
            if one[0] < 128 {
                return Ok(all as usize);
            }
        }
        Err(std::io::ErrorKind::InvalidData.into())
    }
}

fn ask(address: &str) -> std::io::Result<String> {
    let odd = || std::io::Error::from(std::io::ErrorKind::InvalidData);
    let until = Instant::now() + PATIENCE;
    let (host, port) = place(address);
    let at = (host, port).to_socket_addrs()?.next().ok_or_else(odd)?;
    let began = Instant::now();
    let stream = TcpStream::connect_timeout(&at, PATIENCE)?;
    let time = began.elapsed().as_millis();
    stream.set_write_timeout(Some(PATIENCE))?;
    // 1.8.9 asks for the status.
    let mut hello = vec![0, 47];
    number(host.len() as u32, &mut hello);
    hello.extend(host.as_bytes());
    hello.extend(port.to_be_bytes());
    hello.push(1);
    let mut line = Line { stream, until };
    line.stream
        .write_all(&[packet(&hello), packet(&[0])].concat())?;
    line.number()?;
    if line.number()? != 0 {
        return Err(odd());
    }
    let long = line.number()?;
    if long > LIMIT {
        return Err(odd());
    }
    let mut text = vec![0; long];
    line.fill(&mut text)?;
    let status: serde_json::Value = serde_json::from_slice(&text)?;
    let players = &status["players"];
    let count = |n: &str| players[n].as_i64().unwrap_or(0).max(0);
    Ok(format!(
        "{} of {} playing, {time} ms",
        count("online"),
        count("max")
    ))
}

/// What to say about each server, by its id.
pub fn all(servers: Vec<Server>) -> Vec<(u64, String)> {
    let ask = |s: Server| {
        thread::spawn(move || {
            let said = ask(&s.address);
            (s.id, said.unwrap_or_else(|_| "No answer".into()))
        })
    };
    let all: Vec<_> = servers.into_iter().map(ask).collect();
    all.into_iter().filter_map(|t| t.join().ok()).collect()
}
/// Who is asked, for the list of what went out.
pub fn names(servers: &[Server]) -> Result<String> {
    match servers {
        [] => Err("Add a server first.".into()),
        [one] => Ok(one.name.clone()),
        all => Ok(format!("{} servers of your list", all.len())),
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use std::net::TcpListener;

    /// A server on this computer that sends this once. Returns its address.
    pub fn serve(answer: Vec<u8>) -> String {
        let server = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = server.local_addr().unwrap().to_string();
        thread::spawn(move || {
            let (mut to, _) = server.accept().unwrap();
            let mut hello = [0; 18];
            to.read_exact(&mut hello).unwrap();
            assert_eq!(&hello[..13], b"\x0f\x00\x2f\x09127.0.0.1");
            assert_eq!(&hello[15..], [1, 1, 0]);
            to.write_all(&answer).unwrap();
        });
        address
    }
    pub fn status(text: &str) -> Vec<u8> {
        let mut body = vec![0];
        body.extend(packet(text.as_bytes()));
        packet(&body)
    }

    #[test]
    fn servers_say_who_is_playing() {
        let long = "x".repeat(300);
        let good = format!(r#"{{"players":{{"online":12,"max":100}},"description":"{long}"}}"#);
        assert!(
            ask(&serve(status(&good)))
                .unwrap()
                .starts_with("12 of 100 playing, ")
        );
        for bad in [status("no"), vec![255; 9], vec![2, 0, 9], Vec::new()] {
            assert!(ask(&serve(bad)).is_err());
        }
        assert_eq!(place("mc.example.com:7"), ("mc.example.com", 7));
        assert_eq!(place("mc.example.com"), ("mc.example.com", 25565));
        assert_eq!(place("::1"), ("::1", 25565));
    }
}
