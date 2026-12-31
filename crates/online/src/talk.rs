//! What Sparrow and its server say to each other. Everything the server can ever get stands here.
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;

pub const CAPES: &[&str] = &[
    "kestrel", "night", "lantern", "moss", "harbor", "chess", "snow", "ember",
];
pub const HATS: &[&str] = &["top", "crown", "straw", "lantern"];
pub const WINGS: &[&str] = &["kestrel", "raven", "dove", "moth"];
pub const EMOTES: &[&str] = &["wave", "bow", "clap", "point", "sit", "dance"];
/// No message is longer.
pub const LONGEST: usize = 16 << 10;
/// People in a party.
pub const PARTY: usize = 8;
/// Beginnings of keys that someone may ask about at once.
pub const NEAR: usize = 300;
/// How much of a key says about whom somebody asks. See `key`.
pub const START: usize = 3;

/// What someone wears. An empty name is nothing.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Look {
    pub cape: String,
    pub hat: String,
    pub wings: String,
}
impl Look {
    pub fn known(&self) -> bool {
        let has = |all: &[&str], one: &str| one.is_empty() || all.contains(&one);
        has(CAPES, &self.cape) && has(HATS, &self.hat) && has(WINGS, &self.wings)
    }
}

/// Someone's Minecraft ID, without dashes, and name.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Person {
    pub id: String,
    pub name: String,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Friend {
    pub id: String,
    pub name: String,
    pub online: bool,
    pub party: bool,
    /// The address of the server they are on, if they let friends know.
    pub place: String,
}

/// What a player's Sparrow says.
#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "say", rename_all = "snake_case")]
pub enum Ask {
    /// Mojang can confirm this name. See `proof`.
    Login {
        name: String,
        salt: String,
        seen: bool,
        open: bool,
    },
    /// Whether friends see that this player is online, and whether anyone may ask to be friends.
    Shows {
        seen: bool,
        open: bool,
    },
    /// Friends may see this address, or nothing.
    Place {
        address: String,
    },
    /// The party gets asked to follow there.
    Went {
        address: String,
    },
    Wear(Look),
    Emote {
        name: String,
    },
    /// The beginnings of the keys of players around.
    Near {
        starts: Vec<String>,
    },
    Befriend {
        name: String,
    },
    Accept {
        id: String,
    },
    Refuse {
        id: String,
    },
    Part {
        id: String,
    },
    Block {
        id: String,
    },
    Unblock {
        id: String,
    },
    Invite {
        id: String,
    },
    /// Join the party of someone who invited, or say no.
    Come {
        id: String,
    },
    Stay {
        id: String,
    },
    Remove {
        id: String,
    },
    Leave,
    /// Delete everything about this player.
    Delete,
}

/// What the server says.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "say", rename_all = "snake_case")]
pub enum Tell {
    Hello {
        nonce: String,
    },
    /// Mojang confirmed who this is.
    In {
        you: Person,
        look: Look,
    },
    People {
        friends: Vec<Friend>,
        asks: Vec<Person>,
        blocked: Vec<Person>,
    },
    /// Who leads comes first. Nobody without a party.
    Party {
        members: Vec<Person>,
        invites: Vec<Person>,
    },
    Went {
        name: String,
        address: String,
    },
    /// By key. An empty look is none.
    Looks {
        all: BTreeMap<String, Look>,
    },
    Emote {
        key: String,
        name: String,
    },
    /// Something the player should know. See `Online::sentence`.
    Note {
        what: String,
        name: String,
    },
    Deleted,
    Bye {
        why: String,
    },
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}
/// What Mojang gets told instead of a server's name. The player's side works it out by itself from
/// the address it called: a server that could choose it could pass on one of another server, and
/// play there as this player.
pub fn proof(address: &str, nonce: &str, salt: &str) -> String {
    let all = format!("kestrel online\n{address}\n{nonce}\n{salt}");
    hex(&Sha256::digest(all)[..20])
}
/// By what players are known when it is about their looks. Sparrow asks for all keys that begin
/// like those of the players around, so the server can't tell who is near whom. And whoever goes
/// through all keys finds no list of players.
pub fn key(id: &str) -> String {
    hex(&Sha256::digest(format!("kestrel look\n{id}"))[..16])
}
/// Something nobody can guess.
pub fn random() -> String {
    let mut bytes = [0; 20];
    getrandom::fill(&mut bytes).expect("the system has random numbers");
    hex(&bytes)
}
pub fn is_id(text: &str) -> bool {
    text.len() == 32 && text.bytes().all(|b| b.is_ascii_hexdigit())
}
pub fn is_name(text: &str) -> bool {
    let fits = (1..=16).contains(&text.len());
    fits && text.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}
/// An address on the internet that others can join too. Not one at somebody's home.
pub fn is_public(address: &str) -> bool {
    let plain = |b: u8| b.is_ascii_alphanumeric() || b".-:_".contains(&b);
    let (host, port) = address.rsplit_once(':').unwrap_or((address, "25565"));
    let ends = host.rsplit('.').next().unwrap_or_default();
    let home = match host.parse::<std::net::Ipv4Addr>() {
        Ok(ip) => {
            ip.is_private()
                || ip.is_loopback()
                || ip.is_link_local()
                || ip.is_unspecified()
                || ip.octets()[0] == 100
        }
        // shortcut: a server by a bare IPv6 address isn't passed on, until someone misses it
        Err(_) => !host.contains('.') || ["local", "lan", "home", "internal"].contains(&ends),
    };
    address.len() <= 255
        && !home
        && !host.starts_with(['.', '-'])
        && host.bytes().all(|b| plain(b) && b != b':')
        && port.parse::<u16>().is_ok_and(|p| p > 0)
}
