//! kestrel-online-server DATA_FILE ADDRESS PORT: see README.md.
use kestrel_online_server::{MOJANG, Server};
use std::{net::TcpListener, path::Path};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let all: Vec<_> = std::env::args().skip(1).collect();
    let [file, address, port] = &all[..] else {
        return Err("Usage: kestrel-online-server DATA_FILE wss://ADDRESS PORT".into());
    };
    // Tests answer in Mojang's place, and only for a server that nobody else can reach.
    let own = std::env::var("KESTREL_ONLINE_MOJANG").ok();
    let own = own
        .filter(|m| m.starts_with("http://127.0.0.1:") && address.starts_with("ws://127.0.0.1:"));
    let mojang = own.as_deref().unwrap_or(MOJANG);
    let key = std::env::var("KESTREL_ONLINE_KEY").ok();
    let server = Server::new(Path::new(file), address, mojang, key)?;
    // Only this computer. Something with a certificate stands in front of it.
    let listener = TcpListener::bind(("127.0.0.1", port.parse()?))?;
    println!("Ready.");
    server.run(listener);
    Ok(())
}
